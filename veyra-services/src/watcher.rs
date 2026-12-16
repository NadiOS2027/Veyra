//! Async file-watch hot reload for `~/.config/veyra/config.toml`.

use std::time::Duration;

use tokio::{fs, task::JoinHandle, time::interval};
use tracing::{debug, info, warn};

use crate::{config::content_hash, state::ServiceState};

const WATCH_POLL_INTERVAL: Duration = Duration::from_millis(200);

/// Perform one synchronous/async check against `config.toml` on disk and reload if
/// external edits changed the file hash.
pub async fn poll_once(state: &ServiceState) {
    let (path, known_hash) = {
        let guard = state.inner.read().await;
        (guard.config_path.clone(), guard.last_disk_hash)
    };

    let bytes = match fs::read(&path).await {
        Ok(b) => b,
        Err(err) => {
            debug!(path = %path.display(), ?err, "Config file unreadable during watcher poll");
            return;
        }
    };

    let hash = content_hash(&bytes);
    if hash == known_hash {
        return;
    }

    let raw = String::from_utf8_lossy(&bytes);
    match state.reload_from_disk_raw(&raw, hash).await {
        Ok(changed_keys) => {
            info!(
                path = %path.display(),
                ?changed_keys,
                "Hot-reloaded unified Veyra configuration from disk"
            );
        }
        Err(err) => {
            warn!(
                path = %path.display(),
                %err,
                "Rejected invalid external config edit; preserving last-known-good applied config"
            );
        }
    }
}

/// Spawn the background hot-reload task monitoring `config.toml` every 200 ms.
pub fn spawn_config_watcher(state: ServiceState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = interval(WATCH_POLL_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // First tick fires immediately; skip redundant initial read since load_or_create just ran.
        ticker.tick().await;
        loop {
            ticker.tick().await;
            poll_once(&state).await;
        }
    })
}
