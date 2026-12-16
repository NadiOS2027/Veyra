//! Startup readiness notification (`--ready-fd` pipe handoff and `$NOTIFY_SOCKET`).

use std::{
    env,
    fs::File,
    io::Write,
    os::{
        fd::FromRawFd,
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixDatagram},
    },
    path::Path,
};

use tracing::{debug, warn};

/// Emit readiness signals once Wayland and control IPC listeners are bound.
///
/// Supports:
/// - `--ready-fd <fd>`: writes `WAYLAND_DISPLAY` and `VEYRA_IPC_SOCKET` lines and closes `<fd>`.
/// - `$NOTIFY_SOCKET`: sends `READY=1` to a systemd/supervisor notification datagram socket.
pub fn notify_ready(wayland_display: &str, ipc_socket: &Path, ready_fd: Option<i32>) {
    if let Some(fd) = ready_fd {
        if fd < 0 {
            warn!(fd, "Ignoring negative --ready-fd value");
        } else {
            // SAFETY: `--ready-fd` explicitly transfers ownership of an inherited writable
            // pipe/file descriptor from the launching session supervisor to `veyra-compositor`
            // for one-shot readiness notification and immediate close.
            let mut file = unsafe { File::from_raw_fd(fd) };
            let payload = format!(
                "WAYLAND_DISPLAY={wayland_display}\nVEYRA_IPC_SOCKET={}\n",
                ipc_socket.display()
            );
            if let Err(err) = file
                .write_all(payload.as_bytes())
                .and_then(|()| file.flush())
            {
                warn!(fd, ?err, "Failed writing readiness payload to --ready-fd");
            } else {
                debug!(fd, wayland_display, "Wrote readiness payload to --ready-fd");
            }
        }
    }

    if let Some(notify_socket) = env::var_os("NOTIFY_SOCKET")
        && !notify_socket.is_empty()
    {
        let status_msg = format!(
            "READY=1\nSTATUS=Veyra compositor ready ({wayland_display})\nMAINPID={}\n",
            std::process::id()
        );
        if let Err(err) = send_notify_datagram(&notify_socket, status_msg.as_bytes()) {
            warn!(?err, socket = ?notify_socket, "Failed sending NOTIFY_SOCKET READY=1");
        } else {
            debug!(socket = ?notify_socket, "Sent NOTIFY_SOCKET READY=1");
        }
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
    use std::{
        io::{PipeReader, Read, pipe},
        os::fd::IntoRawFd,
    };

    #[test]
    fn notify_ready_writes_display_and_ipc_to_ready_fd() {
        let (mut reader, writer): (PipeReader, _) = pipe().expect("create readiness pipe");
        let raw_fd = writer.into_raw_fd();
        notify_ready(
            "wayland-test-9",
            Path::new("/tmp/veyra-ipc-test.sock"),
            Some(raw_fd),
        );

        let mut buf = String::new();
        reader
            .read_to_string(&mut buf)
            .expect("read readiness pipe");
        assert!(buf.contains("WAYLAND_DISPLAY=wayland-test-9\n"));
        assert!(buf.contains("VEYRA_IPC_SOCKET=/tmp/veyra-ipc-test.sock\n"));
    }

    #[test]
    fn send_notify_datagram_delivers_systemd_ready_payload() {
        let temp = tempfile::tempdir().expect("tempdir");
        let sock_path = temp.path().join("notify.sock");
        let listener = UnixDatagram::bind(&sock_path).expect("bind mock notify socket");

        send_notify_datagram(sock_path.as_os_str(), b"READY=1\nSTATUS=Veyra test ready\n")
            .expect("send datagram");

        let mut buf = [0_u8; 256];
        let n = listener.recv(&mut buf).expect("recv notify datagram");
        let received = std::str::from_utf8(&buf[..n]).expect("utf8");
        assert!(received.starts_with("READY=1\n"));
    }
}
