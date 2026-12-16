//! Headless Link to Nadi OS runtime, mTLS endpoints, LAN peer monitor, and transfer engine.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use nadi_link_core::clipboard_model::{
    ClipboardMessage, SnapshotMetadata, ValidatedPayload, now_timestamp_ms,
};
use nadi_link_core::crypto::DeviceIdentity;
use nadi_link_core::discovery::{
    DiscoveryConfig, DiscoveryHandle, collect_local_lan_ips_v4,
};
use nadi_link_core::error::{ApiErrorBody, ErrorCode};
use nadi_link_core::limits::{
    CAP_CLIPBOARD, CAP_FILES, CAP_QR_PAIR, PROTOCOL_VERSION, format_human_size,
};
use nadi_link_core::mtls_http::{
    MtlsClient, MtlsServerHandle, PairingManager, PeerCallbacks, TlsAuthPolicy, UploadProgressFn,
    start_mtls_server,
};
use nadi_link_core::protocol::{
    ClipboardPushResponse, ClipboardSummary, DeviceTier, DiscoveredPeer, PairState,
    PairedPeerStatus, PendingPairView, Platform, RootExecRequest, RootExecResponse,
    TransferDirection, TransferRecord, TransferState, TrustedPeer,
};
use nadi_link_core::qr::{QrPairPayload, generate_qr_matrix};
use nadi_link_core::store::{TrustRegistry, load_or_create_identity, save_identity};
use nadi_link_core::transfer::ReceivedFile;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};
use tracing::{debug, info};
use uuid::Uuid;

use crate::clipboard::read_wayland_clipboard;
use crate::config::{
    LinkConfig, default_receive_dir, detect_platform, load_or_create_config, save_config,
};
use crate::dedup::DedupTracker;
use crate::notify::send_notification;
use crate::watcher::{LatestSnapshot, SharedDedup, apply_remote_clipboard, spawn_clipboard_watcher};

const MAX_TRANSFER_HISTORY: usize = 30;
const MONITOR_INTERVAL: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkDaemonSnapshot {
    pub enabled: bool,
    pub sync_paused: bool,
    pub device_id: String,
    pub device_name: String,
    pub fingerprint: String,
    pub platform: Platform,
    pub tier: DeviceTier,
    pub capabilities: Vec<String>,
    pub tls_port: u16,
    pub discovery_port: u16,
    pub receive_dir: String,
    pub lan_ips: Vec<String>,
    pub qr_uri: String,
    pub qr_size: usize,
    pub qr_modules: Vec<u8>,
    pub discovered_peers: Vec<DiscoveredPeer>,
    pub paired_peers: Vec<PairedPeerStatus>,
    pub pending_pairs: Vec<PendingPairView>,
    pub last_clipboard: Option<ClipboardSummary>,
    pub transfers: Vec<TransferRecord>,
}

#[derive(Debug, Clone)]
pub enum DaemonEvent {
    StateChanged(Box<LinkDaemonSnapshot>),
    PairingRequested(PendingPairView),
    TransferFinished(TransferRecord),
}

#[derive(Clone)]
pub struct LinkDaemonRuntime {
    pub state_dir: PathBuf,
    pub identity: Arc<DeviceIdentity>,
    pub trust: TrustRegistry,
    pub pairing: PairingManager,
    pub discovery: DiscoveryHandle,
    pub config: Arc<RwLock<LinkConfig>>,
    pub dedup: SharedDedup,
    pub latest_snapshot: LatestSnapshot,
    peer_status: Arc<RwLock<HashMap<String, PairedPeerStatus>>>,
    last_clipboard: Arc<RwLock<Option<ClipboardSummary>>>,
    transfers: Arc<RwLock<VecDeque<TransferRecord>>>,
    active_cancels: Arc<RwLock<HashMap<String, watch::Sender<bool>>>>,
    events_tx: broadcast::Sender<DaemonEvent>,
    shutdown_tx: watch::Sender<bool>,
}

impl LinkDaemonRuntime {
    pub fn subscribe_events(&self) -> broadcast::Receiver<DaemonEvent> {
        self.events_tx.subscribe()
    }

