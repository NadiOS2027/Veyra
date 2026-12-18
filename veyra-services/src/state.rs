//! Shared authoritative configuration state distinguishing requested, applied,
//! and compositor-effective states.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tokio::sync::{RwLock, broadcast, oneshot};

use crate::{
    clipboard::{ClipboardStore, default_clipboard_dir},
    config::{ConfigError, VeyraConfig},
};

fn default_true_state() -> bool {
    true
}

fn default_transform_state() -> String {
    "normal".to_string()
}

static NEXT_DISPLAY_TX_ID: AtomicU64 = AtomicU64::new(1);

/// Display mode capability reported by `veyra-compositor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveOutputMode {
    #[serde(alias = "width")]
    pub w: i32,
    #[serde(alias = "height")]
    pub h: i32,
    pub refresh_mhz: i32,
    #[serde(default)]
    pub preferred: bool,
    #[serde(default)]
    pub current: bool,
}

/// Live per-output effective Prism/geometry status reported by `veyra-compositor`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveOutputState {
    pub name: String,
    #[serde(default = "default_true_state")]
    pub enabled: bool,
    #[serde(rename = "virtual", default)]
    pub is_virtual: bool,
    pub active: bool,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    pub physical_w: i32,
    pub physical_h: i32,
    #[serde(default)]
    pub refresh_mhz: i32,
    #[serde(default = "default_transform_state")]
    pub transform: String,
    #[serde(default)]
    pub make: String,
    #[serde(default)]
    pub model: String,
    pub logical_w: i32,
    pub logical_h: i32,
    pub requested_scale: f64,
    pub requested_mode: String,
    pub effective_strategy: String,
    pub preferred_client_scale: f64,
    pub preferred_buffer_scale: i32,
    pub estimated_target_bytes: u64,
    pub fallback_reason: Option<String>,
    #[serde(default)]
    pub modes: Vec<EffectiveOutputMode>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectiveFlowState {
    pub outer_gap: i32,
    pub column_gap: i32,
    pub row_gap: i32,
    #[serde(default)]
    pub default_column_width: Option<String>,
    #[serde(default)]
    pub default_column_width_percent: Option<u8>,
    #[serde(default)]
    pub center_on_focus: Option<bool>,
    pub corner_radius: f32,
    pub blur_enabled: bool,
    pub blur_ignore_alpha: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectiveKeyboardState {
    pub layouts: Vec<String>,
    pub active_layout: usize,
    pub caps_lock: bool,
    pub num_lock: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EffectiveInputState {
    pub natural_scroll: bool,
    pub pointer_accel: f64,
    pub ime_popup_count: usize,
    #[serde(default)]
    pub num_lock_default: bool,
}

const GREETER_NUM_LOCK_HINT_PATH: &str = "/var/lib/nadi/greeter-state/num_lock";

fn sync_greeter_num_lock_hint(enabled: bool) {
    let hint_path = std::path::Path::new(GREETER_NUM_LOCK_HINT_PATH);
    let Some(parent) = hint_path.parent() else {
        return;
    };
    if !parent.is_dir() {
        return;
    }
    let payload = if enabled { "1\n" } else { "0\n" };
    let tmp_path = parent.join(format!(".num_lock.tmp.{}", std::process::id()));
    if std::fs::write(&tmp_path, payload).is_ok() {
        if std::fs::rename(&tmp_path, hint_path).is_err() {
            let _ = std::fs::remove_file(&tmp_path);
            let _ = std::fs::write(hint_path, payload);
        }
    } else {
        let _ = std::fs::write(hint_path, payload);
    }
}

/// Countdown confirmation status for an unconfirmed display configuration preview.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayConfirmationState {
    pub pending: bool,
    pub token: String,
    pub seconds_remaining: u32,
}

/// Complete requested / applied / effective status exposed to D-Bus and GUI clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveStateSnapshot {
    pub compositor_connected: bool,
    pub apply_status: String,
    pub outputs: Vec<EffectiveOutputState>,
    pub flow: Option<EffectiveFlowState>,
    pub keyboard: Option<EffectiveKeyboardState>,
    pub input: Option<EffectiveInputState>,
    #[serde(default)]
    pub remote_physical_dpms_off: bool,
    #[serde(default = "default_true_state")]
    pub allow_remote_lock_screen: bool,
    #[serde(default)]
    pub display_confirmation: DisplayConfirmationState,
    pub rejected_changes: Vec<String>,
    pub last_error: Option<String>,
}

