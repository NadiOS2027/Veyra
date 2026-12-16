//! End-to-end integration tests for `veyra-session`:
//! 1. Readiness-driven startup causality + reverse-dependency teardown via binary SIGTERM.
//! 2. Fault-isolated crash recovery for `veyra-shell` and `veyra-services` preserving compositor.
//! 3. Crash-loop circuit breaker halts repeated fast crashes cleanly.
//! 4. Dynamic `fcitx5` start/stop via `org.veyra.Services1.Config` `ConfigChanged` over private D-Bus.
//! 5. Compositor early exit before `--ready-fd` fails fast.

use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

use tokio::time::sleep;
use veyra_session::{
    process::RestartPolicy,
    supervisor::{CommandSpec, SessionConfig, run_session},
};

struct PrivateDbusDaemon {
    address: String,
    child: Child,
}

impl Drop for PrivateDbusDaemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn spawn_private_dbus_daemon(dir: &Path) -> anyhow::Result<PrivateDbusDaemon> {
    let sock_path = dir.join("dbus.sock");
    let conf_path = dir.join("dbus.conf");
    let conf = format!(
        "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
         \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
         <busconfig>\n\
           <type>session</type>\n\
           <listen>unix:path={}</listen>\n\
           <auth>EXTERNAL</auth>\n\
           <policy context=\"default\">\n\
             <allow send_destination=\"*\"/>\n\
             <allow eavesdrop=\"true\"/>\n\
             <allow own=\"*\"/>\n\
           </policy>\n\
         </busconfig>\n",
        sock_path.display()
    );
    fs::write(&conf_path, conf)?;

    let mut child = Command::new("dbus-daemon")
        .arg("--nofork")
        .arg("--print-address=1")
        .arg(format!("--config-file={}", conf_path.display()))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("missing dbus-daemon stdout"))?;
    let mut reader = BufReader::new(stdout);
    let mut address = String::new();
    reader.read_line(&mut address)?;
    let address = address.trim().to_string();
    if address.is_empty() {
        anyhow::bail!("dbus-daemon printed empty address");
    }
    Ok(PrivateDbusDaemon { address, child })
}

fn write_exec_script(path: &Path, body: &str) -> anyhow::Result<()> {
    fs::write(path, body)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn real_veyra_services_bin() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let release = root.join("veyra-services/target/release/veyra-services");
    if release.is_file() {
        return release;
    }
    let debug = root.join("veyra-services/target/debug/veyra-services");
    if debug.is_file() {
        return debug;
    }
    panic!(
        "veyra-services binary not found at {} or {}; build veyra-services first",
        release.display(),
        debug.display()
    );
}

async fn wait_for_file(path: &Path, timeout: Duration) -> anyhow::Result<String> {
    let start = tokio::time::Instant::now();
    loop {
        if let Ok(content) = fs::read_to_string(path)
            && !content.trim().is_empty()
        {
            return Ok(content);
        }
        if start.elapsed() >= timeout {
            anyhow::bail!("timed out waiting for file {}", path.display());
        }
        sleep(Duration::from_millis(25)).await;
    }
}

async fn wait_until<F>(mut cond: F, timeout: Duration, desc: &str) -> anyhow::Result<()>
where
    F: FnMut() -> bool,
{
    let start = tokio::time::Instant::now();
    loop {
        if cond() {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            anyhow::bail!("timed out waiting for condition: {desc}");
        }
        sleep(Duration::from_millis(25)).await;
    }
}

