//! Pluggable consent, capture, screencast, and file-chooser backends with
//! fail-closed production defaults and proper URI/path encoding.

use std::{
    collections::HashMap,
    env, fs,
    future::Future,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    pin::Pin,
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
};

use crate::{request::CancelToken, session::ScreenCastSessionState};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Structured authorization prompt request presented via [`ConsentProvider`].
#[derive(Debug, Clone, Serialize)]
pub struct ConsentRequest {
    pub portal: String,
    pub app_id: String,
    pub parent_window: String,
    pub title: String,
    pub body: String,
    pub interactive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentDecision {
    Allowed,
    Denied,
    Cancelled,
}

pub trait ConsentProvider: Send + Sync {
    fn authorize<'a>(
        &'a self,
        req: ConsentRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, ConsentDecision>;
}

/// Fail-closed consent provider: denies unattended privileged requests unless an explicit
/// interactive helper approves or non-interactive screenshot opt-in is enabled.
#[derive(Debug, Clone)]
pub struct DefaultConsentProvider {
    pub helper: Option<PathBuf>,
    pub allow_non_interactive_screenshot: bool,
}

impl ConsentProvider for DefaultConsentProvider {
    fn authorize<'a>(
        &'a self,
        req: ConsentRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, ConsentDecision> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return ConsentDecision::Cancelled;
            }
            if let Some(helper_path) = &self.helper {
                return invoke_consent_helper(helper_path, &req, cancel).await;
            }
            if !req.interactive
                && self.allow_non_interactive_screenshot
                && req.portal == "screenshot"
            {
                return ConsentDecision::Allowed;
            }
            ConsentDecision::Denied
        })
    }
}

async fn invoke_consent_helper(
    helper: &Path,
    req: &ConsentRequest,
    cancel: &CancelToken,
) -> ConsentDecision {
    let mut cmd = Command::new(helper);
    cmd.arg(&req.portal)
        .arg(&req.app_id)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return ConsentDecision::Denied;
    };
    if let Some(mut stdin) = child.stdin.take()
        && let Ok(payload) = serde_json::to_vec(req)
    {
        let _ = stdin.write_all(&payload).await;
    }

    tokio::select! {
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            ConsentDecision::Cancelled
        }
        status = child.wait() => match status {
            Ok(s) if s.success() => ConsentDecision::Allowed,
            _ => ConsentDecision::Denied,
        }
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum BackendError {
    #[error("cancelled by caller")]
    Cancelled,
    #[error("compositor protocol unsupported: {0}")]
    UnsupportedCompositorProtocol(String),
    #[error("backend unavailable: {0}")]
    Unavailable(String),
    #[error("backend failed: {0}")]
    Failed(String),
}

pub trait CaptureBackend: Send + Sync {
    fn capture_screenshot<'a>(
        &'a self,
        app_id: &'a str,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<PathBuf, BackendError>>;

    fn pick_color<'a>(
        &'a self,
        app_id: &'a str,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<(f64, f64, f64), BackendError>>;
}

/// Production capture backend backed by `grim` (or an explicit `--capture-cmd` binary).
///
/// Honors compositor capabilities truthfully: when `veyra-compositor` does not advertise
/// `zwlr_screencopy_manager_v1`, `grim` exits non-zero and `GrimCaptureBackend` returns
/// [`BackendError::UnsupportedCompositorProtocol`] (`response = 2`) rather than faking output.
#[derive(Debug, Clone)]
pub struct GrimCaptureBackend {
    pub capture_cmd: PathBuf,
    pub output_dir: PathBuf,
}

impl Default for GrimCaptureBackend {
    fn default() -> Self {
        Self {
            capture_cmd: PathBuf::from("grim"),
            output_dir: default_screenshot_dir(),
        }
    }
}

impl CaptureBackend for GrimCaptureBackend {
    fn capture_screenshot<'a>(
        &'a self,
        app_id: &'a str,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<PathBuf, BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            fs::create_dir_all(&self.output_dir)
                .map_err(|e| BackendError::Failed(format!("create screenshot dir: {e}")))?;
            let _ = fs::set_permissions(&self.output_dir, fs::Permissions::from_mode(0o700));

            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let sanitized_app: String = app_id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let prefix = if sanitized_app.is_empty() {
                "veyra".to_string()
            } else {
                sanitized_app
            };
            let out_path = self.output_dir.join(format!("{prefix}-{stamp}.png"));

