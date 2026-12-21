//! Session D-Bus service (`org.veyra.Services1`) exposing authoritative config
//! management (`/org/veyra/Services1/Config`) and system adapters
//! (`/org/veyra/Services1/System`).

use serde_json::{Value as JsonValue, json};
use tokio::task::JoinHandle;
use tracing::{debug, warn};
use zbus::{Connection, interface, object_server::SignalEmitter};

use crate::{
    adapters,
    config::{CURRENT_SCHEMA_VERSION, VeyraConfig},
    state::{ServiceEvent, ServiceState},
};

pub const DBUS_BUS_NAME: &str = "org.veyra.Services1";
pub const DBUS_CONFIG_PATH: &str = "/org/veyra/Services1/Config";
pub const DBUS_SYSTEM_PATH: &str = "/org/veyra/Services1/System";
pub const DBUS_CLIPBOARD_PATH: &str = "/org/veyra/Services1/Clipboard";

/// D-Bus interface `org.veyra.Services1.Config` at `/org/veyra/Services1/Config`.
pub struct ConfigInterface {
    pub state: ServiceState,
}

fn mutation_reply(
    ok: bool,
    changed_keys: Vec<String>,
    requested: &VeyraConfig,
    applied: &VeyraConfig,
    effective: &crate::state::EffectiveStateSnapshot,
    error: Option<String>,
) -> String {
    json!({
        "ok": ok,
        "changed_keys": changed_keys,
        "requested": requested,
        "applied": applied,
        "effective": effective,
        "error": error,
    })
    .to_string()
}

#[interface(name = "org.veyra.Services1.Config")]
impl ConfigInterface {
    async fn get_schema_version(&self) -> u32 {
        CURRENT_SCHEMA_VERSION
    }

    async fn get_config_path(&self) -> String {
        self.state
            .inner
            .read()
            .await
            .config_path
            .display()
            .to_string()
    }

    async fn get_config_json(&self) -> String {
        let guard = self.state.inner.read().await;
        serde_json::to_string(&guard.applied_config).unwrap_or_else(|_| "{}".to_string())
    }

    async fn get_config_toml(&self) -> String {
        let guard = self.state.inner.read().await;
        guard.applied_config.to_toml_string().unwrap_or_default()
    }

    async fn get_value(&self, key: &str) -> String {
        let guard = self.state.inner.read().await;
        match guard.applied_config.get_value_json(key) {
            Ok(value) => json!({ "ok": true, "key": key, "value": value }).to_string(),
            Err(err) => json!({ "ok": false, "key": key, "error": err.to_string() }).to_string(),
        }
    }

    async fn set_value(&self, key: &str, value_json: &str) -> String {
        match self.state.set_value_and_persist(key, value_json).await {
            Ok((changed_keys, _)) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    true,
                    changed_keys,
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    None,
                )
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    false,
                    Vec::new(),
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    Some(err.to_string()),
                )
            }
        }
    }

    async fn patch_config_json(&self, patch_json: &str) -> String {
        match self.state.patch_and_persist(patch_json).await {
            Ok((changed_keys, _)) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    true,
                    changed_keys,
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    None,
                )
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    false,
                    Vec::new(),
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    Some(err.to_string()),
                )
            }
        }
    }

    async fn reload_from_disk(&self) -> String {
        let path = {
            let guard = self.state.inner.read().await;
            guard.config_path.clone()
        };
        match tokio::fs::read_to_string(&path).await {
            Ok(raw) => {
                let hash = crate::config::content_hash(raw.as_bytes());
                match self.state.reload_from_disk_raw(&raw, hash).await {
                    Ok(changed_keys) => {
                        let guard = self.state.inner.read().await;
                        mutation_reply(
                            true,
                            changed_keys,
                            &guard.requested_config,
                            &guard.applied_config,
                            &guard.effective,
                            None,
                        )
                    }
                    Err(err) => {
                        let guard = self.state.inner.read().await;
                        mutation_reply(
                            false,
                            Vec::new(),
                            &guard.requested_config,
                            &guard.applied_config,
                            &guard.effective,
                            Some(err.to_string()),
                        )
                    }
                }
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    false,
                    Vec::new(),
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    Some(err.to_string()),
                )
            }
        }
    }

    async fn reset_defaults(&self) -> String {
        match self.state.reset_to_baseline().await {
            Ok((changed_keys, _)) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    true,
                    changed_keys,
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    None,
                )
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    false,
                    Vec::new(),
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    Some(err.to_string()),
                )
            }
        }
    }

    async fn preview_display_config(&self, patch_json: &str) -> String {
        match self.state.preview_display_config(patch_json, 15).await {
            Ok((changed_keys, _, token)) => {
                let guard = self.state.inner.read().await;
                json!({
                    "ok": true,
                    "token": token,
                    "changed_keys": changed_keys,
                    "requested": &guard.requested_config,
                    "applied": &guard.applied_config,
                    "effective": &guard.effective,
                    "error": JsonValue::Null,
                })
                .to_string()
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                json!({
                    "ok": false,
                    "token": "",
                    "changed_keys": Vec::<String>::new(),
                    "requested": &guard.requested_config,
                    "applied": &guard.applied_config,
                    "effective": &guard.effective,
                    "error": err.to_string(),
                })
                .to_string()
            }
        }
    }

    async fn confirm_display_config(&self, token: &str) -> String {
        match self.state.confirm_display_config(token).await {
            Ok((changed_keys, _)) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    true,
                    changed_keys,
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    None,
                )
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    false,
                    Vec::new(),
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    Some(err.to_string()),
                )
            }
        }
    }

    async fn revert_display_config(&self) -> String {
        match self.state.revert_display_config().await {
            Ok((changed_keys, _)) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    true,
                    changed_keys,
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    None,
                )
            }
            Err(err) => {
                let guard = self.state.inner.read().await;
                mutation_reply(
                    false,
                    Vec::new(),
                    &guard.requested_config,
                    &guard.applied_config,
                    &guard.effective,
                    Some(err.to_string()),
                )
            }
        }
    }

    async fn get_effective_state_json(&self) -> String {
        let guard = self.state.inner.read().await;
        serde_json::to_string(&guard.effective).unwrap_or_else(|_| "{}".to_string())
    }

    #[zbus(signal)]
    async fn config_changed(
        emitter: &SignalEmitter<'_>,
        changed_keys: Vec<String>,
        config_json: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn effective_state_changed(
        emitter: &SignalEmitter<'_>,
        state_json: &str,
    ) -> zbus::Result<()>;
}