    pub fn snapshot(&self) -> LinkDaemonSnapshot {
        let cfg = self.config.read().expect("config lock poisoned").clone();
        let trusted = self.trust.list();
        let status_map = self
            .peer_status
            .read()
            .expect("peer_status lock poisoned")
            .clone();

        let mut paired_peers: Vec<PairedPeerStatus> = trusted
            .iter()
            .map(|tp| {
                let mut status = status_map.get(&tp.device_id).cloned().unwrap_or_else(|| {
                    PairedPeerStatus {
                        device_id: tp.device_id.clone(),
                        device_name: tp.device_name.clone(),
                        platform: tp.platform,
                        tier: tp.tier,
                        capabilities: tp.capabilities.clone(),
                        fingerprint: String::new(),
                        connected: false,
                        ip: tp.last_known_ip.clone(),
                        tls_port: tp.tls_port,
                        rtt_ms: None,
                        last_seen_ms: None,
                        clipboard_enabled: tp.clipboard_enabled,
                        allow_root_shell: tp.allow_root_shell,
                    }
                });
                status.clipboard_enabled = tp.clipboard_enabled;
                status.allow_root_shell = tp.allow_root_shell;
                status.tier = tp.tier;
                status.capabilities = tp.capabilities.clone();
                status
            })
            .collect();
        paired_peers.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then(a.device_name.cmp(&b.device_name))
        });

        let discovered_peers: Vec<DiscoveredPeer> = self
            .discovery
            .list_peers()
            .into_iter()
            .filter(|d| !d.is_trusted)
            .collect();

        let lan_ips: Vec<String> = collect_local_lan_ips_v4()
            .into_iter()
            .map(|ip| ip.to_string())
            .collect();
        let primary_ip = lan_ips
            .first()
            .cloned()
            .unwrap_or_else(|| "127.0.0.1".to_string());

        let qr_payload = QrPairPayload {
            protocol: PROTOCOL_VERSION,
            device_id: self.identity.device_id.clone(),
            device_name: self.identity.device_name(),
            platform: self.identity.platform,
            tier: self.identity.tier(),
            ip: primary_ip,
            tls_port: cfg.tls_port,
            pubkey_b64: self.identity.pubkey_b64(),
        };
        let qr_uri = qr_payload.to_uri();
        let (qr_size, qr_modules) = match generate_qr_matrix(&qr_uri) {
            Ok(m) => (m.size, m.modules),
            Err(_) => (0, Vec::new()),
        };

        LinkDaemonSnapshot {
            enabled: cfg.enabled,
            sync_paused: cfg.sync_paused,
            device_id: self.identity.device_id.clone(),
            device_name: self.identity.device_name(),
            fingerprint: self.identity.fingerprint(),
            platform: self.identity.platform,
            tier: self.identity.tier(),
            capabilities: self.identity.capabilities(),
            tls_port: cfg.tls_port,
            discovery_port: cfg.discovery_port,
            receive_dir: cfg.receive_dir.display().to_string(),
            lan_ips,
            qr_uri,
            qr_size,
            qr_modules,
            discovered_peers,
            paired_peers,
            pending_pairs: self.pairing.list_pending(),
            last_clipboard: self
                .last_clipboard
                .read()
                .expect("last_clipboard lock poisoned")
                .clone(),
            transfers: self
                .transfers
                .read()
                .expect("transfers lock poisoned")
                .iter()
                .cloned()
                .collect(),
        }
    }

    pub fn publish_snapshot(&self) {
        let snap = self.snapshot();
        let _ = self
            .events_tx
            .send(DaemonEvent::StateChanged(Box::new(snap)));
    }

    pub fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        {
            let mut guard = self.config.write().expect("config lock poisoned");
            guard.enabled = enabled;
            save_config(&self.state_dir, &guard).map_err(|e| e.to_string())?;
        }
        self.publish_snapshot();
        Ok(())
    }

    pub fn set_sync_paused(&self, paused: bool) -> Result<(), String> {
        {
            let mut guard = self.config.write().expect("config lock poisoned");
            guard.sync_paused = paused;
            save_config(&self.state_dir, &guard).map_err(|e| e.to_string())?;
        }
        self.publish_snapshot();
        Ok(())
    }

    pub fn set_device_name(&self, name: &str) -> Result<(), String> {
        let cleaned = name.trim();
        if cleaned.is_empty() {
            return Err("设备名称不能为空".to_string());
        }
        {
            let mut guard = self.config.write().expect("config lock poisoned");
            guard.device_name = cleaned.to_string();
            guard.device_name_customized = true;
            save_config(&self.state_dir, &guard).map_err(|e| e.to_string())?;
        }
        self.identity.set_device_name(cleaned);
        save_identity(&self.state_dir, &self.identity).map_err(|e| e.to_string())?;
        self.publish_snapshot();
        let rt = self.clone();
        tokio::spawn(async move {
            rt.discovery.announce_now().await;
        });
        Ok(())
    }

    pub fn set_receive_dir(&self, path_str: &str) -> Result<(), String> {
        let trimmed = path_str.trim();
        let path = if trimmed.is_empty() {
            default_receive_dir()
        } else {
            PathBuf::from(trimmed)
        };
        std::fs::create_dir_all(&path)
            .map_err(|e| format!("无法创建下载目录 {}: {e}", path.display()))?;
        {
            let mut guard = self.config.write().expect("config lock poisoned");
            guard.receive_dir = path;
            save_config(&self.state_dir, &guard).map_err(|e| e.to_string())?;
        }
        self.publish_snapshot();
        Ok(())
    }

    pub fn set_peer_clipboard_enabled(
        &self,
        device_id: &str,
        enabled: bool,
    ) -> Result<(), String> {
        self.trust
            .set_clipboard_enabled(device_id, enabled)
            .map_err(|e| e.to_string())?;
        self.publish_snapshot();
        Ok(())
    }

    pub async fn trigger_rescan(&self) {
        self.discovery.announce_now().await;
        probe_trusted_peers(self).await;
        self.publish_snapshot();
    }

    pub async fn start_pair(&self, device_id: &str) -> Result<PendingPairView, String> {
        let peer = self
            .discovery
            .get_peer(device_id)
            .ok_or_else(|| "未在局域网中发现该设备".to_string())?;
        let view = self
            .pairing
            .start_outgoing_pairing(&peer)
            .await
            .map_err(|e| e.to_string())?;
        let _ = self.events_tx.send(DaemonEvent::PairingRequested(view.clone()));
        self.publish_snapshot();
        Ok(view)
    }

    pub async fn start_pair_direct(&self, ip: &str, port: u16) -> Result<PendingPairView, String> {
        let clean_ip = ip.trim();
        if clean_ip.is_empty() {
            return Err("请输入目标 IP 地址".to_string());
        }
        let target_port = if port == 0 {
            self.config.read().expect("config lock poisoned").tls_port
        } else {
            port
        };
        let client = MtlsClient::new(self.identity.clone());
        let peer = client
            .probe_direct_peer(clean_ip, target_port)
            .await
            .map_err(|e| format!("无法连接 {clean_ip}:{target_port}: {e}"))?;
        let view = self
            .pairing
            .start_outgoing_pairing(&peer)
            .await
            .map_err(|e| e.to_string())?;
        let _ = self.events_tx.send(DaemonEvent::PairingRequested(view.clone()));
        self.publish_snapshot();
        Ok(view)
    }

    pub async fn approve_pair(&self, session_id: &str) -> Result<PendingPairView, String> {
        let cb: &dyn PeerCallbacks = self;
        let view = self
            .pairing
            .approve_local(session_id, Some(cb))
            .await
            .map_err(|e| e.to_string())?;
        if view.state == PairState::ApprovedLocal && view.is_initiator {
            let rt = self.clone();
            let sid = session_id.to_string();
            tokio::spawn(async move {
                for _ in 0..60 {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let cb_ref: &dyn PeerCallbacks = &rt;
                    match rt.pairing.poll_outgoing_pair(&sid, Some(cb_ref)).await {
                        Ok(v) if !matches!(v.state, PairState::Pending | PairState::ApprovedLocal) => {
                            rt.publish_snapshot();
                            break;
                        }
                        Ok(_) => {}
                        Err(err) => {
                            debug!("poll_outgoing_pair finished/errored: {err}");
                            break;
                        }
                    }
                }
            });
        }
        self.publish_snapshot();
        Ok(view)
    }

    pub async fn reject_pair(&self, session_id: &str) -> Result<(), String> {
        self.pairing
            .reject_local(session_id)
            .await
            .map_err(|e| e.to_string())?;
        self.publish_snapshot();
        Ok(())
    }

    pub fn unpair_peer(&self, device_id: &str) -> Result<(), String> {
        self.trust.remove(device_id).map_err(|e| e.to_string())?;
        self.peer_status
            .write()
            .expect("peer_status lock poisoned")
            .remove(device_id);
        self.publish_snapshot();
        Ok(())
    }

    pub fn cancel_transfer(&self, batch_id: &str) {
        if let Some(tx) = self
            .active_cancels
            .read()
            .expect("active_cancels lock poisoned")
            .get(batch_id)
        {
            let _ = tx.send(true);
        }
    }

    pub fn clear_transfers(&self) {
        self.transfers
            .write()
            .expect("transfers lock poisoned")
            .retain(|r| r.state == TransferState::Transferring);
        self.publish_snapshot();
    }

    fn resolve_peer_endpoint(&self, peer_id: &str) -> Result<(TrustedPeer, String, u16), String> {
        let trusted = self
            .trust
            .get_by_device_id(peer_id)
            .ok_or_else(|| "目标设备未配对".to_string())?;

        let discovered_ip = self
            .discovery
            .get_peer(peer_id)
            .map(|p| (p.ip, p.tls_port));
        let status_ip = self
            .peer_status
            .read()
            .expect("peer_status lock poisoned")
            .get(peer_id)
            .and_then(|s| s.ip.clone().map(|ip| (ip, s.tls_port)));

        let (ip, tls_port) = discovered_ip
            .or(status_ip)
            .or_else(|| trusted.last_known_ip.clone().map(|ip| (ip, trusted.tls_port)))
            .ok_or_else(|| "设备当前离线或未发现局域网 IP".to_string())?;

        Ok((trusted, ip, tls_port))
    }

    pub async fn exec_root_command(
        &self,
        peer_id: &str,
        command: &str,
        timeout_secs: u64,
    ) -> Result<RootExecResponse, String> {
        let trimmed = command.trim();
        if trimmed.is_empty() {
            return Err("执行指令不能为空".to_string());
        }
        let (trusted, ip, tls_port) = self.resolve_peer_endpoint(peer_id)?;
        let mut target = trusted;
        target.tls_port = tls_port;
        let client = MtlsClient::new(self.identity.clone());
        client
            .exec_root_command(
                &target,
                &ip,
                &RootExecRequest {
                    command: trimmed.to_string(),
                    timeout_secs: if timeout_secs == 0 { 15 } else { timeout_secs },
                },
            )
            .await
            .map_err(|e| e.to_string())
    }

    fn upsert_transfer(&self, rec: TransferRecord) {
        let mut guard = self.transfers.write().expect("transfers lock poisoned");
        if let Some(existing) = guard.iter_mut().find(|r| r.id == rec.id) {
            *existing = rec;
        } else {
            guard.push_front(rec);
            while guard.len() > MAX_TRANSFER_HISTORY {
                guard.pop_back();
            }
        }
    }

    /// Stream one or more local files cleanly to a connected paired peer.
    pub async fn send_files_to_peer(
        &self,
        peer_id: &str,
        paths: Vec<PathBuf>,
    ) -> Result<TransferRecord, String> {
        if paths.is_empty() {
            return Err("未选择要发送的文件".to_string());
        }
        let (trusted, ip, tls_port) = self.resolve_peer_endpoint(peer_id)?;

        let mut valid_files: Vec<(PathBuf, u64)> = Vec::new();
        let mut total_bytes = 0u64;
        for p in paths {
            let meta = tokio::fs::metadata(&p)
                .await
                .map_err(|e| format!("无法读取 {}: {e}", p.display()))?;
            if !meta.is_file() {
                return Err(format!("仅支持发送普通文件: {}", p.display()));
            }
            total_bytes = total_bytes.saturating_add(meta.len());
            valid_files.push((p, meta.len()));
        }

        let batch_id = Uuid::new_v4().to_string();
        let summary = if valid_files.len() == 1 {
            valid_files[0]
                .0
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .to_string()
        } else {
            let first = valid_files[0]
                .0
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            format!("{first} 等 {} 个文件", valid_files.len())
        };

        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.active_cancels
            .write()
            .expect("active_cancels lock poisoned")
            .insert(batch_id.clone(), cancel_tx);

        let mut target_peer = trusted.clone();
        target_peer.tls_port = tls_port;
        let file_total = valid_files.len();
        let mut completed_prefix_bytes = 0u64;

        let mut record = TransferRecord {
            id: batch_id.clone(),
            peer_id: trusted.device_id.clone(),
            peer_name: trusted.device_name.clone(),
            direction: TransferDirection::Send,
            summary: summary.clone(),
            file_count: file_total,
            bytes_transferred: 0,
            total_bytes,
            state: TransferState::Transferring,
            error_message: None,
            dest_path: None,
            updated_at_ms: now_timestamp_ms(),
        };
        self.upsert_transfer(record.clone());
        self.publish_snapshot();

        let client = MtlsClient::new(self.identity.clone());
        let mut transfer_err: Option<String> = None;

        for (idx, (path, file_size)) in valid_files.into_iter().enumerate() {
            let rt_clone = self.clone();
            let base_rec = record.clone();

            let cb: UploadProgressFn = Arc::new(move |sent_in_file, _| {
                let total_done = completed_prefix_bytes
                    .saturating_add(sent_in_file)
                    .min(total_bytes);
                let mut upd = base_rec.clone();
                upd.bytes_transferred = total_done;
                upd.updated_at_ms = now_timestamp_ms();
                rt_clone.upsert_transfer(upd);
                rt_clone.publish_snapshot();
            });

            match client
                .upload_file_path(
                    &target_peer,
                    &ip,
                    &path,
                    &batch_id,
                    idx + 1,
                    file_total,
                    Some(cb),
                    Some(cancel_rx.clone()),
                )
                .await
            {
                Ok(_) => {
                    completed_prefix_bytes = completed_prefix_bytes.saturating_add(file_size);
                    record.bytes_transferred = completed_prefix_bytes;
                    record.updated_at_ms = now_timestamp_ms();
                    self.upsert_transfer(record.clone());
                    self.publish_snapshot();
                }
                Err(err) => {
                    transfer_err = Some(err.to_string());
                    if matches!(err, nadi_link_core::mtls_http::NetError::Cancelled) {
                        record.state = TransferState::Cancelled;
                    } else {
                        record.state = TransferState::Failed;
                    }
                    record.error_message = transfer_err.clone();
                    record.updated_at_ms = now_timestamp_ms();
                    break;
                }
            }
        }

        self.active_cancels
            .write()
            .expect("active_cancels lock poisoned")
            .remove(&batch_id);

        if transfer_err.is_none() {
            record.bytes_transferred = total_bytes;
            record.state = TransferState::Completed;
            record.updated_at_ms = now_timestamp_ms();
            send_notification(
                format!("已发送到 {}", trusted.device_name),
                format!("{} ({})", summary, format_human_size(total_bytes)),
            );
        }

        self.upsert_transfer(record.clone());
        let _ = self
            .events_tx
            .send(DaemonEvent::TransferFinished(record.clone()));
        self.publish_snapshot();

        match transfer_err {
            None => Ok(record),
            Some(err) => Err(err),
        }
    }
}