impl Default for EffectiveStateSnapshot {
    fn default() -> Self {
        Self {
            compositor_connected: false,
            apply_status: "deferred_no_compositor".to_string(),
            outputs: Vec::new(),
            flow: None,
            keyboard: None,
            input: None,
            remote_physical_dpms_off: false,
            allow_remote_lock_screen: true,
            display_confirmation: DisplayConfirmationState::default(),
            rejected_changes: Vec::new(),
            last_error: None,
        }
    }
}

#[derive(Debug)]
pub struct PendingDisplayTransaction {
    pub token: String,
    pub rollback_config: VeyraConfig,
    pub rollback_outputs_snapshot: Vec<EffectiveOutputState>,
    pub cancel_tx: Option<oneshot::Sender<()>>,
}

#[derive(Debug, Clone)]
pub enum ServiceEvent {
    ConfigChanged {
        changed_keys: Vec<String>,
        config: Box<VeyraConfig>,
    },
    EffectiveStateChanged(EffectiveStateSnapshot),
}

#[derive(Debug)]
pub struct InnerServiceState {
    pub config_path: PathBuf,
    pub baseline_path: Option<PathBuf>,
    pub requested_config: VeyraConfig,
    pub applied_config: VeyraConfig,
    pub last_disk_hash: u64,
    pub last_error: Option<String>,
    pub effective: EffectiveStateSnapshot,
    pub pending_display: Option<PendingDisplayTransaction>,
    pub one_shot_output_restore: Option<Vec<EffectiveOutputState>>,
}

/// Thread-safe handle to the authoritative configuration store and change bus.
#[derive(Clone)]
pub struct ServiceState {
    pub inner: Arc<RwLock<InnerServiceState>>,
    pub events_tx: broadcast::Sender<ServiceEvent>,
    pub clipboard: ClipboardStore,
}

impl ServiceState {
    /// Load or create the authoritative TOML file at `config_path` and construct shared state.
    pub fn load_or_create(config_path: PathBuf) -> Result<Self, ConfigError> {
        Self::load_or_create_with_baseline(config_path, Some(crate::config::default_baseline_path()))
    }

    /// Load or create `config_path` overlaid atop an optional read-only `baseline_path`.
    pub fn load_or_create_with_baseline(
        config_path: PathBuf,
        baseline_path: Option<PathBuf>,
    ) -> Result<Self, ConfigError> {
        let (cfg, hash) =
            VeyraConfig::load_with_baseline(&config_path, baseline_path.as_deref())?;
        sync_greeter_num_lock_hint(cfg.input.num_lock);
        let (events_tx, _) = broadcast::channel(64);
        let clipboard = ClipboardStore::load_or_create(default_clipboard_dir());
        Ok(Self {
            inner: Arc::new(RwLock::new(InnerServiceState {
                config_path,
                baseline_path,
                requested_config: cfg.clone(),
                applied_config: cfg,
                last_disk_hash: hash,
                last_error: None,
                effective: EffectiveStateSnapshot::default(),
                pending_display: None,
                one_shot_output_restore: None,
            })),
            events_tx,
            clipboard,
        })
    }