/// D-Bus interface `org.veyra.Services1.System` at `/org/veyra/Services1/System`.
pub struct SystemInterface {
    pub state: ServiceState,
}

fn action_reply(res: Result<(), String>, snapshot: &adapters::SystemSnapshot) -> String {
    match res {
        Ok(()) => json!({ "ok": true, "snapshot": snapshot }).to_string(),
        Err(err) => json!({ "ok": false, "error": err, "snapshot": snapshot }).to_string(),
    }
}

#[interface(name = "org.veyra.Services1.System")]
impl SystemInterface {
    async fn get_system_snapshot_json(&self) -> String {
        let snap = adapters::collect_system_snapshot().await;
        serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string())
    }

    async fn set_audio_volume(&self, volume: f64) -> String {
        let res = adapters::set_audio_volume(volume).await;
        let snap = adapters::collect_system_snapshot().await;
        action_reply(res, &snap)
    }

    async fn set_audio_muted(&self, muted: bool) -> String {
        let res = adapters::set_audio_muted(muted).await;
        let snap = adapters::collect_system_snapshot().await;
        action_reply(res, &snap)
    }

    async fn set_wifi_enabled(&self, enabled: bool) -> String {
        let res = adapters::set_wifi_enabled(enabled).await;
        let snap = adapters::collect_system_snapshot().await;
        action_reply(res, &snap)
    }

    async fn set_bluetooth_enabled(&self, enabled: bool) -> String {
        match crate::bluetooth::set_bluetooth_enabled(&self.state, enabled).await {
            Ok(bt_payload) => {
                let snap = adapters::collect_system_snapshot().await;
                json!({
                    "ok": true,
                    "bluetooth": bt_payload,
                    "snapshot": snap,
                })
                .to_string()
            }
            Err(bt_err) => {
                let res = adapters::set_bluetooth_enabled(enabled).await;
                let snap = adapters::collect_system_snapshot().await;
                match res {
                    Ok(()) => json!({ "ok": true, "snapshot": snap }).to_string(),
                    Err(cli_err) => json!({
                        "ok": false,
                        "error": format!("{bt_err}; fallback: {cli_err}"),
                        "snapshot": snap,
                    })
                    .to_string(),
                }
            }
        }
    }

    async fn get_bluetooth_adapters_json(&self) -> String {
        crate::bluetooth::get_adapters_json(&self.state)
            .await
            .to_string()
    }

    async fn select_bluetooth_adapter(&self, address: &str) -> String {
        match crate::bluetooth::select_bluetooth_adapter(&self.state, address).await {
            Ok(payload) => payload.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    async fn pair_and_connect_bluetooth_device(&self, device_path: &str) -> String {
        match crate::bluetooth::pair_and_connect_device(&self.state, device_path).await {
            Ok(bt_payload) => json!({
                "ok": true,
                "device_path": device_path,
                "bluetooth": bt_payload,
            })
            .to_string(),
            Err(err) => json!({
                "ok": false,
                "device_path": device_path,
                "error": err,
            })
            .to_string(),
        }
    }

    async fn connect_bluetooth_device(&self, device_path: &str) -> String {
        match crate::bluetooth::connect_device(&self.state, device_path).await {
            Ok(bt_payload) => json!({
                "ok": true,
                "device_path": device_path,
                "bluetooth": bt_payload,
            })
            .to_string(),
            Err(err) => json!({
                "ok": false,
                "device_path": device_path,
                "error": err,
            })
            .to_string(),
        }
    }

    async fn create_virtual_output(
        &self,
        name: &str,
        width: i32,
        height: i32,
        refresh_mhz: i32,
        scale: f64,
        exclusive: bool,
    ) -> String {
        match crate::compositor_bridge::send_compositor_command(json!({
            "version": 1,
            "cmd": "create_virtual_output",
            "name": name,
            "width": width,
            "height": height,
            "refresh_mhz": refresh_mhz,
            "scale": scale,
            "exclusive": exclusive,
        }))
        .await
        {
            Ok(reply) => reply.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    async fn destroy_virtual_output(&self, name: &str) -> String {
        match crate::compositor_bridge::send_compositor_command(json!({
            "version": 1,
            "cmd": "destroy_virtual_output",
            "name": name,
        }))
        .await
        {
            Ok(reply) => reply.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    async fn set_remote_config(&self, physical_dpms_off: i32, allow_lock_screen: i32) -> String {
        let mut cmd = serde_json::Map::new();
        cmd.insert("version".to_string(), json!(1));
        cmd.insert("cmd".to_string(), json!("set_remote_config"));
        if physical_dpms_off >= 0 {
            cmd.insert("physical_dpms_off".to_string(), json!(physical_dpms_off != 0));
        }
        if allow_lock_screen >= 0 {
            cmd.insert("allow_lock_screen".to_string(), json!(allow_lock_screen != 0));
        }
        match crate::compositor_bridge::send_compositor_command(JsonValue::Object(cmd)).await {
            Ok(reply) => reply.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    async fn get_compositor_outputs_json(&self) -> String {
        match crate::compositor_bridge::query_compositor_state().await {
            Ok(state) => json!({
                "ok": true,
                "outputs": state.get("outputs").cloned().unwrap_or_else(|| json!([])),
                "remote_physical_dpms_off": state.get("remote_physical_dpms_off").and_then(JsonValue::as_bool).unwrap_or(false),
                "allow_remote_lock_screen": state.get("allow_remote_lock_screen").and_then(JsonValue::as_bool).unwrap_or(true),
            })
            .to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    #[zbus(signal)]
    async fn system_changed(emitter: &SignalEmitter<'_>, snapshot_json: &str) -> zbus::Result<()>;
}

/// D-Bus interface `org.veyra.Services1.Clipboard` at `/org/veyra/Services1/Clipboard`.
pub struct ClipboardInterface {
    pub state: ServiceState,
}

#[interface(name = "org.veyra.Services1.Clipboard")]
impl ClipboardInterface {
    async fn get_history_json(&self) -> String {
        self.state.clipboard.history_json().await
    }

    async fn copy_entry(&self, id: &str) -> String {
        let res = self.state.clipboard.copy_entry(id, None).await;
        let history_json = self.state.clipboard.history_json().await;
        match res {
            Ok(entry) => json!({ "ok": true, "entry": entry, "history_json": history_json }).to_string(),
            Err(err) => json!({ "ok": false, "error": err, "history_json": history_json }).to_string(),
        }
    }

    async fn set_pinned(&self, id: &str, pinned: bool) -> String {
        let res = self.state.clipboard.set_pinned(id, pinned).await;
        let history_json = self.state.clipboard.history_json().await;
        match res {
            Ok(entry) => json!({ "ok": true, "entry": entry, "history_json": history_json }).to_string(),
            Err(err) => json!({ "ok": false, "error": err, "history_json": history_json }).to_string(),
        }
    }

    async fn delete_entry(&self, id: &str) -> String {
        let res = self.state.clipboard.delete_entry(id).await;
        let history_json = self.state.clipboard.history_json().await;
        match res {
            Ok(()) => json!({ "ok": true, "history_json": history_json }).to_string(),
            Err(err) => json!({ "ok": false, "error": err, "history_json": history_json }).to_string(),
        }
    }

    async fn clear_history(&self, keep_pinned: bool) -> String {
        let removed = self.state.clipboard.clear_history(keep_pinned).await;
        let history_json = self.state.clipboard.history_json().await;
        json!({ "ok": true, "removed": removed, "history_json": history_json }).to_string()
    }

    async fn record_text(&self, text: &str) -> String {
        let enabled = {
            let guard = self.state.inner.read().await;
            guard.applied_config.services.clipboard_history_enabled
        };
        if !enabled {
            return json!({ "ok": false, "error": "clipboard_history_disabled" }).to_string();
        }
        let entry = self.state.clipboard.record_text(text.to_string()).await;
        json!({ "ok": entry.is_some(), "entry": entry }).to_string()
    }

    async fn record_image(&self, mime_type: &str, bytes: Vec<u8>) -> String {
        let enabled = {
            let guard = self.state.inner.read().await;
            guard.applied_config.services.clipboard_history_enabled
        };
        if !enabled {
            return json!({ "ok": false, "error": "clipboard_history_disabled" }).to_string();
        }
        match self.state.clipboard.record_image_bytes(mime_type, &bytes).await {
            Ok(entry) => json!({ "ok": entry.is_some(), "entry": entry }).to_string(),
            Err(err) => json!({ "ok": false, "error": err.to_string() }).to_string(),
        }
    }

    #[zbus(signal)]
    async fn history_changed(emitter: &SignalEmitter<'_>, history_json: &str) -> zbus::Result<()>;
}

/// Register both interfaces + claim `org.veyra.Services1` on `conn`, and spawn
/// the signal forwarding task from `state.events_tx`.
pub async fn serve_on_connection(
    conn: &Connection,
    state: ServiceState,
) -> zbus::Result<JoinHandle<()>> {
    conn.object_server()
        .at(
            DBUS_CONFIG_PATH,
            ConfigInterface {
                state: state.clone(),
            },
        )
        .await?;
    conn.object_server()
        .at(
            DBUS_SYSTEM_PATH,
            SystemInterface {
                state: state.clone(),
            },
        )
        .await?;
    conn.object_server()
        .at(
            DBUS_CLIPBOARD_PATH,
            ClipboardInterface {
                state: state.clone(),
            },
        )
        .await?;
    conn.request_name(DBUS_BUS_NAME).await?;

    let mut rx = state.events_tx.subscribe();
    let mut clip_rx = state.clipboard.subscribe();
    let conn_clone = conn.clone();
    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                ev = rx.recv() => match ev {
                    Ok(ServiceEvent::ConfigChanged {
                        changed_keys,
                        config,
                    }) => {
                        let iface_ref = conn_clone
                            .object_server()
                            .interface::<_, ConfigInterface>(DBUS_CONFIG_PATH)
                            .await;
                        if let Ok(iface) = iface_ref {
                            let json_str = serde_json::to_string(config.as_ref())
                                .unwrap_or_else(|_| JsonValue::Object(Default::default()).to_string());
                            if let Err(err) = ConfigInterface::config_changed(
                                iface.signal_emitter(),
                                changed_keys,
                                &json_str,
                            )
                            .await
                            {
                                warn!(?err, "Failed emitting ConfigChanged D-Bus signal");
                            }
                        }
                    }
                    Ok(ServiceEvent::EffectiveStateChanged(eff)) => {
                        let iface_ref = conn_clone
                            .object_server()
                            .interface::<_, ConfigInterface>(DBUS_CONFIG_PATH)
                            .await;
                        if let Ok(iface) = iface_ref {
                            let json_str =
                                serde_json::to_string(&eff).unwrap_or_else(|_| "{}".to_string());
                            if let Err(err) = ConfigInterface::effective_state_changed(
                                iface.signal_emitter(),
                                &json_str,
                            )
                            .await
                            {
                                debug!(?err, "Failed emitting EffectiveStateChanged signal");
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                },
                clip_ev = clip_rx.recv() => match clip_ev {
                    Ok(history_json) => {
                        let iface_ref = conn_clone
                            .object_server()
                            .interface::<_, ClipboardInterface>(DBUS_CLIPBOARD_PATH)
                            .await;
                        if let Ok(iface) = iface_ref
                            && let Err(err) = ClipboardInterface::history_changed(
                                iface.signal_emitter(),
                                &history_json,
                            )
                            .await
                        {
                            debug!(?err, "Failed emitting HistoryChanged D-Bus signal");
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });

    Ok(handle)
}
