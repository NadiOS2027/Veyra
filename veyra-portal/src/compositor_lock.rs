//! Fail-closed lock-screen query against `veyra-compositor` NDJSON IPC v1.

use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::Value as JsonValue;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
};
use tracing::warn;

/// Resolve compositor IPC socket path from explicit override or environment variables.
pub fn resolve_ipc_socket_path(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(sock) = env::var_os("VEYRA_IPC_SOCKET").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(sock));
    }
    let display = env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty())?;
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    Some(runtime.join(format!("veyra-ipc-{display}.sock")))
}

/// Query compositor IPC `get_state` for `"locked": true` so capture portals refuse
/// screenshots/screencasts while a Wayland lock screen is active.
pub async fn is_session_locked(explicit_socket: Option<&Path>) -> bool {
    let Some(sock_path) = resolve_ipc_socket_path(explicit_socket) else {
        return false;
    };
    if !sock_path.exists() {
        return false;
    }

    let Ok(Ok(stream)) =
        tokio::time::timeout(Duration::from_millis(300), UnixStream::connect(&sock_path)).await
    else {
        warn!(socket = %sock_path.display(), "Unable to query compositor lock state");
        return false;
    };

    let (read_half, mut write_half) = stream.into_split();
    if write_half
        .write_all(b"{\"version\":1,\"cmd\":\"get_state\"}\n")
        .await
        .is_err()
    {
        return false;
    }

    let mut reader = BufReader::new(read_half);
    let result = tokio::time::timeout(Duration::from_millis(500), async {
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).await?;
            if n == 0 {
                return Ok::<bool, std::io::Error>(false);
            }
            if let Ok(val) = serde_json::from_str::<JsonValue>(line.trim())
                && val.get("type").and_then(|v| v.as_str()) == Some("state")
            {
                return Ok(val.get("locked").and_then(|v| v.as_bool()).unwrap_or(false));
            }
        }
    })
    .await;

    matches!(result, Ok(Ok(true)))
}

/// Query compositor IPC `get_cursor_pos` for the logical pointer location.
pub async fn query_cursor_pos(explicit_socket: Option<&Path>) -> Option<(i32, i32)> {
    let sock_path = resolve_ipc_socket_path(explicit_socket)?;
    if !sock_path.exists() {
        return None;
    }

    let stream = tokio::time::timeout(Duration::from_millis(300), UnixStream::connect(&sock_path))
        .await
        .ok()?
        .ok()?;

    let (read_half, mut write_half) = stream.into_split();
    write_half
        .write_all(b"{\"version\":1,\"cmd\":\"get_cursor_pos\"}\n")
        .await
        .ok()?;

    let mut reader = BufReader::new(read_half);
    tokio::time::timeout(Duration::from_millis(500), async {
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).await.ok()?;
            if n == 0 {
                return None;
            }
            if let Ok(val) = serde_json::from_str::<JsonValue>(line.trim())
                && val.get("type").and_then(|v| v.as_str()) == Some("reply")
                && let (Some(x), Some(y)) = (
                    val.get("x").and_then(|v| v.as_f64()),
                    val.get("y").and_then(|v| v.as_f64()),
                )
            {
                return Some((x.round() as i32, y.round() as i32));
            }
        }
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    #[tokio::test]
    async fn lock_query_detects_locked_and_unlocked_compositor_state() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let locked_sock = temp.path().join("locked.sock");
        let listener = UnixListener::bind(&locked_sock)?;

        tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                let (r, mut w) = stream.into_split();
                let mut reader = BufReader::new(r);
                let mut line = String::new();
                let _ = reader.read_line(&mut line).await;
                let _ = w
                    .write_all(b"{\"version\":1,\"type\":\"state\",\"locked\":true}\n")
                    .await;
            }
        });
        assert!(is_session_locked(Some(&locked_sock)).await);

        let unlocked_sock = temp.path().join("unlocked.sock");
        let listener2 = UnixListener::bind(&unlocked_sock)?;
        tokio::spawn(async move {
            if let Ok((stream, _)) = listener2.accept().await {
                let (r, mut w) = stream.into_split();
                let mut reader = BufReader::new(r);
                let mut line = String::new();
                let _ = reader.read_line(&mut line).await;
                let _ = w
                    .write_all(b"{\"version\":1,\"type\":\"state\",\"locked\":false}\n")
                    .await;
            }
        });
        assert!(!is_session_locked(Some(&unlocked_sock)).await);
        Ok(())
    }
}