impl PeerCallbacks for LinkDaemonRuntime {
    fn receive_dir(&self) -> PathBuf {
        self.config
            .read()
            .expect("config lock poisoned")
            .receive_dir
            .clone()
    }

    fn on_clipboard_push<'a>(
        &'a self,
        peer: &'a TrustedPeer,
        msg: ClipboardMessage,
        payload: ValidatedPayload,
    ) -> BoxFuture<'a, Result<ClipboardPushResponse, ApiErrorBody>> {
        Box::pin(async move {
            let cfg = self.config.read().expect("config lock poisoned").clone();
            if !cfg.enabled || cfg.sync_paused || !peer.clipboard_enabled {
                return Err(ApiErrorBody::new(
                    ErrorCode::SyncPaused,
                    "当前已暂停接收该设备的剪贴板",
                ));
            }
            let message_id = msg.message_id.clone();
            let checksum = msg.checksum.clone();
            let kind = msg.kind;
            let size = msg.size;
            let snapshot = SnapshotMetadata::from(&msg);

            match apply_remote_clipboard(msg, &payload, &self.dedup, &self.latest_snapshot).await {
                Ok((applied, deduplicated)) => {
                    if applied {
                        *self
                            .last_clipboard
                            .write()
                            .expect("last_clipboard lock poisoned") = Some(ClipboardSummary {
                            direction: TransferDirection::Receive,
                            peer_name: peer.device_name.clone(),
                            kind,
                            size,
                            timestamp_ms: now_timestamp_ms(),
                            snapshot: Some(snapshot),
                        });
                        send_notification(
                            format!("来自 {} 的剪贴板", peer.device_name),
                            format!(
                                "已写入桌面剪贴板 ({}, {})",
                                kind.as_str(),
                                format_human_size(size as u64)
                            ),
                        );
                        self.publish_snapshot();
                    }
                    Ok(ClipboardPushResponse {
                        ok: true,
                        applied,
                        deduplicated,
                        message_id,
                        checksum,
                    })
                }
                Err(err) => Err(ApiErrorBody::new(ErrorCode::ClipboardWriteFailed, err)),
            }
        })
    }

    fn on_clipboard_pull<'a>(
        &'a self,
        peer: &'a TrustedPeer,
    ) -> BoxFuture<'a, Result<ClipboardMessage, ApiErrorBody>> {
        Box::pin(async move {
            let cfg = self.config.read().expect("config lock poisoned").clone();
            if !cfg.enabled || cfg.sync_paused || !peer.clipboard_enabled {
                return Err(ApiErrorBody::new(
                    ErrorCode::SyncPaused,
                    "当前已暂停剪贴板同步",
                ));
            }
            let origin = self.identity.device_id.clone();
            let seq = now_timestamp_ms();
            let msg = match read_wayland_clipboard(&origin, seq).await {
                Ok(m) => {
                    *self.latest_snapshot.write().await = Some(m.clone());
                    m
                }
                Err(err) => {
                    if let Some(cached) = self.latest_snapshot.read().await.clone() {
                        cached
                    } else {
                        return Err(ApiErrorBody::new(err.code(), err.to_string()));
                    }
                }
            };

            *self
                .last_clipboard
                .write()
                .expect("last_clipboard lock poisoned") = Some(ClipboardSummary {
                direction: TransferDirection::Send,
                peer_name: peer.device_name.clone(),
                kind: msg.kind,
                size: msg.size,
                timestamp_ms: now_timestamp_ms(),
                snapshot: Some(SnapshotMetadata::from(&msg)),
            });
            self.publish_snapshot();
            Ok(msg)
        })
    }

    fn on_file_receiving<'a>(
        &'a self,
        peer: &'a TrustedPeer,
        batch_id: &'a str,
        file_name: &'a str,
        file_index: usize,
        file_total: usize,
        bytes_received: u64,
        total_bytes: u64,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let rec = TransferRecord {
                id: batch_id.to_string(),
                peer_id: peer.device_id.clone(),
                peer_name: peer.device_name.clone(),
                direction: TransferDirection::Receive,
                summary: if file_total > 1 {
                    format!("{file_name} ({file_index}/{file_total})")
                } else {
                    file_name.to_string()
                },
                file_count: file_total,
                bytes_transferred: bytes_received,
                total_bytes,
                state: TransferState::Transferring,
                error_message: None,
                dest_path: None,
                updated_at_ms: now_timestamp_ms(),
            };
            self.upsert_transfer(rec);
            self.publish_snapshot();
        })
    }

    fn on_file_received<'a>(
        &'a self,
        peer: &'a TrustedPeer,
        batch_id: &'a str,
        file_index: usize,
        file_total: usize,
        received: ReceivedFile,
    ) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let done = file_index >= file_total;
            let rec = TransferRecord {
                id: batch_id.to_string(),
                peer_id: peer.device_id.clone(),
                peer_name: peer.device_name.clone(),
                direction: TransferDirection::Receive,
                summary: if file_total > 1 {
                    format!("{} ({file_index}/{file_total})", received.file_name)
                } else {
                    received.file_name.clone()
                },
                file_count: file_total,
                bytes_transferred: received.size,
                total_bytes: received.size,
                state: if done {
                    TransferState::Completed
                } else {
                    TransferState::Transferring
                },
                error_message: None,
                dest_path: Some(received.path.display().to_string()),
                updated_at_ms: now_timestamp_ms(),
            };
            self.upsert_transfer(rec.clone());
            send_notification(
                format!("已接收来自 {} 的文件", peer.device_name),
                format!(
                    "{} ({})",
                    received.file_name,
                    format_human_size(received.size)
                ),
            );
            if done {
                let _ = self.events_tx.send(DaemonEvent::TransferFinished(rec));
            }
            self.publish_snapshot();
        })
    }

    fn on_pair_requested<'a>(&'a self, view: PendingPairView) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            send_notification(
                format!("{} 请求配对", view.peer_name),
                format!("6 位安全码：{} · 请在“设置 → 连接到 Nadi OS”核对信任", view.sas_code),
            );
            let _ = self.events_tx.send(DaemonEvent::PairingRequested(view));
            self.publish_snapshot();
        })
    }

    fn on_pair_completed<'a>(&'a self, peer: TrustedPeer) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            send_notification(
                "配对成功",
                format!("已与 {} 建立 mTLS 双向信任", peer.device_name),
            );
            self.publish_snapshot();
        })
    }
}

