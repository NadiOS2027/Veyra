//! Authoritative read-only mirror of `org.veyra.Services1.Config` for
//! `org.freedesktop.impl.portal.Settings` (ADR-014).

use std::{collections::HashMap, sync::Arc, time::Duration};

use serde_json::Value as JsonValue;
use tokio::{
    sync::{RwLock, watch},
    task::JoinHandle,
    time::sleep,
};
use tracing::{debug, warn};
use zbus::{
    Connection, Proxy,
    object_server::SignalEmitter,
    zvariant::{OwnedValue, Value},
};

use crate::{PORTAL_OBJECT_PATH, portal::SettingsPortal};

/// Snapshot of desktop appearance/language settings mirrored into Freedesktop Settings portal.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceSnapshot {
    /// Freedesktop spec: `0` = no preference, `1` = prefer dark, `2` = prefer light.
    pub color_scheme: u32,
    /// Normalized sRGB accent tuple `(r, g, b)` in `[0.0, 1.0]`.
    pub accent_rgb: (f64, f64, f64),
    /// Freedesktop spec: `0` = normal, `1` = higher contrast.
    pub contrast: u32,
    pub font_family: String,
    pub mono_font_family: String,
    pub corner_radius: f64,
    pub language: String,
}

impl Default for AppearanceSnapshot {
    fn default() -> Self {
        Self {
            color_scheme: 1,
            accent_rgb: (244.0 / 255.0, 143.0 / 255.0, 177.0 / 255.0),
            contrast: 0,
            font_family: "Inter".to_string(),
            mono_font_family: "JetBrains Mono".to_string(),
            corner_radius: 12.0,
            language: "zh_CN".to_string(),
        }
    }
}

impl AppearanceSnapshot {
    pub fn from_config_json(val: &JsonValue) -> Self {
        let mut snap = Self::default();
        if let Some(app) = val.get("appearance") {
            if let Some(cs) = app.get("color_scheme").and_then(|v| v.as_str()) {
                snap.color_scheme = parse_color_scheme(cs);
            }
            if let Some(hex) = app.get("accent_color").and_then(|v| v.as_str())
                && let Some(rgb) = parse_hex_rgb(hex)
            {
                snap.accent_rgb = rgb;
            }
            if let Some(f) = app.get("font_family").and_then(|v| v.as_str())
                && !f.is_empty()
            {
                snap.font_family = f.to_string();
            }
            if let Some(m) = app.get("mono_font_family").and_then(|v| v.as_str())
                && !m.is_empty()
            {
                snap.mono_font_family = m.to_string();
            }
            if let Some(r) = app.get("corner_radius").and_then(|v| v.as_f64())
                && r.is_finite()
            {
                snap.corner_radius = r;
            }
        }
        if let Some(lang) = val
            .get("shell")
            .and_then(|s| s.get("language"))
            .and_then(|v| v.as_str())
            && !lang.is_empty()
        {
            snap.language = lang.to_string();
        }
        snap
    }
}

pub fn parse_color_scheme(value: &str) -> u32 {
    match value {
        "dark" => 1,
        "light" => 2,
        _ => 0,
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let raw = hex.strip_prefix('#')?;
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&raw[0..2], 16).ok()? as f64 / 255.0;
    let g = u8::from_str_radix(&raw[2..4], 16).ok()? as f64 / 255.0;
    let b = u8::from_str_radix(&raw[4..6], 16).ok()? as f64 / 255.0;
    Some((r, g, b))
}

/// Evaluate Freedesktop `org.freedesktop.impl.portal.Settings.ReadAll` namespace globs.
pub fn namespace_matches(pattern: &str, namespace: &str) -> bool {
    if pattern.is_empty() || pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return namespace == prefix
            || namespace
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.'));
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return namespace.starts_with(prefix);
    }
    pattern == namespace
}

#[derive(Debug, Clone, Default)]
pub struct SettingsStore {
    inner: Arc<RwLock<AppearanceSnapshot>>,
}

impl SettingsStore {
    pub fn new(initial: AppearanceSnapshot) -> Self {
        Self {
            inner: Arc::new(RwLock::new(initial)),
        }
    }

    pub async fn snapshot(&self) -> AppearanceSnapshot {
        self.inner.read().await.clone()
    }

    pub async fn replace(&self, next: AppearanceSnapshot) -> AppearanceSnapshot {
        let mut guard = self.inner.write().await;
        let prev = guard.clone();
        *guard = next;
        prev
    }