fn mock_compositor_script(
    dir: &Path,
    sock_path: &Path,
    log_path: &Path,
) -> anyhow::Result<PathBuf> {
    let script = dir.join("mock-compositor.sh");
    let body = format!(
        "#!/usr/bin/env bash\n\
         set -euo pipefail\n\
         LOG=\"{log}\"\n\
         PIDFILE=\"{dir}/compositor.pid\"\n\
         echo \"$$\" > \"$PIDFILE\"\n\
         sleep 0.12\n\
         echo \"compositor:ready\" >> \"$LOG\"\n\
         printf 'WAYLAND_DISPLAY=wayland-test-session\\nVEYRA_IPC_SOCKET={sock}\\n' >&3\n\
         exec 3>&-\n\
         sleep 30 &\n\
         CHILD=$!\n\
         trap 'kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; echo \"compositor:stopped\" >> \"$LOG\"; exit 0' TERM INT\n\
         wait \"$CHILD\" || true\n\
         echo \"compositor:stopped\" >> \"$LOG\"\n",
        log = log_path.display(),
        dir = dir.display(),
        sock = sock_path.display(),
    );
    write_exec_script(&script, &body)?;
    Ok(script)
}

#[tokio::test]
async fn readiness_ordered_startup_and_reverse_teardown() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let log_path = temp.path().join("events.log");
    let config_path = temp.path().join("veyra/config.toml");
    let ipc_sock = temp.path().join("veyra-ipc-test.sock");

    let comp_script = mock_compositor_script(temp.path(), &ipc_sock, &log_path)?;
    let services_bin = real_veyra_services_bin();
    let srv_wrapper = temp.path().join("services-wrapper.sh");
    write_exec_script(
        &srv_wrapper,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             case \" $* \" in\n\
               *\" --print-config \"*) echo \"services:probe\" >> \"{log}\" ;;\n\
               *) echo \"services:starting\" >> \"{log}\" ;;\n\
             esac\n\
             exec \"{bin}\" \"$@\"\n",
            log = log_path.display(),
            bin = services_bin.display(),
        ),
    )?;

    let shell_script = temp.path().join("mock-shell.sh");
    write_exec_script(
        &shell_script,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             LOG=\"{log}\"\n\
             {{\n\
               echo \"shell:started\"\n\
               echo \"WAYLAND_DISPLAY=${{WAYLAND_DISPLAY:-}}\"\n\
               echo \"VEYRA_IPC_SOCKET=${{VEYRA_IPC_SOCKET:-}}\"\n\
               echo \"XDG_CURRENT_DESKTOP=${{XDG_CURRENT_DESKTOP:-}}\"\n\
               echo \"XMODIFIERS=${{XMODIFIERS:-}}\"\n\
               echo \"QT_IM_MODULES=${{QT_IM_MODULES:-}}\"\n\
               echo \"GTK_IM_MODULE=${{GTK_IM_MODULE:-<unset>}}\"\n\
             }} > \"{dir}/shell.env\"\n\
             echo \"shell:started\" >> \"$LOG\"\n\
             sleep 30 &\n\
             CHILD=$!\n\
             trap 'kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; echo \"shell:stopped\" >> \"$LOG\"; exit 0' TERM INT\n\
             wait \"$CHILD\" || true\n",
            log = log_path.display(),
            dir = temp.path().display(),
        ),
    )?;

    let ime_script = temp.path().join("mock-fcitx5.sh");
    write_exec_script(
        &ime_script,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             LOG=\"{log}\"\n\
             echo \"ime:started:$*\" >> \"$LOG\"\n\
             echo \"started\" > \"{dir}/ime.started\"\n\
             sleep 30 &\n\
             CHILD=$!\n\
             trap 'kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; echo \"ime:stopped\" >> \"$LOG\"; exit 0' TERM INT\n\
             wait \"$CHILD\" || true\n",
            log = log_path.display(),
            dir = temp.path().display(),
        ),
    )?;

    let session_bin = env!("CARGO_BIN_EXE_veyra-session");
    let mut session_child = tokio::process::Command::new(session_bin)
        .arg("--compositor-bin")
        .arg(&comp_script)
        .arg("--services-bin")
        .arg(&srv_wrapper)
        .arg("--shell-bin")
        .arg(&shell_script)
        .arg("--ime-bin")
        .arg(&ime_script)
        .arg("--config")
        .arg(&config_path)
        .arg("--no-autostart")
        .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address)
        .env("GTK_IM_MODULE", "xim-stale")
        .env("XDG_CONFIG_HOME", temp.path().join("cfg"))
        .spawn()?;

    let shell_env = wait_for_file(&temp.path().join("shell.env"), Duration::from_secs(8)).await?;
    wait_for_file(&temp.path().join("ime.started"), Duration::from_secs(8)).await?;

    assert!(shell_env.contains("WAYLAND_DISPLAY=wayland-test-session\n"));
    assert!(shell_env.contains(&format!("VEYRA_IPC_SOCKET={}\n", ipc_sock.display())));
    assert!(shell_env.contains("XDG_CURRENT_DESKTOP=Veyra\n"));
    assert!(shell_env.contains("XMODIFIERS=@im=fcitx\n"));
    assert!(shell_env.contains("QT_IM_MODULES=wayland;fcitx;ibus\n"));
    assert!(shell_env.contains("GTK_IM_MODULE=<unset>\n"));

    if let Some(pid) = session_child.id() {
        // SAFETY: sending SIGTERM to our test subprocess triggers reverse teardown.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    }
    let status = tokio::time::timeout(Duration::from_secs(8), session_child.wait()).await??;
    assert!(status.success(), "session exited with {status:?}");

    let events: Vec<String> = fs::read_to_string(&log_path)?
        .lines()
        .map(String::from)
        .collect();
    let idx = |needle: &str| -> usize {
        events
            .iter()
            .position(|l| l.starts_with(needle))
            .unwrap_or_else(|| panic!("missing event '{needle}' in {events:?}"))
    };

    assert!(idx("compositor:ready") < idx("services:starting"));
    assert!(idx("services:starting") < idx("shell:started"));
    assert!(idx("services:starting") < idx("ime:started:-D -r"));
    assert!(idx("shell:stopped") < idx("compositor:stopped"));
    assert!(idx("ime:stopped") < idx("compositor:stopped"));
    Ok(())
}