            let mut cmd = Command::new(&self.capture_cmd);
            cmd.arg(&out_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().map_err(|e| {
                BackendError::Unavailable(format!(
                    "failed spawning capture binary '{}': {e}",
                    self.capture_cmd.display()
                ))
            })?;

            let stderr_pipe = child.stderr.take();
            let status = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    let _ = fs::remove_file(&out_path);
                    return Err(BackendError::Cancelled);
                }
                res = child.wait() => res.map_err(|e| BackendError::Failed(e.to_string()))?,
            };

            if !status.success() {
                let _ = fs::remove_file(&out_path);
                let mut err_text = String::new();
                if let Some(mut pipe) = stderr_pipe {
                    use tokio::io::AsyncReadExt;
                    let _ = pipe.read_to_string(&mut err_text).await;
                }
                if err_text.contains("zwlr_screencopy_manager_v1") {
                    return Err(BackendError::UnsupportedCompositorProtocol(
                        "compositor lacks zwlr_screencopy_manager_v1".to_string(),
                    ));
                }
                return Err(BackendError::Failed(format!(
                    "capture exited {status:?}: {}",
                    err_text.trim()
                )));
            }

            let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(0o600));
            Ok(out_path)
        })
    }

    fn pick_color<'a>(
        &'a self,
        _app_id: &'a str,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<(f64, f64, f64), BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            let (cx, cy) = crate::compositor_lock::query_cursor_pos(None)
                .await
                .unwrap_or((0, 0));
            let geom = format!("{},{} 1x1", cx.max(0), cy.max(0));
            let mut cmd = Command::new(&self.capture_cmd);
            cmd.args(["-g", &geom, "-t", "ppm", "-"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().map_err(|e| {
                BackendError::Unavailable(format!(
                    "failed spawning capture binary '{}': {e}",
                    self.capture_cmd.display()
                ))
            })?;
            let stdout_pipe = child.stdout.take();
            let stderr_pipe = child.stderr.take();
            let status = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(BackendError::Cancelled);
                }
                res = child.wait() => res.map_err(|e| BackendError::Failed(e.to_string()))?,
            };
            if !status.success() {
                let mut err_text = String::new();
                if let Some(mut pipe) = stderr_pipe {
                    use tokio::io::AsyncReadExt;
                    let _ = pipe.read_to_string(&mut err_text).await;
                }
                if err_text.contains("zwlr_screencopy_manager_v1") {
                    return Err(BackendError::UnsupportedCompositorProtocol(
                        "compositor lacks zwlr_screencopy_manager_v1".to_string(),
                    ));
                }
                return Err(BackendError::Failed(format!(
                    "pick_color exited {status:?}: {}",
                    err_text.trim()
                )));
            }
            let mut ppm = Vec::new();
            if let Some(mut pipe) = stdout_pipe {
                use tokio::io::AsyncReadExt;
                let _ = pipe.read_to_end(&mut ppm).await;
            }
            parse_ppm_p6_rgb(&ppm).ok_or_else(|| {
                BackendError::Failed("unable to parse 1x1 PPM pixel output from grim".to_string())
            })
        })
    }
}

/// Parse a binary PPM (`P6`) 1x1 pixel stream into normalized `[0.0, 1.0]` `(r, g, b)`.
pub fn parse_ppm_p6_rgb(bytes: &[u8]) -> Option<(f64, f64, f64)> {
    let mut idx = 0usize;
    let mut tokens = Vec::with_capacity(4);
    while tokens.len() < 4 && idx < bytes.len() {
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx < bytes.len() && bytes[idx] == b'#' {
            while idx < bytes.len() && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }
        let start = idx;
        while idx < bytes.len() && !bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx > start {
            tokens.push(std::str::from_utf8(&bytes[start..idx]).ok()?);
        }
    }
    if tokens.len() < 4 || tokens[0] != "P6" {
        return None;
    }
    let max_val: f64 = tokens[3].parse::<u32>().ok()?.max(1) as f64;
    if idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    if idx + 3 > bytes.len() {
        return None;
    }
    let r = (f64::from(bytes[idx]) / max_val).clamp(0.0, 1.0);
    let g = (f64::from(bytes[idx + 1]) / max_val).clamp(0.0, 1.0);
    let b = (f64::from(bytes[idx + 2]) / max_val).clamp(0.0, 1.0);
    Some((r, g, b))
}