    pub async fn apply_and_persist_config(
        &self,
        next: VeyraConfig,
    ) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        next.validate()?;
        let mut guard = self.inner.write().await;
        guard.requested_config = next.clone();
        let path = guard.config_path.clone();
        // Safeguard: while an unconfirmed display preview is pending, persist only non-display edits
        // and keep the pre-preview display section on disk until explicit confirmation.
        let disk_cfg = if let Some(ref mut tx) = guard.pending_display {
            let mut safe = next.clone();
            let prev_display = tx.rollback_config.display.clone();
            tx.rollback_config = next.clone();
            tx.rollback_config.display = prev_display.clone();
            safe.display = prev_display;
            safe
        } else {
            next.clone()
        };
        let hash = match disk_cfg.save_atomic(&path) {
            Ok(h) => h,
            Err(err) => {
                let msg = err.to_string();
                guard.last_error = Some(msg.clone());
                guard.effective.last_error = Some(msg);
                let _ = self
                    .events_tx
                    .send(ServiceEvent::EffectiveStateChanged(guard.effective.clone()));
                return Err(err);
            }
        };

        let changed_keys = VeyraConfig::diff_keys(&guard.applied_config, &next);
        guard.applied_config = next.clone();
        guard.last_disk_hash = hash;
        guard.last_error = None;
        guard.effective.last_error = None;
        let effective_copy = guard.effective.clone();
        drop(guard);

        sync_greeter_num_lock_hint(next.input.num_lock);