#[tokio::test]
async fn shell_and_services_crash_recovery_preserves_compositor() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let log_path = temp.path().join("events.log");
    let config_path = temp.path().join("veyra/config.toml");
    let ipc_sock = temp.path().join("veyra-ipc-recovery.sock");

    let comp_script = mock_compositor_script(temp.path(), &ipc_sock, &log_path)?;
    let services_bin = real_veyra_services_bin();
    let srv_wrapper = temp.path().join("services-pid-wrapper.sh");
    write_exec_script(
        &srv_wrapper,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             case \" $* \" in\n\
               *\" --print-config \"*) ;;\n\
               *)\n\
                 echo \"$$\" > \"{dir}/services.pid\"\n\
                 echo \"$$\" >> \"{dir}/services.pids\"\n\
                 ;;\n\
             esac\n\
             exec \"{bin}\" \"$@\"\n",
            dir = temp.path().display(),
            bin = services_bin.display(),
        ),
    )?;

    let shell_script = temp.path().join("shell-pid.sh");
    write_exec_script(
        &shell_script,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             echo \"$$\" > \"{dir}/shell.pid\"\n\
             echo \"$$\" >> \"{dir}/shell.pids\"\n\
             sleep 30 &\n\
             CHILD=$!\n\
             trap 'kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; exit 0' TERM INT\n\
             wait \"$CHILD\" || true\n",
            dir = temp.path().display(),
        ),
    )?;

    let mut cfg = SessionConfig::new(CommandSpec {
        program: comp_script,
        args: Vec::new(),
    });
    cfg.services = Some(CommandSpec {
        program: srv_wrapper,
        args: Vec::new(),
    });
    cfg.shell = Some(CommandSpec {
        program: shell_script,
        args: Vec::new(),
    });
    cfg.config_path = Some(config_path);
    cfg.dbus_address = Some(daemon.address.clone());
    cfg.pass_policy_to_compositor = false;
    cfg.restart_policy = RestartPolicy {
        initial_backoff: Duration::from_millis(40),
        max_backoff: Duration::from_millis(120),
        stable_uptime: Duration::from_secs(15),
        max_quick_restarts: 5,
        crash_window: Duration::from_secs(30),
    };

    let session_task = tokio::spawn(run_session(cfg));

    let comp_pid: i32 = wait_for_file(&temp.path().join("compositor.pid"), Duration::from_secs(5))
        .await?
        .trim()
        .parse()?;
    let shell_pid1: i32 = wait_for_file(&temp.path().join("shell.pid"), Duration::from_secs(5))
        .await?
        .trim()
        .parse()?;
    let srv_pid1: i32 = wait_for_file(&temp.path().join("services.pid"), Duration::from_secs(5))
        .await?
        .trim()
        .parse()?;

    // Crash shell and verify restart with compositor untouched
    unsafe { libc::kill(shell_pid1, libc::SIGKILL) };
    wait_until(
        || {
            fs::read_to_string(temp.path().join("shell.pids"))
                .map(|s| s.lines().count() >= 2)
                .unwrap_or(false)
        },
        Duration::from_secs(5),
        "shell restart",
    )
    .await?;

    // Crash veyra-services and verify restart with compositor still alive
    unsafe { libc::kill(srv_pid1, libc::SIGKILL) };
    wait_until(
        || {
            fs::read_to_string(temp.path().join("services.pids"))
                .map(|s| s.lines().count() >= 2)
                .unwrap_or(false)
        },
        Duration::from_secs(5),
        "services restart",
    )
    .await?;

    // Compositor must still have its original single PID
    assert_eq!(
        fs::read_to_string(temp.path().join("compositor.pid"))?
            .trim()
            .parse::<i32>()?,
        comp_pid
    );

    // End session by stopping compositor
    unsafe { libc::kill(comp_pid, libc::SIGTERM) };
    let outcome = tokio::time::timeout(Duration::from_secs(8), session_task).await???;
    assert!(outcome.shell_restarts >= 1);
    assert!(outcome.services_restarts >= 1);
    Ok(())
}

