//! Overlapping DRM master handoff coordination for `Veyra-Greeter` Path 2 (`greetd-handoff`).
//!
//! Coordinates zero-black-screen transitions from `veyra-compositor --greeter` to the
//! incoming user's `veyra-compositor --handoff-socket <path>`:
//! 1. Greeter UI completes authentication, dissolves to pure frosted wallpaper, sends IPC
//!    `prepare_handoff`, calls `greetd` `start_session`, and exits.
//! 2. Greeter compositor drops `libinput` / `libseat` session (releasing DRM master) while
//!    keeping `DrmOutputManager` (`drm_fd` + active scanout FB) alive so the kernel does not
//!    invoke `drm_fb_release` to blank the CRTC.
//! 3. Greeter compositor signals `HANDOFF_READY\n` on `--handoff-ready-fd`, letting `greetd`
//!    spawn the user session immediately.
//! 4. Incoming user compositor defers its first KMS flip until `veyra-shell`'s matching blurred
//!    background surface commits (bounded by `--handoff-timeout-ms`, default 1500 ms), performs
//!    one atomic VBlank swap, and sends `HANDOFF_DONE <first_flip_ms>\n` over `--handoff-socket`.
//! 5. Greeter compositor receives `HANDOFF_DONE` (or reaches the 1500 ms failsafe timeout), logs
//!    structured KMS handoff telemetry, drops `drm_fd`, and exits `0`.

use std::{
    fs::{self, File, Permissions},
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    os::{
        fd::FromRawFd,
        unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use tracing::{debug, info, warn};

/// Default maximum time the greeter compositor holds the scanout FB after releasing DRM master.
pub const DEFAULT_HANDOFF_TIMEOUT_MS: u64 = 1500;

/// Handoff role and configuration resolved from compositor CLI flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffConfig {
    pub greeter_mode: bool,
    pub socket_path: Option<PathBuf>,
    pub ready_fd: Option<i32>,
    pub timeout: Duration,
}

impl Default for HandoffConfig {
    fn default() -> Self {
        Self {
            greeter_mode: false,
            socket_path: None,
            ready_fd: None,
            timeout: Duration::from_millis(DEFAULT_HANDOFF_TIMEOUT_MS),
        }
    }
}

impl HandoffConfig {
    /// True when running as the outgoing `greetd` greeter compositor with handoff coordination.
    pub fn is_greeter(&self) -> bool {
        self.greeter_mode
    }

    /// True when running as the incoming user compositor that should defer its first flip
    /// and notify the outgoing greeter upon first atomic VBlank swap.
    pub fn is_receiver(&self) -> bool {
        !self.greeter_mode && self.socket_path.is_some()
    }
}

/// Telemetry returned once the greeter compositor finishes its handoff hold window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandoffOutcome {
    pub completed: bool,
    pub hold_ms: u64,
    pub receiver_first_flip_ms: Option<u64>,
}

/// Non-blocking Unix domain listener bound by `veyra-compositor --greeter`.
pub struct HandoffListener {
    socket_path: PathBuf,
    listener: UnixListener,
}

impl HandoffListener {
    /// Bind a fresh Unix socket at `socket_path` accessible to the incoming user session.
    pub fn bind(socket_path: PathBuf) -> anyhow::Result<Self> {
        if let Some(parent) = socket_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        if socket_path.exists() {
            let _ = fs::remove_file(&socket_path);
        }

        let listener = UnixListener::bind(&socket_path)?;
        // Parent runtime directory (/run/veyra-greeter) controls access; allow the newly
        // spawned desktop user to signal HANDOFF_DONE even when its primary group differs.
        if let Err(err) = fs::set_permissions(&socket_path, Permissions::from_mode(0o666)) {
            warn!(
                ?err,
                path = %socket_path.display(),
                "Failed setting permissions on handoff socket"
            );
        }
        listener.set_nonblocking(true)?;
        info!(path = %socket_path.display(), "Bound DRM handoff coordination socket");
        Ok(Self {
            socket_path,
            listener,
        })
    }