    pub async fn read_all(
        &self,
        namespaces: &[String],
    ) -> HashMap<String, HashMap<String, OwnedValue>> {
        let snap = self.snapshot().await;
        let all = all_namespace_maps(&snap);
        if namespaces.is_empty() {
            return all;
        }
        all.into_iter()
            .filter(|(ns, _)| namespaces.iter().any(|pat| namespace_matches(pat, ns)))
            .collect()
    }

    pub async fn read_key(&self, namespace: &str, key: &str) -> Option<OwnedValue> {
        let snap = self.snapshot().await;
        let mut all = all_namespace_maps(&snap);
        all.get_mut(namespace)?.remove(key)
    }
}

fn owned<V>(val: V) -> OwnedValue
where
    V: Into<Value<'static>>,
{
    OwnedValue::try_from(val.into()).expect("primitive zvariant OwnedValue conversion")
}

fn all_namespace_maps(snap: &AppearanceSnapshot) -> HashMap<String, HashMap<String, OwnedValue>> {
    let mut freedesktop = HashMap::new();
    freedesktop.insert("color-scheme".to_string(), owned(snap.color_scheme));
    freedesktop.insert("accent-color".to_string(), owned(snap.accent_rgb));
    freedesktop.insert("contrast".to_string(), owned(snap.contrast));

    let mut veyra = HashMap::new();
    veyra.insert("color-scheme".to_string(), owned(snap.color_scheme));
    veyra.insert("accent-color".to_string(), owned(snap.accent_rgb));
    veyra.insert("font-family".to_string(), owned(snap.font_family.clone()));
    veyra.insert(
        "mono-font-family".to_string(),
        owned(snap.mono_font_family.clone()),
    );
    veyra.insert("corner-radius".to_string(), owned(snap.corner_radius));
    veyra.insert("language".to_string(), owned(snap.language.clone()));

    let mut gnome_wm = HashMap::new();
    gnome_wm.insert("button-layout".to_string(), owned(":".to_string()));

    let mut root = HashMap::new();
    root.insert("org.freedesktop.appearance".to_string(), freedesktop);
    root.insert("org.veyra.appearance".to_string(), veyra);
    root.insert("org.gnome.desktop.wm.preferences".to_string(), gnome_wm);
    root
}

async fn emit_diff_signals(
    conn: &Connection,
    prev: &AppearanceSnapshot,
    next: &AppearanceSnapshot,
) {
    let Ok(emitter) = SignalEmitter::new(conn, PORTAL_OBJECT_PATH) else {
        return;
    };

    if prev.color_scheme != next.color_scheme {
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.freedesktop.appearance",
            "color-scheme",
            Value::from(next.color_scheme),
        )
        .await;
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.veyra.appearance",
            "color-scheme",
            Value::from(next.color_scheme),
        )
        .await;
    }

    if prev.accent_rgb != next.accent_rgb {
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.freedesktop.appearance",
            "accent-color",
            Value::from(next.accent_rgb),
        )
        .await;
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.veyra.appearance",
            "accent-color",
            Value::from(next.accent_rgb),
        )
        .await;
    }

    if prev.contrast != next.contrast {
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.freedesktop.appearance",
            "contrast",
            Value::from(next.contrast),
        )
        .await;
    }

    if prev.font_family != next.font_family {
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.veyra.appearance",
            "font-family",
            Value::from(next.font_family.as_str()),
        )
        .await;
    }

    if prev.language != next.language {
        let _ = SettingsPortal::setting_changed(
            &emitter,
            "org.veyra.appearance",
            "language",
            Value::from(next.language.as_str()),
        )
        .await;
    }
}