#[tokio::test]
async fn crash_loop_circuit_breaker_stops_thrashing() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let log_path = temp.path().join("events.log");
    let ipc_sock = temp.path().join("veyra-ipc-breaker.sock");
    let comp_script = mock_compositor_script(temp.path(), &ipc_sock, &log_path)?;

    let crashy_shell = temp.path().join("crashy-shell.sh");
    write_exec_script(
        &crashy_shell,
        &format!(
            "#!/usr/bin/env bash\n\
             echo \"x\" >> \"{dir}/crash_count.txt\"\n\
             exit 1\n",
            dir = temp.path().display(),
        ),
    )?;

    let mut cfg = SessionConfig::new(CommandSpec {
        program: comp_script,
        args: Vec::new(),
    });
    cfg.shell = Some(CommandSpec {
        program: crashy_shell,
        args: Vec::new(),
    });
    cfg.skip_config_probe = true;
    cfg.pass_policy_to_compositor = false;
    cfg.restart_policy = RestartPolicy {
        initial_backoff: Duration::from_millis(20),
        max_backoff: Duration::from_millis(40),
        stable_uptime: Duration::from_secs(10),
        max_quick_restarts: 3,
        crash_window: Duration::from_secs(30),
    };

    let session_task = tokio::spawn(run_session(cfg));
    let comp_pid: i32 = wait_for_file(&temp.path().join("compositor.pid"), Duration::from_secs(5))
        .await?
        .trim()
        .parse()?;

    sleep(Duration::from_millis(450)).await;

    let launches = fs::read_to_string(temp.path().join("crash_count.txt"))?
        .lines()
        .count();
    assert_eq!(
        launches, 4,
        "1 initial launch + 3 retries before circuit breaker"
    );

    unsafe { libc::kill(comp_pid, libc::SIGTERM) };
    let outcome = tokio::time::timeout(Duration::from_secs(5), session_task).await???;
    assert_eq!(outcome.shell_restarts, 3);
    Ok(())
}

