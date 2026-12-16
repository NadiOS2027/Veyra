//! Configuration and XDG path resolution for `nadi-link`.

use std::fs;
use std::path::{Path, PathBuf};

use nadi_link_core::limits::{DEFAULT_DISCOVERY_PORT, DEFAULT_TLS_PORT, RECEIVED_SUBDIR_NAME};
use nadi_link_core::protocol::Platform;
use nadi_link_core::store::{StoreError, write_atomic_secure};
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub device_name: String,
    #[serde(default)]
    pub device_name_customized: bool,
    pub tls_port: u16,
    pub discovery_port: u16,
    pub sync_paused: bool,
    pub receive_dir: PathBuf,
}

impl Default for LinkConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            device_name: detect_device_name(),
            device_name_customized: false,
            tls_port: DEFAULT_TLS_PORT,
            discovery_port: DEFAULT_DISCOVERY_PORT,
            sync_paused: false,
            receive_dir: default_receive_dir(),
        }
    }
}

/// Detect local platform (`nadi` on Nadi OS, `linux` elsewhere).
pub fn detect_platform() -> Platform {
    if let Ok(os_release) = fs::read_to_string("/etc/os-release") {
        for line in os_release.lines() {
            let trimmed = line.trim();
            if let Some(id) = trimmed.strip_prefix("ID=") {
                let clean = id.trim().trim_matches('"').trim_matches('\'');
                if clean.eq_ignore_ascii_case("nadios") {
                    return Platform::Nadi;
                }
            }
        }
    }
    Platform::Linux
}

/// Detect the local host display name (`PRETTY_HOSTNAME` in `/etc/machine-info` or system hostname).
pub fn detect_device_name() -> String {
    if let Ok(raw) = fs::read_to_string("/etc/machine-info") {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("PRETTY_HOSTNAME=") {
                let cleaned = rest.trim().trim_matches('"').trim_matches('\'').trim();
                if !cleaned.is_empty() {
                    return cleaned.to_string();
                }
            }
        }
    }
    hostname::get()
        .ok()
        .and_then(|s| s.into_string().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Nadi Workstation".to_string())
}

pub fn default_state_dir() -> PathBuf {
    dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join(".local/state")
        })
        .join("veyra")
        .join("link")
}

pub fn default_receive_dir() -> PathBuf {
    dirs::download_dir()
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("/tmp"))
                .join("Downloads")
        })
        .join(RECEIVED_SUBDIR_NAME)
}

pub fn load_or_create_config(state_dir: &Path) -> Result<LinkConfig, StoreError> {
    let path = state_dir.join("config.toml");
    if path.exists() {
        let raw = fs::read_to_string(&path).map_err(|e| StoreError::Io {
            path: path.display().to_string(),
            source: e,
        })?;
        let mut cfg: LinkConfig = toml::from_str(&raw).map_err(|e| StoreError::TomlDe {
            path: path.display().to_string(),
            source: e,
        })?;
        let mut dirty = false;
        if !cfg.device_name_customized || cfg.device_name.trim().is_empty() {
            let detected = detect_device_name();
            if cfg.device_name != detected {
                cfg.device_name = detected;
                dirty = true;
            }
        }
        if cfg.tls_port == 0 {
            cfg.tls_port = DEFAULT_TLS_PORT;
            dirty = true;
        }
        if cfg.discovery_port == 0 {
            cfg.discovery_port = DEFAULT_DISCOVERY_PORT;
            dirty = true;
        }
        if dirty {
            let _ = save_config(state_dir, &cfg);
        }
        let _ = fs::create_dir_all(&cfg.receive_dir);
        return Ok(cfg);
    }

    let cfg = LinkConfig::default();
    save_config(state_dir, &cfg)?;
    let _ = fs::create_dir_all(&cfg.receive_dir);
    Ok(cfg)
}

pub fn save_config(state_dir: &Path, cfg: &LinkConfig) -> Result<(), StoreError> {
    let serialized = toml::to_string_pretty(cfg)?;
    write_atomic_secure(&state_dir.join("config.toml"), serialized.as_bytes(), 0o600)
}