        let _ = self.events_tx.send(ServiceEvent::ConfigChanged {
            changed_keys: changed_keys.clone(),
            config: Box::new(next.clone()),
        });
        let _ = self
            .events_tx
            .send(ServiceEvent::EffectiveStateChanged(effective_copy));
        Ok((changed_keys, next))
    }

    pub async fn set_value_and_persist(
        &self,
        key: &str,
        value_json: &str,
    ) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        let parsed: JsonValue = serde_json::from_str(value_json)?;
        let base = {
            let guard = self.inner.read().await;
            guard.applied_config.clone()
        };
        let next = match base.set_value_json(key, parsed) {
            Ok(cfg) => cfg,
            Err(err) => {
                self.record_validation_error(err.to_string()).await;
                return Err(err);
            }
        };
        self.apply_and_persist_config(next).await
    }

    pub async fn patch_and_persist(
        &self,
        patch_json: &str,
    ) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        let patch: JsonValue = serde_json::from_str(patch_json)?;
        let base = {
            let guard = self.inner.read().await;
            guard.applied_config.clone()
        };
        let next = match base.patch_from_json(&patch) {
            Ok(cfg) => cfg,
            Err(err) => {
                self.record_validation_error(err.to_string()).await;
                return Err(err);
            }
        };
        self.apply_and_persist_config(next).await
    }

    /// Reset configuration to the factory baseline (or compiled defaults if unset) and persist.
    pub async fn reset_to_baseline(&self) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        let baseline_path = { self.inner.read().await.baseline_path.clone() };
        let next = VeyraConfig::baseline_or_default(baseline_path.as_deref())?;
        self.apply_and_persist_config(next).await
    }

    pub async fn reload_from_disk_raw(
        &self,
        raw_toml: &str,
        disk_hash: u64,
    ) -> Result<Vec<String>, ConfigError> {
        let baseline_path = { self.inner.read().await.baseline_path.clone() };
        match VeyraConfig::parse_and_validate_with_baseline(raw_toml, baseline_path.as_deref()) {
            Ok(next) => {
                let mut guard = self.inner.write().await;
                guard.requested_config = next.clone();
                let changed_keys = VeyraConfig::diff_keys(&guard.applied_config, &next);
                guard.applied_config = next.clone();
                guard.last_disk_hash = disk_hash;
                guard.last_error = None;
                guard.effective.last_error = None;
                let effective_copy = guard.effective.clone();
                drop(guard);

                sync_greeter_num_lock_hint(next.input.num_lock);

                let _ = self.events_tx.send(ServiceEvent::ConfigChanged {
                    changed_keys: changed_keys.clone(),
                    config: Box::new(next),
                });
                let _ = self
                    .events_tx
                    .send(ServiceEvent::EffectiveStateChanged(effective_copy));
                Ok(changed_keys)
            }
            Err(err) => {
                let mut guard = self.inner.write().await;
                guard.last_disk_hash = disk_hash;
                let msg = err.to_string();
                guard.last_error = Some(msg.clone());
                guard.effective.last_error = Some(msg);
                let effective_copy = guard.effective.clone();
                drop(guard);

                let _ = self
                    .events_tx
                    .send(ServiceEvent::EffectiveStateChanged(effective_copy));
                Err(err)
            }
        }
    }

    async fn record_validation_error(&self, msg: String) {
        let mut guard = self.inner.write().await;
        guard.last_error = Some(msg.clone());
        guard.effective.last_error = Some(msg);
        let eff = guard.effective.clone();
        drop(guard);
        let _ = self
            .events_tx
            .send(ServiceEvent::EffectiveStateChanged(eff));
    }

    pub async fn effective_snapshot(&self) -> EffectiveStateSnapshot {
        self.inner.read().await.effective.clone()
    }

    /// Preview a partial config patch (typically `display.*`) live in memory without persisting
    /// to disk, starting an authoritative `timeout_secs` rollback countdown (unless confirmed).
    pub async fn preview_display_config(
        &self,
        patch_json: &str,
        timeout_secs: u32,
    ) -> Result<(Vec<String>, VeyraConfig, String), ConfigError> {
        let patch: JsonValue = serde_json::from_str(patch_json)?;
        let timeout_secs = timeout_secs.max(1);

        let (base, connected_outputs, rollback_config, rollback_outputs_snapshot, mut prev_cancel) = {
            let mut guard = self.inner.write().await;
            let (rollback_cfg, rollback_snaps) = match guard.pending_display.as_ref() {
                Some(existing) => (
                    existing.rollback_config.clone(),
                    existing.rollback_outputs_snapshot.clone(),
                ),
                None => (
                    guard.applied_config.clone(),
                    guard.effective.outputs.clone(),
                ),
            };
            let prev_cancel = guard
                .pending_display
                .as_mut()
                .and_then(|tx| tx.cancel_tx.take());
            (
                guard.applied_config.clone(),
                guard.effective.outputs.clone(),
                rollback_cfg,
                rollback_snaps,
                prev_cancel,
            )
        };

        let next = match base.patch_from_json(&patch) {
            Ok(cfg) => cfg,
            Err(err) => {
                if let Some(cancel) = prev_cancel.take() {
                    // Preserve active countdown if the new candidate patch was invalid.
                    let mut guard = self.inner.write().await;
                    if let Some(tx) = guard.pending_display.as_mut() {
                        tx.cancel_tx = Some(cancel);
                    }
                }
                self.record_validation_error(err.to_string()).await;
                return Err(err);
            }
        };

        // Ensure at least one connected output remains enabled under the candidate config.
        if !connected_outputs.is_empty() {
            let any_enabled = connected_outputs.iter().any(|out| {
                next.display
                    .outputs
                    .get(&out.name)
                    .map(|cfg_out| cfg_out.enabled)
                    .unwrap_or(true)
            });
            if !any_enabled {
                if let Some(cancel) = prev_cancel.take() {
                    let mut guard = self.inner.write().await;
                    if let Some(tx) = guard.pending_display.as_mut() {
                        tx.cancel_tx = Some(cancel);
                    }
                }
                let err = ConfigError::Validation("cannot_disable_last_output".to_string());
                self.record_validation_error(err.to_string()).await;
                return Err(err);
            }
        }

        if let Some(cancel) = prev_cancel.take() {
            let _ = cancel.send(());
        }

        let seq = NEXT_DISPLAY_TX_ID.fetch_add(1, Ordering::Relaxed);
        let token = format!("disp-{seq}");
        let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

        let (changed_keys, effective_copy) = {
            let mut guard = self.inner.write().await;
            let changed_keys = VeyraConfig::diff_keys(&guard.applied_config, &next);
            guard.requested_config = next.clone();
            guard.applied_config = next.clone();
            guard.last_error = None;
            guard.effective.last_error = None;
            guard.effective.display_confirmation = DisplayConfirmationState {
                pending: true,
                token: token.clone(),
                seconds_remaining: timeout_secs,
            };
            guard.pending_display = Some(PendingDisplayTransaction {
                token: token.clone(),
                rollback_config,
                rollback_outputs_snapshot,
                cancel_tx: Some(cancel_tx),
            });
            (changed_keys, guard.effective.clone())
        };

        let _ = self.events_tx.send(ServiceEvent::ConfigChanged {
            changed_keys: changed_keys.clone(),
            config: Box::new(next.clone()),
        });
        let _ = self
            .events_tx
            .send(ServiceEvent::EffectiveStateChanged(effective_copy));

        let state_bg = self.clone();
        let token_bg = token.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // Consume immediate initial tick so the first waited tick happens after 1s.
            interval.tick().await;
            let mut remaining = timeout_secs;
            loop {
                tokio::select! {
                    _ = &mut cancel_rx => break,
                    _ = interval.tick() => {
                        if remaining > 1 {
                            remaining -= 1;
                            let eff_update = {
                                let mut guard = state_bg.inner.write().await;
                                if guard.pending_display.as_ref().is_some_and(|tx| tx.token == token_bg) {
                                    guard.effective.display_confirmation.seconds_remaining = remaining;
                                    Some(guard.effective.clone())
                                } else {
                                    None
                                }
                            };
                            if let Some(eff) = eff_update {
                                let _ = state_bg
                                    .events_tx
                                    .send(ServiceEvent::EffectiveStateChanged(eff));
                            } else {
                                break;
                            }
                        } else {
                            let _ = state_bg.revert_display_config_if_token(Some(&token_bg)).await;
                            break;
                        }
                    }
                }
            }
        });

        Ok((changed_keys, next, token))
    }

    /// Confirm an active display preview transaction and atomically persist it to `config.toml`.
    pub async fn confirm_display_config(
        &self,
        token: &str,
    ) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        let mut guard = self.inner.write().await;
        let Some(ref tx) = guard.pending_display else {
            return Err(ConfigError::Validation(
                "no pending display configuration to confirm".to_string(),
            ));
        };
        if !token.trim().is_empty() && tx.token != token.trim() {
            return Err(ConfigError::Validation(
                "display confirmation token mismatch".to_string(),
            ));
        }

        let current = guard.applied_config.clone();
        current.validate()?;
        let path = guard.config_path.clone();
        let hash = current.save_atomic(&path)?;

        if let Some(mut old_tx) = guard.pending_display.take()
            && let Some(cancel) = old_tx.cancel_tx.take()
        {
            let _ = cancel.send(());
        }
        guard.last_disk_hash = hash;
        guard.last_error = None;
        guard.effective.last_error = None;
        guard.effective.display_confirmation = DisplayConfirmationState::default();
        let effective_copy = guard.effective.clone();
        drop(guard);

        let _ = self
            .events_tx
            .send(ServiceEvent::EffectiveStateChanged(effective_copy));
        Ok((Vec::new(), current))
    }

    /// Explicitly revert any pending display preview back to the last confirmed state.
    pub async fn revert_display_config(&self) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        self.revert_display_config_if_token(None).await
    }

    async fn revert_display_config_if_token(
        &self,
        expected_token: Option<&str>,
    ) -> Result<(Vec<String>, VeyraConfig), ConfigError> {
        let mut guard = self.inner.write().await;
        let Some(ref active) = guard.pending_display else {
            return Ok((Vec::new(), guard.applied_config.clone()));
        };
        if let Some(tok) = expected_token
            && active.token != tok
        {
            return Ok((Vec::new(), guard.applied_config.clone()));
        }

        let mut tx = guard
            .pending_display
            .take()
            .expect("pending_display checked above");
        if let Some(cancel) = tx.cancel_tx.take() {
            let _ = cancel.send(());
        }

        let restored = tx.rollback_config;
        let changed_keys = VeyraConfig::diff_keys(&guard.applied_config, &restored);
        guard.requested_config = restored.clone();
        guard.applied_config = restored.clone();
        guard.last_error = None;
        guard.effective.last_error = None;
        guard.effective.display_confirmation = DisplayConfirmationState::default();
        if !tx.rollback_outputs_snapshot.is_empty() {
            guard.one_shot_output_restore = Some(tx.rollback_outputs_snapshot);
        }
        let effective_copy = guard.effective.clone();
        drop(guard);

        let _ = self.events_tx.send(ServiceEvent::ConfigChanged {
            changed_keys: changed_keys.clone(),
            config: Box::new(restored.clone()),
        });
        let _ = self
            .events_tx
            .send(ServiceEvent::EffectiveStateChanged(effective_copy));
        Ok((changed_keys, restored))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn preview_display_config_auto_reverts_and_confirm_persists_without_leaking() {
        let temp = tempfile::tempdir().expect("tempdir");
        let cfg_path = temp.path().join("config.toml");
        let state = ServiceState::load_or_create_with_baseline(cfg_path.clone(), None)
            .expect("load_or_create");
        let initial_disk = fs::read_to_string(&cfg_path).expect("read initial config");

        // Preview a display change with 1s timeout -> must NOT touch disk, must rollback cleanly.
        let (_keys, previewed, token) = state
            .preview_display_config(
                r#"{"display":{"outputs":{"DP-2":{"enabled":true,"x":1920,"y":120,"transform":"90","scale":1.5,"prism_mode":"supersample"}}}}"#,
                1,
            )
            .await
            .expect("preview should succeed");
        assert!(!token.is_empty());
        assert_eq!(
            previewed
                .display
                .outputs
                .get("DP-2")
                .map(|o| o.transform.as_str()),
            Some("90")
        );
        assert!(state.effective_snapshot().await.display_confirmation.pending);
        assert_eq!(
            fs::read_to_string(&cfg_path).expect("read during preview"),
            initial_disk,
            "preview must never write unconfirmed display settings to disk"
        );

        tokio::time::sleep(Duration::from_millis(1250)).await;
        let snap_after_timeout = state.effective_snapshot().await;
        assert!(
            !snap_after_timeout.display_confirmation.pending,
            "auto-revert must clear pending confirmation"
        );
        {
            let guard = state.inner.read().await;
            assert!(
                guard.applied_config.display.outputs.is_empty(),
                "auto-revert must restore original in-memory display config"
            );
        }

        // Second preview -> explicit confirm must persist cleanly to disk.
        let (_, _, token2) = state
            .preview_display_config(
                r#"{"display":{"outputs":{"DP-2":{"enabled":true,"x":0,"y":0,"transform":"180","scale":2.0,"prism_mode":"native-integer"}}}}"#,
                10,
            )
            .await
            .expect("second preview should succeed");
        let (_k, confirmed) = state
            .confirm_display_config(&token2)
            .await
            .expect("confirm should succeed");
        assert_eq!(
            confirmed
                .display
                .outputs
                .get("DP-2")
                .map(|o| o.transform.as_str()),
            Some("180")
        );
        assert!(!state.effective_snapshot().await.display_confirmation.pending);
        let disk_after_confirm = fs::read_to_string(&cfg_path).expect("read after confirm");
        assert!(
            disk_after_confirm.contains("transform = \"180\""),
            "confirmed display config must persist atomically to disk"
        );
    }
}
