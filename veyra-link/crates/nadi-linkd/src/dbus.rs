//! Session D-Bus service (`org.nadios.Link1`) for Nexus Settings, Veyra Shell, and Files.

use std::path::PathBuf;

use serde_json::json;
use tokio::sync::watch;
use tracing::{error, info, warn};
use zbus::object_server::SignalEmitter;
use zbus::{connection::Builder, interface};

use crate::daemon::{DaemonEvent, LinkDaemonRuntime};

pub const DBUS_NAME: &str = "org.nadios.Link1";
pub const DBUS_PATH: &str = "/org/nadios/Link1";

struct LinkDbusInterface {
    rt: LinkDaemonRuntime,
}

fn ok_json() -> String {
    json!({ "ok": true }).to_string()
}

fn err_json(msg: impl Into<String>) -> String {
    json!({ "ok": false, "error": msg.into() }).to_string()
}

#[interface(name = "org.nadios.Link1")]
impl LinkDbusInterface {
    async fn get_state_json(&self) -> String {
        serde_json::to_string(&self.rt.snapshot()).unwrap_or_else(|_| "{}".to_string())
    }

    async fn set_enabled(&self, enabled: bool) -> String {
        match self.rt.set_enabled(enabled) {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn set_device_name(&self, name: &str) -> String {
        match self.rt.set_device_name(name) {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn set_sync_paused(&self, paused: bool) -> String {
        match self.rt.set_sync_paused(paused) {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn set_download_dir(&self, path: &str) -> String {
        match self.rt.set_receive_dir(path) {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn set_peer_clipboard_enabled(&self, device_id: &str, enabled: bool) -> String {
        match self.rt.set_peer_clipboard_enabled(device_id, enabled) {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn start_pair(&self, device_id: &str) -> String {
        match self.rt.start_pair(device_id).await {
            Ok(session) => json!({ "ok": true, "session": session }).to_string(),
            Err(e) => err_json(e),
        }
    }

    async fn start_pair_direct(&self, ip: &str, port: u16) -> String {
        match self.rt.start_pair_direct(ip, port).await {
            Ok(session) => json!({ "ok": true, "session": session }).to_string(),
            Err(e) => err_json(e),
        }
    }

    async fn approve_pair(&self, session_id: &str) -> String {
        match self.rt.approve_pair(session_id).await {
            Ok(session) => json!({ "ok": true, "session": session }).to_string(),
            Err(e) => err_json(e),
        }
    }

    async fn reject_pair(&self, session_id: &str) -> String {
        match self.rt.reject_pair(session_id).await {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn unpair(&self, device_id: &str) -> String {
        match self.rt.unpair_peer(device_id) {
            Ok(()) => ok_json(),
            Err(e) => err_json(e),
        }
    }

    async fn send_files(&self, peer_id: &str, paths: Vec<String>) -> String {
        if paths.is_empty() {
            return err_json("未选择要发送的文件");
        }
        let rt = self.rt.clone();
        let pid = peer_id.to_string();
        let file_paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        tokio::spawn(async move {
            if let Err(err) = rt.send_files_to_peer(&pid, file_paths).await {
                warn!("background send_files_to_peer failed: {err}");
            }
        });
        ok_json()
    }

    async fn cancel_transfer(&self, batch_id: &str) -> String {
        self.rt.cancel_transfer(batch_id);
        ok_json()
    }

    async fn clear_transfers(&self) -> String {
        self.rt.clear_transfers();
        ok_json()
    }

    async fn exec_root_command(&self, peer_id: &str, command: &str, timeout_secs: u64) -> String {
        match self.rt.exec_root_command(peer_id, command, timeout_secs).await {
            Ok(resp) => json!({ "ok": true, "result": resp }).to_string(),
            Err(e) => err_json(e),
        }
    }

    async fn trigger_rescan(&self) -> String {
        self.rt.trigger_rescan().await;
        ok_json()
    }

    #[zbus(signal)]
    async fn state_changed(emitter: &SignalEmitter<'_>, state_json: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn pairing_requested(emitter: &SignalEmitter<'_>, pair_json: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn transfer_finished(emitter: &SignalEmitter<'_>, record_json: &str)
    -> zbus::Result<()>;
}

pub fn spawn_dbus_service(
    rt: LinkDaemonRuntime,
    mut shutdown_rx: watch::Receiver<bool>,
) -> anyhow::Result<tokio::task::JoinHandle<()>> {
    let mut events_rx = rt.subscribe_events();
    let iface = LinkDbusInterface { rt };

    let handle = tokio::spawn(async move {
        let conn = match Builder::session()
            .and_then(|b| b.name(DBUS_NAME))
            .and_then(|b| b.serve_at(DBUS_PATH, iface))
        {
            Ok(builder) => match builder.build().await {
                Ok(c) => {
                    info!("registered session D-Bus service {DBUS_NAME} at {DBUS_PATH}");
                    c
                }
                Err(err) => {
                    error!("failed building session D-Bus connection for {DBUS_NAME}: {err}");
                    return;
                }
            },
            Err(err) => {
                error!("failed configuring session D-Bus builder for {DBUS_NAME}: {err}");
                return;
            }
        };

        let Ok(iface_ref) = conn
            .object_server()
            .interface::<_, LinkDbusInterface>(DBUS_PATH)
            .await
        else {
            error!("failed obtaining LinkDbusInterface handle after registration");
            return;
        };

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                evt = events_rx.recv() => {
                    match evt {
                        Ok(DaemonEvent::StateChanged(snap)) => {
                            if let Ok(payload) = serde_json::to_string(&snap) {
                                let _ = LinkDbusInterface::state_changed(iface_ref.signal_emitter(), &payload).await;
                            }
                        }
                        Ok(DaemonEvent::PairingRequested(view)) => {
                            if let Ok(payload) = serde_json::to_string(&view) {
                                let _ = LinkDbusInterface::pairing_requested(iface_ref.signal_emitter(), &payload).await;
                            }
                        }
                        Ok(DaemonEvent::TransferFinished(rec)) => {
                            if let Ok(payload) = serde_json::to_string(&rec) {
                                let _ = LinkDbusInterface::transfer_finished(iface_ref.signal_emitter(), &payload).await;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    Ok(handle)
}