/// Continuously mirror `org.veyra.Services1.Config` (`GetConfigJson` + `ConfigChanged`) into
/// `SettingsStore` and emit `org.freedesktop.impl.portal.Settings::SettingChanged`.
pub fn spawn_services_settings_sync(
    portal_conn: Connection,
    store: SettingsStore,
    services_bus_address: Option<String>,
    mut shutdown: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut backoff = Duration::from_millis(250);

        loop {
            if *shutdown.borrow() {
                return;
            }

            let svc_conn = match &services_bus_address {
                Some(addr) => match zbus::connection::Builder::address(addr.as_str()) {
                    Ok(builder) => builder.build().await,
                    Err(err) => Err(err),
                },
                None => Ok(portal_conn.clone()),
            };

            let svc_conn = match svc_conn {
                Ok(c) => c,
                Err(err) => {
                    debug!(?err, "Portal settings sync waiting for D-Bus connection");
                    tokio::select! {
                        _ = sleep(backoff) => {}
                        _ = shutdown.changed() => return,
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(2));
                    continue;
                }
            };

            let proxy = match Proxy::new(
                &svc_conn,
                "org.veyra.Services1",
                "/org/veyra/Services1/Config",
                "org.veyra.Services1.Config",
            )
            .await
            {
                Ok(p) => p,
                Err(err) => {
                    debug!(?err, "Portal settings sync proxy build failed");
                    tokio::select! {
                        _ = sleep(backoff) => {}
                        _ = shutdown.changed() => return,
                    }
                    backoff = (backoff * 2).min(Duration::from_secs(2));
                    continue;
                }
            };

            // Subscribe before initial read so updates arriving in between aren't missed.
            let mut stream = match proxy.receive_signal("ConfigChanged").await {
                Ok(s) => s,
                Err(err) => {
                    warn!(
                        ?err,
                        "Portal settings sync failed subscribing ConfigChanged"
                    );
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
            {
                let next = AppearanceSnapshot::from_config_json(&val);
                let prev = store.replace(next.clone()).await;
                if prev != next {
                    emit_diff_signals(&portal_conn, &prev, &next).await;
                }
                backoff = Duration::from_millis(250);
            } else {
                tokio::select! {
                    _ = sleep(backoff) => {}
                    _ = shutdown.changed() => return,
                }
                backoff = (backoff * 2).min(Duration::from_secs(2));
                continue;
            }

            loop {
                tokio::select! {
                    biased;
                    res = shutdown.changed() => {
                        if res.is_err() || *shutdown.borrow() {
                            return;
                        }
                    }
                    msg = stream_compat::next_msg(&mut stream) => {
                        let Some(msg) = msg else {
                            debug!("Services ConfigChanged stream closed; reconnecting");
                            break;
                        };
                        if let Ok((_keys, cfg_str)) = msg.body().deserialize::<(Vec<String>, String)>()
                            && let Ok(val) = serde_json::from_str::<JsonValue>(&cfg_str)
                        {
                            let next = AppearanceSnapshot::from_config_json(&val);
                            let prev = store.replace(next.clone()).await;
                            if prev != next {
                                emit_diff_signals(&portal_conn, &prev, &next).await;
                            }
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
    fn hex_rgb_color_scheme_and_namespace_matching() {
        assert_eq!(parse_color_scheme("dark"), 1);
        assert_eq!(parse_color_scheme("light"), 2);
        assert_eq!(parse_color_scheme("other"), 0);

        let rgb = parse_hex_rgb("#FF8000").expect("hex");
        assert!((rgb.0 - 1.0).abs() < 1e-6);
        assert!((rgb.1 - (128.0 / 255.0)).abs() < 1e-6);
        assert!(rgb.2.abs() < 1e-6);
        assert!(parse_hex_rgb("invalid").is_none());

        assert!(namespace_matches("", "org.freedesktop.appearance"));
        assert!(namespace_matches(
            "org.freedesktop.*",
            "org.freedesktop.appearance"
        ));
        assert!(namespace_matches(
            "org.freedesktop.appearance",
            "org.freedesktop.appearance"
        ));
        assert!(!namespace_matches(
            "org.gnome.*",
            "org.freedesktop.appearance"
        ));
    }

    #[tokio::test]
    async fn settings_store_reads_namespaces_and_keys() {
        let snap = AppearanceSnapshot::from_config_json(&json!({
            "appearance": {
                "color_scheme": "light",
                "accent_color": "#00FF00",
                "font_family": "Noto Sans"
            },
            "shell": { "language": "zh_CN" }
        }));
        let store = SettingsStore::new(snap);

        let all = store.read_all(&["org.freedesktop.*".to_string()]).await;
        assert!(all.contains_key("org.freedesktop.appearance"));
        assert!(!all.contains_key("org.veyra.appearance"));

        let cs = store
            .read_key("org.freedesktop.appearance", "color-scheme")
            .await
            .expect("color-scheme");
        assert_eq!(u32::try_from(cs).unwrap(), 2);

        let gnome_all = store.read_all(&["org.gnome.*".to_string()]).await;
        assert!(gnome_all.contains_key("org.gnome.desktop.wm.preferences"));

        let layout = store
            .read_key("org.gnome.desktop.wm.preferences", "button-layout")
            .await
            .expect("button-layout");
        assert_eq!(String::try_from(layout).unwrap(), ":");
    }
}