pub struct StartedDaemon {
    pub runtime: LinkDaemonRuntime,
    _server: MtlsServerHandle,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl StartedDaemon {
    pub async fn start(state_dir: PathBuf) -> anyhow::Result<Self> {
        nadi_link_core::store::ensure_private_dir(&state_dir)?;
        let cfg = load_or_create_config(&state_dir)?;
        let platform = detect_platform();
        let identity = Arc::new(load_or_create_identity(
            &state_dir,
            &cfg.device_name,
            platform,
        )?);
        if identity.device_name() != cfg.device_name {
            identity.set_device_name(cfg.device_name.clone());
            let _ = save_identity(&state_dir, &identity);
        }
        identity.set_tier(DeviceTier::Desktop);
        identity.set_capabilities(vec![
            CAP_CLIPBOARD.to_string(),
            CAP_FILES.to_string(),
            CAP_QR_PAIR.to_string(),
        ]);

        let trust = TrustRegistry::load_in_dir(&state_dir)?;
        let pairing = PairingManager::new(identity.clone(), trust.clone());
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let (discovery, disc_task) = DiscoveryHandle::start(
            identity.clone(),
            trust.clone(),
            DiscoveryConfig {
                discovery_port: cfg.discovery_port,
                tls_port: cfg.tls_port,
                ..Default::default()
            },
            shutdown_rx.clone(),
        )
        .await?;

        let (events_tx, _) = broadcast::channel(128);

        let runtime = LinkDaemonRuntime {
            state_dir: state_dir.clone(),
            identity: identity.clone(),
            trust: trust.clone(),
            pairing: pairing.clone(),
            discovery: discovery.clone(),
            config: Arc::new(RwLock::new(cfg.clone())),
            dedup: Arc::new(tokio::sync::Mutex::new(DedupTracker::new())),
            latest_snapshot: Arc::new(tokio::sync::RwLock::new(None)),
            peer_status: Arc::new(RwLock::new(HashMap::new())),
            last_clipboard: Arc::new(RwLock::new(None)),
            transfers: Arc::new(RwLock::new(VecDeque::new())),
            active_cancels: Arc::new(RwLock::new(HashMap::new())),
            events_tx,
            shutdown_tx: shutdown_tx.clone(),
        };

        let server = start_mtls_server(
            std::net::SocketAddr::from(([0, 0, 0, 0], cfg.tls_port)),
            identity.clone(),
            trust,
            pairing,
            Arc::new(runtime.clone()),
            TlsAuthPolicy::AllowPairingRequests,
            shutdown_rx.clone(),
        )
        .await?;
        info!(
            "nadi-link mTLS server listening on port {} (device_id={})",
            server.local_addr().port(),
            identity.device_id
        );

        let watch_task = spawn_clipboard_watcher(
            identity.device_id.clone(),
            runtime.dedup.clone(),
            runtime.latest_snapshot.clone(),
            shutdown_rx.clone(),
        );
        let monitor_task = spawn_lan_monitor(runtime.clone(), shutdown_rx.clone());
        let dbus_task = crate::dbus::spawn_dbus_service(runtime.clone(), shutdown_rx)?;

        runtime.publish_snapshot();

        Ok(Self {
            runtime,
            _server: server,
            tasks: vec![disc_task, watch_task, monitor_task, dbus_task],
        })
    }

    pub async fn wait_until_shutdown(self) {
        let mut rx = self.runtime.shutdown_tx.subscribe();
        while !*rx.borrow() {
            if rx.changed().await.is_err() {
                break;
            }
        }
        for t in self.tasks {
            let _ = t.await;
        }
    }
}

fn spawn_lan_monitor(
    rt: LinkDaemonRuntime,
    mut shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut disc_rx = rt.discovery.subscribe();
        let mut tick = tokio::time::interval(MONITOR_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            probe_trusted_peers(&rt).await;
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = tick.tick() => {}
                _ = disc_rx.changed() => {
                    rt.publish_snapshot();
                }
            }
        }
    })
}