pub fn default_screenshot_dir() -> PathBuf {
    let base = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    base.join("veyra-portal/screenshots")
}

#[derive(Debug, Clone)]
pub struct ScreenCastStream {
    pub node_id: u32,
    pub source_type: u32,
    pub size: Option<(i32, i32)>,
}

pub trait ScreenCastProvider: Send + Sync {
    fn start_streams<'a>(
        &'a self,
        session_id: &'a str,
        state: &'a ScreenCastSessionState,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Vec<ScreenCastStream>, BackendError>>;

    fn revoke_session(&self, session_id: &str);
}

#[derive(Debug, Clone, Default)]
pub struct DefaultScreenCastProvider;

impl ScreenCastProvider for DefaultScreenCastProvider {
    fn start_streams<'a>(
        &'a self,
        _session_id: &'a str,
        _state: &'a ScreenCastSessionState,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Vec<ScreenCastStream>, BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            Err(BackendError::UnsupportedCompositorProtocol(
                "veyra-compositor PipeWire/screencopy frame export not yet enabled".to_string(),
            ))
        })
    }

    fn revoke_session(&self, _session_id: &str) {}
}

#[derive(Debug, Deserialize)]
struct HelperStreamMetadata {
    node_id: u32,
    width: i32,
    height: i32,
    #[serde(default = "default_source_type")]
    source_type: u32,
}

fn default_source_type() -> u32 {
    1
}

/// Process-backed `ScreenCastProvider` driving `veyra-screencast-helper`
/// (PipeWire + `zwlr_screencopy_manager_v1`), failing closed if no helper
/// binary is available or the compositor refuses frame capture.
#[derive(Debug, Clone)]
pub struct CommandScreenCastProvider {
    pub helper: Option<PathBuf>,
    pub startup_timeout: Duration,
    active: Arc<Mutex<HashMap<String, Child>>>,
}

impl CommandScreenCastProvider {
    pub fn new(helper: Option<PathBuf>) -> Self {
        Self {
            helper,
            startup_timeout: Duration::from_secs(5),
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn terminate_child(mut child: Child) {
        // Closing stdin notifies helpers polling STDIN for POLLHUP.
        drop(child.stdin.take());
        if let Some(pid) = child.id() {
            // SAFETY: `pid` belongs to the live `tokio::process::Child` owned here.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
        }
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                if tokio::time::timeout(Duration::from_millis(250), child.wait())
                    .await
                    .is_err()
                {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                }
            });
        } else {
            let _ = child.start_kill();
            let _ = child.try_wait();
        }
    }
}

impl Drop for CommandScreenCastProvider {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.active.lock() {
            for (_, mut child) in guard.drain() {
                drop(child.stdin.take());
                let _ = child.start_kill();
                let _ = child.try_wait();
            }
        }
    }
}

