//! Native Wayland text & image clipboard history store (`wl-paste` / `wl-copy`),
//! atomic JSON persistence, and file-backed image thumbnails under
//! `${XDG_DATA_HOME}/veyra/clipboard`.

use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::AsyncWriteExt,
    process::Command,
    sync::{RwLock, broadcast},
    time::timeout,
};
use tracing::{debug, warn};

pub const MAX_HISTORY_ENTRIES: usize = 100;
pub const MAX_TEXT_BYTES: usize = 512 * 1024;
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const ECHO_SUPPRESS_WINDOW: Duration = Duration::from_secs(2);
const WL_CMD_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: String,
    pub kind: String, // "text" | "image"
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub preview: String,
    pub mime_type: String,
    #[serde(default)]
    pub image_path: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    pub byte_size: usize,
    #[serde(default)]
    pub char_count: usize,
    #[serde(default)]
    pub line_count: usize,
    #[serde(default)]
    pub pinned: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    #[serde(default)]
    pub content_hash: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedHistory {
    version: u32,
    #[serde(default)]
    entries: Vec<ClipboardEntry>,
}

#[derive(Debug)]
struct InnerClipboard {
    images_dir: PathBuf,
    history_file: PathBuf,
    entries: Vec<ClipboardEntry>,
    wayland_display: Option<String>,
    suppress_echo: Option<(u64, Instant)>,
    next_seq: u64,
}

#[derive(Clone)]
pub struct ClipboardStore {
    inner: Arc<RwLock<InnerClipboard>>,
    changes_tx: broadcast::Sender<String>,
}

pub fn default_clipboard_dir() -> PathBuf {
    let base = env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".local/share"))
        })
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("veyra").join("clipboard")
}

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn make_text_preview(text: &str) -> String {
    let collapsed: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let source = if collapsed.is_empty() {
        text.trim()
    } else {
        collapsed.as_str()
    };
    let mut out: String = source.chars().take(240).collect();
    if source.chars().count() > 240 {
        out.push('…');
    }
    out
}

pub fn is_sensitive_mime_list(mimes: &[String]) -> bool {
    mimes.iter().any(|raw| {
        let lower = raw.trim().to_ascii_lowercase();
        lower == "x-kde-passwordmanagerhint"
            || lower == "application/x-password"
            || lower == "x-password"
            || lower.contains("passwordmanagerhint")
    })
}

pub fn select_preferred_mime(mimes: &[String]) -> Option<(&'static str, String)> {
    const IMAGE_PRIORITY: &[&str] = &["image/png", "image/webp", "image/jpeg", "image/bmp"];
    const TEXT_PRIORITY: &[&str] = &[
        "text/plain;charset=utf-8",
        "utf8_string",
        "text/plain",
        "string",
    ];

    for want in IMAGE_PRIORITY {
        if let Some(found) = mimes
            .iter()
            .find(|m| m.trim().eq_ignore_ascii_case(want))
        {
            return Some(("image", found.clone()));
        }
    }
    for want in TEXT_PRIORITY {
        if let Some(found) = mimes
            .iter()
            .find(|m| m.trim().eq_ignore_ascii_case(want))
        {
            return Some(("text", found.clone()));
        }
    }
    None
}

fn image_ext_for_mime(mime: &str) -> &'static str {
    let lower = mime.trim().to_ascii_lowercase();
    if lower.contains("png") {
        "png"
    } else if lower.contains("webp") {
        "webp"
    } else if lower.contains("jpeg") || lower.contains("jpg") {
        "jpg"
    } else if lower.contains("bmp") {
        "bmp"
    } else {
        "img"
    }
}