    /// Block up to `timeout` waiting for the incoming user compositor to send `HANDOFF_DONE`.
    pub fn wait_for_done(&self, hold_start: Instant, timeout: Duration) -> HandoffOutcome {
        let mut clients: Vec<(UnixStream, Vec<u8>)> = Vec::new();
        loop {
            loop {
                match self.listener.accept() {
                    Ok((stream, _)) => {
                        if stream.set_nonblocking(true).is_ok() {
                            clients.push((stream, Vec::new()));
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                    Err(err) => {
                        warn!(?err, "Error accepting handoff completion connection");
                        break;
                    }
                }
            }

            let mut idx = 0;
            while idx < clients.len() {
                let mut remove = false;
                let mut buf = [0_u8; 256];
                loop {
                    match clients[idx].0.read(&mut buf) {
                        Ok(0) => {
                            remove = true;
                            break;
                        }
                        Ok(n) => {
                            clients[idx].1.extend_from_slice(&buf[..n]);
                            if clients[idx].1.len() > 4096 {
                                remove = true;
                                break;
                            }
                        }
                        Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                        Err(_) => {
                            remove = true;
                            break;
                        }
                    }
                }

                if let Some(pos) = clients[idx].1.iter().position(|&b| b == b'\n') {
                    let line = String::from_utf8_lossy(&clients[idx].1[..pos]);
                    if let Some(rest) = line.trim().strip_prefix("HANDOFF_DONE") {
                        let receiver_first_flip_ms = rest.trim().parse::<u64>().ok();
                        return HandoffOutcome {
                            completed: true,
                            hold_ms: hold_start.elapsed().as_millis() as u64,
                            receiver_first_flip_ms,
                        };
                    }
                }

                if remove {
                    clients.swap_remove(idx);
                } else {
                    idx += 1;
                }
            }

            if hold_start.elapsed() >= timeout {
                return HandoffOutcome {
                    completed: false,
                    hold_ms: hold_start.elapsed().as_millis() as u64,
                    receiver_first_flip_ms: None,
                };
            }

            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for HandoffListener {
    fn drop(&mut self) {
        if self.socket_path.exists() {
            let _ = fs::remove_file(&self.socket_path);
        }
    }
}

/// Signal the launcher pipe that DRM master has been released while the scanout FB stays held,
/// then immediately close `ready_fd` so `greetd` can spawn the user session without delay.
pub fn notify_handoff_ready(ready_fd: Option<i32>) {
    let Some(fd) = ready_fd else {
        return;
    };
    if fd < 0 {
        warn!(fd, "Ignoring negative --handoff-ready-fd value");
        return;
    }
    // SAFETY: `--handoff-ready-fd` passes ownership of a dedicated writable pipe FD from
    // `veyra-greeter-launcher` for one-shot handoff readiness notification and immediate close.
    let mut file = unsafe { File::from_raw_fd(fd) };
    if let Err(err) = file
        .write_all(b"HANDOFF_READY\n")
        .and_then(|()| file.flush())
    {
        warn!(
            fd,
            ?err,
            "Failed writing HANDOFF_READY to --handoff-ready-fd"
        );
    } else {
        debug!(fd, "Signaled HANDOFF_READY and closed --handoff-ready-fd");
    }
}

/// Notify the outgoing greeter compositor that our incoming CRTC atomic swap has completed.
pub fn send_handoff_done(socket_path: &Path, first_flip_ms: u64) -> Result<(), std::io::Error> {
    let mut stream = UnixStream::connect(socket_path)?;
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    writeln!(stream, "HANDOFF_DONE {first_flip_ms}")?;
    stream.flush()?;
    Ok(())
}

/// Read an optional single-line status helper (used by tests/diagnostics).
pub fn read_handoff_line(mut stream: UnixStream) -> std::io::Result<String> {
    let mut reader = BufReader::new(&mut stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{PipeReader, pipe},
        os::fd::IntoRawFd,
    };

    #[test]
    fn handoff_listener_receives_done_and_cleans_socket() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sock_path = dir.path().join("handoff.sock");
        let listener = HandoffListener::bind(sock_path.clone()).expect("bind handoff listener");
        assert!(sock_path.exists());

        let sock_clone = sock_path.clone();
        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            send_handoff_done(&sock_clone, 184).expect("send HANDOFF_DONE");
        });

        let start = Instant::now();
        let outcome = listener.wait_for_done(start, Duration::from_millis(1000));
        sender.join().expect("join sender");

        assert!(outcome.completed);
        assert_eq!(outcome.receiver_first_flip_ms, Some(184));
        assert!(outcome.hold_ms < 1000);

        drop(listener);
        assert!(!sock_path.exists());
    }

    #[test]
    fn handoff_listener_times_out_cleanly_within_budget() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sock_path = dir.path().join("handoff-timeout.sock");
        let listener = HandoffListener::bind(sock_path).expect("bind handoff listener");

        let start = Instant::now();
        let outcome = listener.wait_for_done(start, Duration::from_millis(45));
        assert!(!outcome.completed);
        assert_eq!(outcome.receiver_first_flip_ms, None);
        assert!(outcome.hold_ms >= 40);
    }

    #[test]
    fn notify_handoff_ready_writes_signal_and_closes_fd() {
        let (mut reader, writer): (PipeReader, _) = pipe().expect("create pipe");
        notify_handoff_ready(Some(writer.into_raw_fd()));

        let mut buf = String::new();
        reader.read_to_string(&mut buf).expect("read HANDOFF_READY");
        assert_eq!(buf, "HANDOFF_READY\n");
    }
}