impl ScreenCastProvider for CommandScreenCastProvider {
    fn start_streams<'a>(
        &'a self,
        session_id: &'a str,
        state: &'a ScreenCastSessionState,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Vec<ScreenCastStream>, BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            let Some(helper_path) = &self.helper else {
                return Err(BackendError::UnsupportedCompositorProtocol(
                    "no veyra-screencast-helper binary configured".to_string(),
                ));
            };

            let mut cmd = Command::new(helper_path);
            cmd.arg("--cursor-mode")
                .arg(state.cursor_mode.to_string())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = cmd.spawn().map_err(|e| {
                BackendError::Unavailable(format!(
                    "failed spawning screencast helper '{}': {e}",
                    helper_path.display()
                ))
            })?;

            let stdout = child.stdout.take().ok_or_else(|| {
                BackendError::Failed("screencast helper missing stdout".to_string())
            })?;
            let mut stderr = child.stderr.take();
            let mut reader = BufReader::new(stdout);
            let mut first_line = String::new();

            let read_res = tokio::select! {
                _ = cancel.cancelled() => {
                    Self::terminate_child(child);
                    return Err(BackendError::Cancelled);
                }
                _ = tokio::time::sleep(self.startup_timeout) => {
                    Self::terminate_child(child);
                    return Err(BackendError::Failed("timed out waiting for screencast PipeWire node".to_string()));
                }
                res = reader.read_line(&mut first_line) => res,
            };

            let bytes_read = match read_res {
                Ok(n) => n,
                Err(e) => {
                    Self::terminate_child(child);
                    return Err(BackendError::Failed(format!(
                        "failed reading screencast helper output: {e}"
                    )));
                }
            };

            if bytes_read == 0 {
                let mut err_text = String::new();
                if let Some(ref mut err_pipe) = stderr {
                    use tokio::io::AsyncReadExt;
                    let _ = err_pipe.read_to_string(&mut err_text).await;
                }
                let _ = child.wait().await;
                return Err(BackendError::UnsupportedCompositorProtocol(format!(
                    "screencast helper exited without stream node: {}",
                    err_text.trim()
                )));
            }

            let meta: HelperStreamMetadata =
                match serde_json::from_str::<HelperStreamMetadata>(first_line.trim()) {
                    Ok(m) if m.node_id > 0 && m.width > 0 && m.height > 0 => m,
                    Ok(_) | Err(_) => {
                        Self::terminate_child(child);
                        return Err(BackendError::Failed(format!(
                            "invalid screencast helper metadata line: {}",
                            first_line.trim()
                        )));
                    }
                };

            if let Ok(mut guard) = self.active.lock()
                && let Some(prev) = guard.insert(session_id.to_string(), child)
            {
                Self::terminate_child(prev);
            }

            Ok(vec![ScreenCastStream {
                node_id: meta.node_id,
                source_type: meta.source_type,
                size: Some((meta.width, meta.height)),
            }])
        })
    }

    fn revoke_session(&self, session_id: &str) {
        if let Ok(mut guard) = self.active.lock()
            && let Some(child) = guard.remove(session_id)
        {
            Self::terminate_child(child);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FileChooserMode {
    OpenFile,
    SaveFile,
    SaveFiles,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileChooserRequest {
    pub mode: FileChooserMode,
    pub app_id: String,
    pub title: String,
    pub multiple: bool,
    pub directory: bool,
    pub current_name: Option<String>,
    pub current_folder: Option<PathBuf>,
}

pub trait FileChooserBackend: Send + Sync {
    fn choose<'a>(
        &'a self,
        req: FileChooserRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Vec<PathBuf>, BackendError>>;
}

#[derive(Debug, Clone, Default)]
pub struct CommandFileChooserBackend {
    pub helper: Option<PathBuf>,
}

impl FileChooserBackend for CommandFileChooserBackend {
    fn choose<'a>(
        &'a self,
        req: FileChooserRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Vec<PathBuf>, BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            let Some(helper_path) = &self.helper else {
                return Err(BackendError::Unavailable(
                    "no Veyra file-chooser UI helper configured".to_string(),
                ));
            };

            let mut cmd = Command::new(helper_path);
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = cmd
                .spawn()
                .map_err(|e| BackendError::Unavailable(format!("spawn chooser: {e}")))?;

            if let Some(mut stdin) = child.stdin.take()
                && let Ok(payload) = serde_json::to_vec(&req)
            {
                let _ = stdin.write_all(&payload).await;
            }
            let stdout_pipe = child.stdout.take();

            let status = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(BackendError::Cancelled);
                }
                res = child.wait() => res.map_err(|e| BackendError::Failed(e.to_string()))?,
            };

            if !status.success() {
                return Err(BackendError::Cancelled);
            }
            let mut out = String::new();
            if let Some(mut pipe) = stdout_pipe {
                use tokio::io::AsyncReadExt;
                let _ = pipe.read_to_string(&mut out).await;
            }
            let paths: Vec<PathBuf> = out
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect();
            if paths.is_empty() {
                return Err(BackendError::Cancelled);
            }
            Ok(paths)
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AppChooserRequest {
    pub app_id: String,
    pub parent_window: String,
    pub choices: Vec<String>,
    pub last_choice: Option<String>,
    pub content_type: Option<String>,
    pub filename: Option<String>,
}

pub trait AppChooserBackend: Send + Sync {
    fn choose_application<'a>(
        &'a self,
        req: AppChooserRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<String, BackendError>>;
}

#[derive(Debug, Clone, Default)]
pub struct CommandAppChooserBackend {
    pub helper: Option<PathBuf>,
}

impl AppChooserBackend for CommandAppChooserBackend {
    fn choose_application<'a>(
        &'a self,
        req: AppChooserRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<String, BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            let Some(helper_path) = &self.helper else {
                return Err(BackendError::Unavailable(
                    "no Veyra app-chooser UI helper configured".to_string(),
                ));
            };

            let mut cmd = Command::new(helper_path);
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let mut child = cmd
                .spawn()
                .map_err(|e| BackendError::Unavailable(format!("spawn app-chooser: {e}")))?;

            if let Some(mut stdin) = child.stdin.take()
                && let Ok(payload) = serde_json::to_vec(&req)
            {
                let _ = stdin.write_all(&payload).await;
            }
            let stdout_pipe = child.stdout.take();

            let status = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    return Err(BackendError::Cancelled);
                }
                res = child.wait() => res.map_err(|e| BackendError::Failed(e.to_string()))?,
            };

            if !status.success() {
                return Err(BackendError::Cancelled);
            }
            let mut out = String::new();
            if let Some(mut pipe) = stdout_pipe {
                use tokio::io::AsyncReadExt;
                let _ = pipe.read_to_string(&mut out).await;
            }
            let choice = out
                .lines()
                .map(str::trim)
                .find(|s| !s.is_empty())
                .map(str::to_string)
                .ok_or(BackendError::Cancelled)?;
            Ok(choice)
        })
    }
}

