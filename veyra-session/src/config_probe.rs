//! Bootstrap configuration probe (`veyra-services --print-config`) and live D-Bus
//! `org.veyra.Services1.Config` `ConfigChanged` watcher for IME supervision.

use std::{path::Path, time::Duration};

use anyhow::Context;
use serde::Deserialize;
use serde_json::Value as JsonValue;
use tokio::{process::Command, sync::watch, task::JoinHandle, time::sleep};
use tracing::{debug, warn};
use zbus::{Connection, Proxy};

/// Minimal compositor and IME bootstrap policy read once before starting `veyra-compositor`.
#[derive(Debug, Clone, PartialEq)]
pub struct BootstrapPolicy {
    pub default_scale: f64,
    pub default_prism_mode: String,
    pub ime_enabled: bool,
    pub ime_engine: String,
}

impl Default for BootstrapPolicy {
    fn default() -> Self {
        Self {
            default_scale: 1.0,
            default_prism_mode: "auto".to_string(),
            ime_enabled: true,
            ime_engine: "fcitx5".to_string(),
        }
    }
}

/// Desired runtime IME state tracked via `org.veyra.Services1.Config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImeDesiredState {
    pub enabled: bool,
    pub engine: String,
}

impl Default for ImeDesiredState {
    fn default() -> Self {
        Self {
            enabled: true,
            engine: "fcitx5".to_string(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct PartialConfig {
    #[serde(default)]
    display: PartialDisplay,
    #[serde(default)]
    input: PartialInput,
}

#[derive(Debug, Default, Deserialize)]
struct PartialDisplay {
    default_scale: Option<f64>,
    default_prism_mode: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct PartialInput {
    ime_enabled: Option<bool>,
    ime_engine: Option<String>,
}

/// Invoke `veyra-services --print-config` once without claiming D-Bus so session startup
/// obeys `~/.config/veyra/config.toml` from frame zero without a competing config parser.
pub async fn probe_bootstrap_policy(
    services_bin: &Path,
    config_path: Option<&Path>,
    timeout: Duration,
) -> anyhow::Result<BootstrapPolicy> {
    let mut cmd = Command::new(services_bin);
    if let Some(cfg) = config_path {
        cmd.arg("--config").arg(cfg);
    }
    cmd.arg("--print-config");

    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .with_context(|| {
            format!(
                "timed out running {} --print-config",
                services_bin.display()
            )
        })?
        .with_context(|| format!("failed spawning {} --print-config", services_bin.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "{} --print-config failed with status {:?}: {}",
            services_bin.display(),
            output.status.code(),
            stderr.trim()
        );
    }

    let parsed: PartialConfig = serde_json::from_slice(&output.stdout)
        .context("failed parsing JSON from veyra-services --print-config")?;
    let mut policy = BootstrapPolicy::default();
    if let Some(scale) = parsed.display.default_scale
        && scale.is_finite()
        && scale > 0.0
    {
        policy.default_scale = scale;
    }
    if let Some(mode) = parsed.display.default_prism_mode
        && !mode.is_empty()
    {
        policy.default_prism_mode = mode;
    }
    if let Some(enabled) = parsed.input.ime_enabled {
        policy.ime_enabled = enabled;
    }
    if let Some(engine) = parsed.input.ime_engine
        && !engine.is_empty()
    {
        policy.ime_engine = engine;
    }
    Ok(policy)
}

/// Extract `input.ime_enabled` and `input.ime_engine` from a serialized `VeyraConfig` JSON object.
pub fn extract_ime_state(cfg_json: &JsonValue) -> Option<ImeDesiredState> {
    let input = cfg_json.get("input")?;
    let enabled = input.get("ime_enabled")?.as_bool()?;
    let engine = input
        .get("ime_engine")
        .and_then(|v| v.as_str())
        .unwrap_or("fcitx5")
        .to_string();
    Some(ImeDesiredState { enabled, engine })
}

/// Subscribe to `org.veyra.Services1.Config` (`ConfigChanged`) so runtime `input.ime_enabled`
/// toggles in `veyra-settings` or `config.toml` immediately start/stop `fcitx5`.
pub fn spawn_ime_config_watcher(
    dbus_address: Option<String>,
    tx: watch::Sender<ImeDesiredState>,
    mut shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut backoff = Duration::from_millis(300);

        loop {
            if *shutdown.borrow() {
                return;
            }

            let conn_res = match &dbus_address {
                Some(addr) => match zbus::connection::Builder::address(addr.as_str()) {
                    Ok(builder) => builder.build().await,
                    Err(err) => Err(err),
                },
                None => Connection::session().await,
            };

            let conn = match conn_res {
                Ok(c) => c,
                Err(err) => {
                    debug!(?err, "IME D-Bus config watcher could not connect yet");
                    tokio::select! {
                        _ = sleep(backoff) => {}
                        _ = shutdown.changed() => return,
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(2));
                    continue;
                }
            };

            let proxy = match Proxy::new(
                &conn,
                "org.veyra.Services1",
                "/org/veyra/Services1/Config",
                "org.veyra.Services1.Config",
            )
            .await
            {
                Ok(p) => p,
                Err(err) => {
                    debug!(?err, "Failed constructing org.veyra.Services1.Config proxy");
                    tokio::select! {
                        _ = sleep(backoff) => {}
                        _ = shutdown.changed() => return,
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(2));
                    continue;
                }
            };

            if let Ok(cfg_str) = proxy.call::<_, _, String>("GetConfigJson", &()).await
                && let Ok(val) = serde_json::from_str::<JsonValue>(&cfg_str)
                && let Some(next_ime) = extract_ime_state(&val)
            {
                tx.send_if_modified(|cur| {
                    if *cur != next_ime {
                        *cur = next_ime;
                        true
                    } else {
                        false
                    }
                });
            }

            let mut changed_stream = match proxy.receive_signal("ConfigChanged").await {
                Ok(stream) => {
                    backoff = Duration::from_millis(300);
                    stream
                }
                Err(err) => {
                    warn!(?err, "Failed subscribing to ConfigChanged signal");
                    tokio::select! {
                        _ = sleep(backoff) => {}
                        _ = shutdown.changed() => return,
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(2));
                    continue;
                }
            };

            loop {
                tokio::select! {
                    biased;
                    res = shutdown.changed() => {
                        if res.is_err() || *shutdown.borrow() {
                            return;
                        }
                    }
                    msg = stream_compat::next_msg(&mut changed_stream) => {
                        let Some(msg) = msg else {
                            debug!("ConfigChanged signal stream ended; reconnecting");
                            break;
                        };
                        if let Ok((_changed_keys, cfg_str)) = msg.body().deserialize::<(Vec<String>, String)>()
                            && let Ok(val) = serde_json::from_str::<JsonValue>(&cfg_str)
                            && let Some(next_ime) = extract_ime_state(&val)
                        {
                            tx.send_if_modified(|cur| {
                                if *cur != next_ime {
                                    *cur = next_ime;
                                    true
                                } else {
                                    false
                                }
                            });
                        }
                    }
                }
            }
        }
    })
}

mod stream_compat {
    use std::{
        future::Future,
        pin::Pin,
        task::{Context, Poll},
    };
    use zbus::proxy::SignalStream;

    pub fn next_msg<'a, 'b>(stream: &'a mut SignalStream<'b>) -> NextMsg<'a, 'b> {
        NextMsg(stream)
    }

    pub struct NextMsg<'a, 'b>(&'a mut SignalStream<'b>);

    impl Future for NextMsg<'_, '_> {
        type Output = Option<zbus::Message>;

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            use zbus::export::futures_core::Stream;
            Pin::new(&mut *self.0).poll_next(cx)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extract_ime_state_parses_enabled_and_engine() {
        let v = json!({
            "input": {
                "ime_enabled": false,
                "ime_engine": "none"
            }
        });
        assert_eq!(
            extract_ime_state(&v),
            Some(ImeDesiredState {
                enabled: false,
                engine: "none".to_string()
            })
        );
    }
}