#[tokio::test]
async fn dynamic_ime_toggle_via_dbus_config_changed() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let log_path = temp.path().join("events.log");
    let config_path = temp.path().join("veyra/config.toml");
    let ipc_sock = temp.path().join("veyra-ipc-ime.sock");

    let comp_script = mock_compositor_script(temp.path(), &ipc_sock, &log_path)?;
    let ime_script = temp.path().join("mock-ime-state.sh");
    let running_marker = temp.path().join("ime.running");
    write_exec_script(
        &ime_script,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             MARKER=\"{marker}\"\n\
             touch \"$MARKER\"\n\
             sleep 30 &\n\
             CHILD=$!\n\
             trap 'rm -f \"$MARKER\"; kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; exit 0' TERM INT\n\
             wait \"$CHILD\" || true\n\
             rm -f \"$MARKER\"\n",
            marker = running_marker.display(),
        ),
    )?;

    let mut cfg = SessionConfig::new(CommandSpec {
        program: comp_script,
        args: Vec::new(),
    });
    cfg.services = Some(CommandSpec {
        program: real_veyra_services_bin(),
        args: Vec::new(),
    });
    cfg.ime = Some(CommandSpec {
        program: ime_script,
        args: vec!["-D".to_string(), "-r".to_string()],
    });
    cfg.config_path = Some(config_path);
    cfg.dbus_address = Some(daemon.address.clone());
    cfg.pass_policy_to_compositor = false;

    let session_task = tokio::spawn(run_session(cfg));
    let comp_pid: i32 = wait_for_file(&temp.path().join("compositor.pid"), Duration::from_secs(5))
        .await?
        .trim()
        .parse()?;

    wait_until(
        || running_marker.exists(),
        Duration::from_secs(5),
        "ime marker created",
    )
    .await?;

    let bus = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let proxy = zbus::Proxy::new(
        &bus,
        "org.veyra.Services1",
        "/org/veyra/Services1/Config",
        "org.veyra.Services1.Config",
    )
    .await?;

    let _: String = proxy
        .call("SetValue", &("input.ime_enabled", "false"))
        .await?;
    wait_until(
        || !running_marker.exists(),
        Duration::from_secs(5),
        "ime marker removed after disable",
    )
    .await?;

    let _: String = proxy
        .call("SetValue", &("input.ime_enabled", "true"))
        .await?;
    wait_until(
        || running_marker.exists(),
        Duration::from_secs(5),
        "ime marker restored after enable",
    )
    .await?;

    unsafe { libc::kill(comp_pid, libc::SIGTERM) };
    let outcome = tokio::time::timeout(Duration::from_secs(8), session_task).await???;
    assert_eq!(outcome.wayland_display, "wayland-test-session");
    Ok(())
}

#[tokio::test]
async fn compositor_early_exit_fails_fast() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let early_comp = temp.path().join("early-exit-compositor.sh");
    write_exec_script(&early_comp, "#!/usr/bin/env bash\nexit 42\n")?;
    let sentinel = temp.path().join("shell-should-never-run");
    let shell_script = temp.path().join("sentinel-shell.sh");
    write_exec_script(
        &shell_script,
        &format!("#!/usr/bin/env bash\ntouch \"{}\"\n", sentinel.display()),
    )?;

    let mut cfg = SessionConfig::new(CommandSpec {
        program: early_comp,
        args: Vec::new(),
    });
    cfg.shell = Some(CommandSpec {
        program: shell_script,
        args: Vec::new(),
    });
    cfg.skip_config_probe = true;
    cfg.pass_policy_to_compositor = false;
    cfg.ready_timeout = Duration::from_secs(15);

    let start = tokio::time::Instant::now();
    let res = run_session(cfg).await;
    assert!(res.is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(!sentinel.exists());
    Ok(())
}