/// Convert an OS filesystem path into an RFC 3986 percent-encoded `file://` URI.
pub fn path_to_file_uri(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut uri = String::with_capacity(7 + bytes.len());
    uri.push_str("file://");
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(b as char);
        } else {
            uri.push('%');
            uri.push(hex_upper(b >> 4));
            uri.push(hex_upper(b & 0x0F));
        }
    }
    uri
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}

/// Parse an XDG FileChooser null-terminated byte array (`ay`) option into a `PathBuf`.
pub fn parse_xdg_cstr_bytes(bytes: &[u8]) -> Option<PathBuf> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    if end == 0 {
        return None;
    }
    let s = std::str::from_utf8(&bytes[..end]).ok()?;
    Some(PathBuf::from(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_utf8_and_spaces_in_file_uri_and_parses_cstr() {
        let p = Path::new("/tmp/测试 目录/file #1.txt");
        assert_eq!(
            path_to_file_uri(p),
            "file:///tmp/%E6%B5%8B%E8%AF%95%20%E7%9B%AE%E5%BD%95/file%20%231.txt"
        );
        assert_eq!(
            parse_xdg_cstr_bytes(b"/home/user/Docs\0"),
            Some(PathBuf::from("/home/user/Docs"))
        );
        assert_eq!(parse_xdg_cstr_bytes(b"\0"), None);
    }

    #[test]
    fn parse_ppm_p6_rgb_extracts_normalized_color() {
        let mut ppm = b"P6\n# grim\n1 1\n255\n".to_vec();
        ppm.extend_from_slice(&[255, 128, 0]);
        let (r, g, b) = parse_ppm_p6_rgb(&ppm).expect("valid P6 PPM");
        assert!((r - 1.0).abs() < 1e-6);
        assert!((g - (128.0 / 255.0)).abs() < 1e-6);
        assert!(b.abs() < 1e-6);
        assert!(parse_ppm_p6_rgb(b"P3\n1 1\n255\n1 2 3").is_none());
    }
}
