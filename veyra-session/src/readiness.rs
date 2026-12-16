//! Pipe-based (`--ready-fd 3`) startup synchronization and `$NOTIFY_SOCKET` reporting.

use std::{
    collections::BTreeMap,
    env,
    io::{PipeReader, PipeWriter, Read, pipe},
    os::{
        fd::AsRawFd,
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixDatagram},
    },
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::Context;
use tokio::process::Command;
use tracing::{debug, warn};

/// Standard inherited readiness file descriptor passed via `--ready-fd 3`.
pub const CHILD_READY_FD: i32 = 3;

/// One-shot pipe used to receive `KEY=VALUE` readiness lines from a child process.
pub struct ReadyPipe {
    reader: PipeReader,
    writer: Option<PipeWriter>,
}

impl ReadyPipe {
    /// Allocate a new anonymous OS pipe.
    pub fn new() -> std::io::Result<Self> {
        let (reader, writer) = pipe()?;
        Ok(Self {
            reader,
            writer: Some(writer),
        })
    }

    /// Duplicate the write end onto `target_fd` (typically FD 3) without `FD_CLOEXEC`
    /// in the spawned child process.
    pub fn configure_child(&self, cmd: &mut Command, target_fd: i32) -> anyhow::Result<()> {
        let writer = self
            .writer
            .as_ref()
            .context("ready pipe write end already closed")?;
        let raw_fd = writer.as_raw_fd();

        // SAFETY: `pre_exec` executes only async-signal-safe `fcntl`/`dup2` syscalls
        // between `fork` and `exec` to expose the inherited readiness pipe on `target_fd`.
        unsafe {
            cmd.pre_exec(move || {
                if raw_fd == target_fd {
                    if libc::fcntl(target_fd, libc::F_SETFD, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                } else if libc::dup2(raw_fd, target_fd) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(())
    }

    /// Drop the parent copy of the write end right after `spawn()` so a crashed or
    /// misbehaving child closes the pipe immediately with EOF.
    pub fn close_write_end(&mut self) {
        let _ = self.writer.take();
    }

    /// Read `KEY=VALUE` lines until the child closes its readiness FD or `timeout` elapses.
    pub async fn read_kv_until_eof(
        mut self,
        timeout: Duration,
    ) -> anyhow::Result<BTreeMap<String, String>> {
        self.close_write_end();
        let mut reader = self.reader;

        let raw = tokio::time::timeout(
            timeout,
            tokio::task::spawn_blocking(move || -> std::io::Result<String> {
                let mut out = String::new();
                reader.read_to_string(&mut out)?;
                Ok(out)
            }),
        )
        .await
        .with_context(|| format!("timed out after {timeout:?} waiting for child readiness"))?
        .context("readiness reader task panicked")?
        .context("failed reading readiness pipe")?;

        let mut map = BTreeMap::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((key, val)) = trimmed.split_once('=') {
                map.insert(key.trim().to_string(), val.trim().to_string());
            }
        }
        Ok(map)
    }
}

/// Parsed readiness payload from `veyra-compositor --ready-fd 3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositorReadiness {
    pub wayland_display: String,
    pub ipc_socket: PathBuf,
}

impl CompositorReadiness {
    /// Validate `WAYLAND_DISPLAY` and `VEYRA_IPC_SOCKET` from a parsed readiness map.
    pub fn parse(kv: &BTreeMap<String, String>) -> anyhow::Result<Self> {
        let wayland_display = kv
            .get("WAYLAND_DISPLAY")
            .filter(|v| !v.is_empty())
            .cloned()
            .context("compositor readiness payload missing WAYLAND_DISPLAY")?;
        let ipc_socket = kv
            .get("VEYRA_IPC_SOCKET")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .context("compositor readiness payload missing VEYRA_IPC_SOCKET")?;
        Ok(Self {
            wayland_display,
            ipc_socket,
        })
    }
}

/// Parsed readiness payload from `veyra-services --ready-fd 3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServicesReadiness {
    pub config_path: PathBuf,
}

impl ServicesReadiness {
    /// Validate `VEYRA_CONFIG_PATH` from a parsed readiness map.
    pub fn parse(kv: &BTreeMap<String, String>) -> anyhow::Result<Self> {
        let config_path = kv
            .get("VEYRA_CONFIG_PATH")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .context("veyra-services readiness payload missing VEYRA_CONFIG_PATH")?;
        Ok(Self { config_path })
    }
}

/// Send an `sd_notify` datagram to `$NOTIFY_SOCKET` when set.
pub fn notify_systemd(payload: &str) {
    let Some(notify_socket) = env::var_os("NOTIFY_SOCKET") else {
        return;
    };
    if notify_socket.is_empty() {
        return;
    }

    if let Err(err) = send_notify_datagram(&notify_socket, payload.as_bytes()) {
        warn!(?err, socket = ?notify_socket, "Failed sending NOTIFY_SOCKET notification");
    } else {
        debug!(socket = ?notify_socket, "Sent NOTIFY_SOCKET notification");
    }
}

/// Send raw bytes to a `NOTIFY_SOCKET` path or `@abstract` Unix datagram address.
pub fn send_notify_datagram(socket: &std::ffi::OsStr, payload: &[u8]) -> std::io::Result<()> {
    let sock = UnixDatagram::unbound()?;
    let bytes = socket.as_encoded_bytes();
    let addr = if let Some(abstract_name) = bytes.strip_prefix(b"@") {
        SocketAddr::from_abstract_name(abstract_name)?
    } else {
        SocketAddr::from_pathname(Path::new(socket))?
    };
    sock.send_to_addr(payload, &addr)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[tokio::test]
    async fn ready_pipe_roundtrip_parses_compositor_and_services_kv() -> anyhow::Result<()> {
        let mut pipe = ReadyPipe::new()?;
        let mut writer = pipe.writer.take().expect("writer");
        let handle = std::thread::spawn(move || {
            writer
                .write_all(
                    b"WAYLAND_DISPLAY=wayland-veyra-1\nVEYRA_IPC_SOCKET=/tmp/veyra-ipc.sock\n",
                )
                .unwrap();
        });

        let kv = pipe.read_kv_until_eof(Duration::from_secs(2)).await?;
        handle.join().unwrap();

        let comp = CompositorReadiness::parse(&kv)?;
        assert_eq!(comp.wayland_display, "wayland-veyra-1");
        assert_eq!(comp.ipc_socket, PathBuf::from("/tmp/veyra-ipc.sock"));

        let mut srv_kv = BTreeMap::new();
        srv_kv.insert(
            "VEYRA_CONFIG_PATH".to_string(),
            "/tmp/veyra/config.toml".to_string(),
        );
        let srv = ServicesReadiness::parse(&srv_kv)?;
        assert_eq!(srv.config_path, PathBuf::from("/tmp/veyra/config.toml"));
        Ok(())
    }

    #[tokio::test]
    async fn ready_pipe_rejects_missing_keys_and_early_eof() -> anyhow::Result<()> {
        let pipe = ReadyPipe::new()?;
        // read_kv_until_eof drops writer immediately, simulating child exit before reporting.
        let kv = pipe.read_kv_until_eof(Duration::from_secs(1)).await?;
        assert!(kv.is_empty());
        assert!(CompositorReadiness::parse(&kv).is_err());

        let mut partial = BTreeMap::new();
        partial.insert("WAYLAND_DISPLAY".to_string(), "wayland-1".to_string());
        assert!(CompositorReadiness::parse(&partial).is_err());
        Ok(())
    }

    #[test]
    fn send_notify_datagram_delivers_payload() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let sock_path = temp.path().join("notify.sock");
        let listener = UnixDatagram::bind(&sock_path)?;

        send_notify_datagram(
            sock_path.as_os_str(),
            b"READY=1\nSTATUS=Veyra session ready\n",
        )?;
        let mut buf = [0_u8; 256];
        let n = listener.recv(&mut buf)?;
        assert!(std::str::from_utf8(&buf[..n])?.starts_with("READY=1\n"));
        Ok(())
    }
}