/// Safely decode pixel dimensions `(width, height)` for PNG, JPEG, WebP, or BMP.
pub fn parse_image_dimensions(bytes: &[u8]) -> (u32, u32) {
    // PNG IHDR
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return (w, h);
    }

    // BMP DIB header
    if bytes.len() >= 26 && &bytes[0..2] == b"BM" {
        let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]).unsigned_abs();
        let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).unsigned_abs();
        return (w, h);
    }

    // WebP (RIFF....WEBP)
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        if &bytes[12..16] == b"VP8X" && bytes.len() >= 30 {
            let w = 1 + (u32::from(bytes[24]) | (u32::from(bytes[25]) << 8) | (u32::from(bytes[26]) << 16));
            let h = 1 + (u32::from(bytes[27]) | (u32::from(bytes[28]) << 8) | (u32::from(bytes[29]) << 16));
            return (w, h);
        }
        if &bytes[12..16] == b"VP8L" && bytes.len() >= 25 && bytes[20] == 0x2f {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3fff) + 1;
            let h = ((bits >> 14) & 0x3fff) + 1;
            return (w, h);
        }
        if &bytes[12..16] == b"VP8 " && bytes.len() >= 30 && &bytes[23..26] == b"\x9d\x01\x2a" {
            let w = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3fff);
            let h = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3fff);
            return (w, h);
        }
    }

    // JPEG SOF markers
    if bytes.len() >= 4 && bytes[0] == 0xff && bytes[1] == 0xd8 {
        let mut i = 2usize;
        while i + 3 < bytes.len() {
            if bytes[i] != 0xff {
                i += 1;
                continue;
            }
            while i < bytes.len() && bytes[i] == 0xff {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xd9 || marker == 0xda {
                break;
            }
            if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            let is_sof = matches!(
                marker,
                0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf
            );
            if is_sof && seg_len >= 7 && i + 7 <= bytes.len() {
                let h = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                let w = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                return (w, h);
            }
            i += seg_len;
        }
    }

    (0, 0)
}

fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    fs::create_dir_all(path)?;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    Ok(())
}

fn write_atomic_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&tmp, bytes)?;
    let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    fs::rename(&tmp, path)?;
    Ok(())
}

fn sort_entries(entries: &mut [ClipboardEntry]) {
    entries.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
            .then_with(|| b.created_at_ms.cmp(&a.created_at_ms))
            .then_with(|| b.id.cmp(&a.id))
    });
}

fn evict_excess_unpinned(entries: &mut Vec<ClipboardEntry>) {
    sort_entries(entries);
    while entries.len() > MAX_HISTORY_ENTRIES {
        if let Some(pos) = entries.iter().rposition(|e| !e.pinned) {
            let removed = entries.remove(pos);
            if removed.kind == "image" && !removed.image_path.is_empty() {
                let _ = fs::remove_file(&removed.image_path);
            }
        } else {
            break;
        }
    }
}

fn persist_history(inner: &InnerClipboard) {
    let payload = PersistedHistory {
        version: 1,
        entries: inner.entries.clone(),
    };
    if let Ok(bytes) = serde_json::to_vec(&payload)
        && let Err(err) = write_atomic_private(&inner.history_file, &bytes)
    {
        warn!(?err, path = %inner.history_file.display(), "Failed persisting clipboard history");
    }
}

impl ClipboardStore {
    pub fn load_or_create(base_dir: PathBuf) -> Self {
        let images_dir = base_dir.join("images");
        let history_file = base_dir.join("history.json");
        let _ = ensure_private_dir(&base_dir);
        let _ = ensure_private_dir(&images_dir);

        let mut entries = fs::read(&history_file)
            .ok()
            .and_then(|raw| serde_json::from_slice::<PersistedHistory>(&raw).ok())
            .map(|h| h.entries)
            .unwrap_or_default();
        entries.retain(|e| {
            e.kind != "image" || (!e.image_path.is_empty() && Path::new(&e.image_path).exists())
        });
        sort_entries(&mut entries);

        let wayland_display = env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty());
        let (changes_tx, _) = broadcast::channel(32);

        Self {
            inner: Arc::new(RwLock::new(InnerClipboard {
                images_dir,
                history_file,
                entries,
                wayland_display,
                suppress_echo: None,
                next_seq: 1,
            })),
            changes_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.changes_tx.subscribe()
    }

    pub async fn set_wayland_display(&self, display: Option<String>) {
        if let Some(d) = display.filter(|s| !s.trim().is_empty()) {
            let mut guard = self.inner.write().await;
            guard.wayland_display = Some(d);
        }
    }