async fn probe_trusted_peers(rt: &LinkDaemonRuntime) {
    let cfg = rt.config.read().expect("config lock poisoned").clone();
    if !cfg.enabled {
        let mut guard = rt.peer_status.write().expect("peer_status lock poisoned");
        if guard.values().any(|s| s.connected) {
            for s in guard.values_mut() {
                s.connected = false;
                s.rtt_ms = None;
            }
            drop(guard);
            rt.publish_snapshot();
        }
        return;
    }

    let peers = rt.trust.list();
    let client = MtlsClient::new(rt.identity.clone());
    let mut changed = false;

    for tp in peers {
        let disc = rt.discovery.get_peer(&tp.device_id);
        let candidate_ip = disc
            .as_ref()
            .map(|d| d.ip.clone())
            .or_else(|| tp.last_known_ip.clone());
        let target_port = disc.as_ref().map(|d| d.tls_port).unwrap_or(tp.tls_port);

        let mut target = tp.clone();
        target.tls_port = target_port;

        let (connected, rtt_ms, active_ip, live_name, live_tier, live_caps) =
            if let Some(ref ip) = candidate_ip {
                let t0 = Instant::now();
                match client.heartbeat(&target, ip, cfg.tls_port).await {
                    Ok(hb) => {
                        let rtt = t0.elapsed().as_millis() as u64;
                        let _ = rt.trust.update_seen_peer(
                            &tp.device_id,
                            Some(ip),
                            target_port,
                            Some(&hb.device_name),
                            Some(hb.tier),
                            Some(&hb.capabilities),
                        );
                        (
                            true,
                            Some(rtt),
                            Some(ip.clone()),
                            hb.device_name,
                            hb.tier,
                            hb.capabilities,
                        )
                    }
                    Err(_) => (
                        false,
                        None,
                        Some(ip.clone()),
                        tp.device_name.clone(),
                        tp.tier,
                        tp.capabilities.clone(),
                    ),
                }
            } else {
                (
                    false,
                    None,
                    tp.last_known_ip.clone(),
                    tp.device_name.clone(),
                    tp.tier,
                    tp.capabilities.clone(),
                )
            };

        let fingerprint = match nadi_link_core::crypto::decode_pubkey_b64(&tp.pubkey_b64) {
            Ok(pk) => nadi_link_core::crypto::format_pubkey_fingerprint(&pk),
            Err(_) => String::new(),
        };

        let next = PairedPeerStatus {
            device_id: tp.device_id.clone(),
            device_name: live_name,
            platform: tp.platform,
            tier: live_tier,
            capabilities: live_caps,
            fingerprint,
            connected,
            ip: active_ip,
            tls_port: target_port,
            rtt_ms,
            last_seen_ms: if connected {
                Some(now_timestamp_ms())
            } else {
                rt.peer_status
                    .read()
                    .expect("peer_status lock poisoned")
                    .get(&tp.device_id)
                    .and_then(|p| p.last_seen_ms)
            },
            clipboard_enabled: tp.clipboard_enabled,
            allow_root_shell: tp.allow_root_shell,
        };

        let mut guard = rt.peer_status.write().expect("peer_status lock poisoned");
        let prev = guard.get(&tp.device_id);
        if prev != Some(&next) {
            guard.insert(tp.device_id.clone(), next);
            changed = true;
        }
    }

    if changed {
        rt.publish_snapshot();
    }
}
