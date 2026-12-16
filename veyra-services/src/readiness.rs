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

/// Signal session readiness once configuration and D-Bus endpoints are initialized.
pub fn notify_ready(config_path: &Path, ready_fd: Option<i32>) {
    if let Some(fd) = ready_fd {
        if fd < 0 {
            warn!(fd, "Ignoring negative --ready-fd value");
        } else {
            // SAFETY: `--ready-fd` passes exclusive ownership of an inherited writable pipe fd.
            let mut file = unsafe { File::from_raw_fd(fd) };
            let payload = format!("VEYRA_CONFIG_PATH={}\n", config_path.display());
            if let Err(err) = file
                .write_all(payload.as_bytes())
                .and_then(|()| file.flush())
            {
                warn!(fd, ?err, "Failed writing readiness payload to --ready-fd");
            } else {
                debug!(fd, "Wrote veyra-services readiness payload to --ready-fd");
            }
        }
    }

    if let Some(notify_socket) = env::var_os("NOTIFY_SOCKET")
        && !notify_socket.is_empty()
    {
        let msg = format!(
            "READY=1\nSTATUS=Veyra services ready ({})\nMAINPID={}\n",
            config_path.display(),
            std::process::id()
        );
        if let Err(err) = send_notify_datagram(&notify_socket, msg.as_bytes()) {
            warn!(?err, socket = ?notify_socket, "Failed sending NOTIFY_SOCKET READY=1");
        }
    }
}

fn send_notify_datagram(socket: &std::ffi::OsStr, payload: &[u8]) -> std::io::Result<()> {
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