    pub async fn wayland_display(&self) -> Option<String> {
        let guard = self.inner.read().await;
        guard
            .wayland_display
            .clone()
            .or_else(|| env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty()))
    }

    pub async fn history_json(&self) -> String {
        let guard = self.inner.read().await;
        serde_json::to_string(&guard.entries).unwrap_or_else(|_| "[]".to_string())
    }

    fn emit_change(&self, entries: &[ClipboardEntry]) {
        if let Ok(json_str) = serde_json::to_string(entries) {
            let _ = self.changes_tx.send(json_str);
        }
    }

    pub async fn record_text(&self, text: String) -> Option<ClipboardEntry> {
        if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return None;
        }
        let hash = fnv1a_64(text.as_bytes());
        let now = now_epoch_ms();

        let mut guard = self.inner.write().await;
        if let Some(existing) = guard
            .entries
            .iter_mut()
            .find(|e| e.kind == "text" && e.content_hash == hash)
        {
            existing.updated_at_ms = now;
            let cloned = existing.clone();
            sort_entries(&mut guard.entries);
            persist_history(&guard);
            self.emit_change(&guard.entries);
            return Some(cloned);
        }

        let seq = guard.next_seq;
        guard.next_seq += 1;
        let id = format!("txt-{now}-{seq}");
        let char_count = text.chars().count();
        let line_count = text.lines().count().max(1);
        let entry = ClipboardEntry {
            id,
            kind: "text".to_string(),
            preview: make_text_preview(&text),
            byte_size: text.len(),
            char_count,
            line_count,
            text,
            mime_type: "text/plain;charset=utf-8".to_string(),
            image_path: String::new(),
            width: 0,
            height: 0,
            pinned: false,
            created_at_ms: now,
            updated_at_ms: now,
            content_hash: hash,
        };
        guard.entries.insert(0, entry.clone());
        evict_excess_unpinned(&mut guard.entries);
        persist_history(&guard);
        self.emit_change(&guard.entries);
        Some(entry)
    }

    pub async fn record_image_bytes(
        &self,
        mime_type: &str,
        bytes: &[u8],
    ) -> anyhow::Result<Option<ClipboardEntry>> {
        if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
            return Ok(None);
        }
        let hash = fnv1a_64(bytes);
        let now = now_epoch_ms();

        let mut guard = self.inner.write().await;
        if let Some(existing) = guard
            .entries
            .iter_mut()
            .find(|e| e.kind == "image" && e.content_hash == hash && Path::new(&e.image_path).exists())
        {
            existing.updated_at_ms = now;
            let cloned = existing.clone();
            sort_entries(&mut guard.entries);
            persist_history(&guard);
            self.emit_change(&guard.entries);
            return Ok(Some(cloned));
        }

        let seq = guard.next_seq;
        guard.next_seq += 1;
        let id = format!("img-{now}-{seq}");
        let ext = image_ext_for_mime(mime_type);
        let img_path = guard.images_dir.join(format!("{id}.{ext}"));
        write_atomic_private(&img_path, bytes)?;

        let (width, height) = parse_image_dimensions(bytes);
        let entry = ClipboardEntry {
            id,
            kind: "image".to_string(),
            text: String::new(),
            preview: if width > 0 && height > 0 {
                format!("{width} × {height} {}", ext.to_ascii_uppercase())
            } else {
                ext.to_ascii_uppercase()
            },
            mime_type: mime_type.trim().to_string(),
            image_path: img_path.display().to_string(),
            width,
            height,
            byte_size: bytes.len(),
            char_count: 0,
            line_count: 0,
            pinned: false,
            created_at_ms: now,
            updated_at_ms: now,
            content_hash: hash,
        };
        guard.entries.insert(0, entry.clone());
        evict_excess_unpinned(&mut guard.entries);
        persist_history(&guard);
        self.emit_change(&guard.entries);
        Ok(Some(entry))
    }

    pub async fn set_pinned(&self, id: &str, pinned: bool) -> Result<ClipboardEntry, String> {
        let mut guard = self.inner.write().await;
        let Some(entry) = guard.entries.iter_mut().find(|e| e.id == id) else {
            return Err("entry_not_found".to_string());
        };
        entry.pinned = pinned;
        let cloned = entry.clone();
        sort_entries(&mut guard.entries);
        persist_history(&guard);
        self.emit_change(&guard.entries);
        Ok(cloned)
    }

    pub async fn delete_entry(&self, id: &str) -> Result<(), String> {
        let mut guard = self.inner.write().await;
        let Some(pos) = guard.entries.iter().position(|e| e.id == id) else {
            return Err("entry_not_found".to_string());
        };
        let removed = guard.entries.remove(pos);
        if removed.kind == "image" && !removed.image_path.is_empty() {
            let _ = fs::remove_file(&removed.image_path);
        }
        persist_history(&guard);
        self.emit_change(&guard.entries);
        Ok(())
    }

    pub async fn clear_history(&self, keep_pinned: bool) -> usize {
        let mut guard = self.inner.write().await;
        let before = guard.entries.len();
        let mut retained = Vec::with_capacity(guard.entries.len());
        for entry in guard.entries.drain(..) {
            if keep_pinned && entry.pinned {
                retained.push(entry);
            } else if entry.kind == "image" && !entry.image_path.is_empty() {
                let _ = fs::remove_file(&entry.image_path);
            }
        }
        guard.entries = retained;
        let removed_count = before.saturating_sub(guard.entries.len());
        persist_history(&guard);
        self.emit_change(&guard.entries);
        removed_count
    }

    async fn is_suppressed_echo(&self, hash: u64) -> bool {
        let mut guard = self.inner.write().await;
        if let Some((sup_hash, at)) = guard.suppress_echo {
            if at.elapsed() <= ECHO_SUPPRESS_WINDOW && sup_hash == hash {
                guard.suppress_echo = None;
                return true;
            }
            if at.elapsed() > ECHO_SUPPRESS_WINDOW {
                guard.suppress_echo = None;
            }
        }
        false
    }

    pub async fn capture_from_wayland(&self, mime_types: &[String], display_hint: Option<&str>) {
        if is_sensitive_mime_list(mime_types) {
            debug!("Skipping clipboard capture due to sensitive MIME hint");
            return;
        }
        let Some((kind, mime)) = select_preferred_mime(mime_types) else {
            return;
        };

        let display = display_hint
            .map(ToString::to_string)
            .or(self.wayland_display().await);

        let mut cmd = Command::new("wl-paste");
        cmd.arg("--no-newline")
            .arg("--type")
            .arg(&mime)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(ref d) = display {
            cmd.env("WAYLAND_DISPLAY", d);
        }

        let output = match timeout(WL_CMD_TIMEOUT, cmd.output()).await {
            Ok(Ok(out)) if out.status.success() => out,
            Ok(Ok(out)) => {
                debug!(status = ?out.status.code(), %mime, "wl-paste exited non-zero");
                return;
            }
            Ok(Err(err)) => {
                debug!(?err, "wl-paste execution unavailable");
                return;
            }
            Err(_) => {
                debug!(%mime, "wl-paste timed out");
                return;
            }
        };

        let bytes = output.stdout;
        if bytes.is_empty() {
            return;
        }
        let hash = fnv1a_64(&bytes);
        if self.is_suppressed_echo(hash).await {
            return;
        }

        if kind == "image" {
            if let Err(err) = self.record_image_bytes(&mime, &bytes).await {
                warn!(?err, "Failed recording image clipboard entry");
            }
        } else {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            self.record_text(text).await;
        }
    }

    pub async fn copy_entry(
        &self,
        id: &str,
        display_hint: Option<&str>,
    ) -> Result<ClipboardEntry, String> {
        let (entry, payload, mime, display) = {
            let guard = self.inner.read().await;
            let Some(found) = guard.entries.iter().find(|e| e.id == id).cloned() else {
                return Err("entry_not_found".to_string());
            };
            let bytes = if found.kind == "image" {
                fs::read(&found.image_path)
                    .map_err(|err| format!("failed reading clipboard image: {err}"))?
            } else {
                found.text.as_bytes().to_vec()
            };
            let mime = if found.kind == "image" && !found.mime_type.is_empty() {
                found.mime_type.clone()
            } else {
                "text/plain;charset=utf-8".to_string()
            };
            let display = display_hint
                .map(ToString::to_string)
                .or_else(|| guard.wayland_display.clone())
                .or_else(|| env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty()));
            (found, bytes, mime, display)
        };

        let hash = fnv1a_64(&payload);
        {
            let mut guard = self.inner.write().await;
            guard.suppress_echo = Some((hash, Instant::now()));
        }

        let mut cmd = Command::new("wl-copy");
        cmd.arg("--type")
            .arg(&mime)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(ref d) = display {
            cmd.env("WAYLAND_DISPLAY", d);
        }

        let mut child = cmd
            .spawn()
            .map_err(|err| format!("failed spawning wl-copy: {err}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&payload)
                .await
                .map_err(|err| format!("failed writing to wl-copy: {err}"))?;
            stdin
                .shutdown()
                .await
                .map_err(|err| format!("failed closing wl-copy stdin: {err}"))?;
        }
        let status = timeout(WL_CMD_TIMEOUT, child.wait())
            .await
            .map_err(|_| "wl-copy timed out".to_string())?
            .map_err(|err| format!("wl-copy wait failed: {err}"))?;
        if !status.success() {
            return Err(format!("wl-copy exited with status {status}"));
        }

        let now = now_epoch_ms();
        let mut guard = self.inner.write().await;
        if let Some(e) = guard.entries.iter_mut().find(|x| x.id == entry.id) {
            e.updated_at_ms = now;
            let updated = e.clone();
            sort_entries(&mut guard.entries);
            persist_history(&guard);
            self.emit_change(&guard.entries);
            return Ok(updated);
        }

        Ok(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn text_record_dedup_pin_delete_clear_and_reload() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = ClipboardStore::load_or_create(dir.path().to_path_buf());

        assert!(store.record_text("   \n\t ".to_string()).await.is_none());
        let first = store
            .record_text("hello\nworld".to_string())
            .await
            .expect("first entry");
        assert_eq!(first.kind, "text");
        assert_eq!(first.line_count, 2);
        assert_eq!(first.char_count, 11);

        let second = store
            .record_text("second entry".to_string())
            .await
            .expect("second entry");

        // Re-recording first text deduplicates rather than creating a third item.
        let bumped = store
            .record_text("hello\nworld".to_string())
            .await
            .expect("dedup entry");
        assert_eq!(bumped.id, first.id);

        let loaded: Vec<ClipboardEntry> =
            serde_json::from_str(&store.history_json().await).expect("json");
        assert_eq!(loaded.len(), 2);

        store.set_pinned(&second.id, true).await.expect("pin");
        let pinned_first: Vec<ClipboardEntry> =
            serde_json::from_str(&store.history_json().await).expect("json");
        assert_eq!(pinned_first[0].id, second.id);
        assert!(pinned_first[0].pinned);

        // Clearing unpinned keeps pinned entry intact across reloads.
        assert_eq!(store.clear_history(true).await, 1);
        let reloaded = ClipboardStore::load_or_create(dir.path().to_path_buf());
        let after_reload: Vec<ClipboardEntry> =
            serde_json::from_str(&reloaded.history_json().await).expect("json");
        assert_eq!(after_reload.len(), 1);
        assert_eq!(after_reload[0].id, second.id);

        reloaded.delete_entry(&second.id).await.expect("delete");
        assert_eq!(reloaded.history_json().await, "[]");
    }

    #[tokio::test]
    async fn image_dimension_parsing_and_file_lifecycle() {
        // Minimal valid PNG header with 320x240 IHDR
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&320u32.to_be_bytes());
        png.extend_from_slice(&240u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        assert_eq!(parse_image_dimensions(&png), (320, 240));

        // Minimal SOF0 JPEG
        let jpeg = [0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x01, 0xe0, 0x02, 0x80, 0x03, 0x01, 0x22, 0x00, 0xff, 0xd9];
        assert_eq!(parse_image_dimensions(&jpeg), (640, 480));

        // Sensitive MIME hint is rejected, image beats text in selection
        assert!(is_sensitive_mime_list(&[
            "text/plain".to_string(),
            "x-kde-passwordManagerHint".to_string()
        ]));
        assert_eq!(
            select_preferred_mime(&["text/plain".to_string(), "image/png".to_string()]),
            Some(("image", "image/png".to_string()))
        );

        let dir = tempfile::tempdir().expect("tempdir");
        let store = ClipboardStore::load_or_create(dir.path().to_path_buf());
        let img_entry = store
            .record_image_bytes("image/png", &png)
            .await
            .expect("ok")
            .expect("image saved");
        assert_eq!(img_entry.width, 320);
        assert_eq!(img_entry.height, 240);
        assert!(Path::new(&img_entry.image_path).exists());

        // Deduplicates identical image bytes
        let dup = store
            .record_image_bytes("image/png", &png)
            .await
            .expect("ok")
            .expect("dup");
        assert_eq!(dup.id, img_entry.id);

        // Deleting removes backed file
        store.delete_entry(&img_entry.id).await.expect("delete");
        assert!(!Path::new(&img_entry.image_path).exists());
    }
}
