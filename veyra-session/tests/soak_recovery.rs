//! Multi-component soak and crash-recovery harness for Phase 7 M7.3:
//! 1. 40 alternating config mutations across `veyra-services` D-Bus + atomic TOML
//!    file reloads, verifying live `veyra-portal` `Settings` convergence and
//!    bounded `/proc/<pid>/fd` + `VmRSS` growth.
//! 2. Repeated `SIGKILL` crashes of both `veyra-shell` (3x) and `veyra-services` (2x)
//!    under `veyra_session::supervisor::run_session`, verifying compositor PID
//!    preservation, bounded process restarts, and full `org.veyra.Services1` recovery.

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
use zbus::{Proxy, zvariant::OwnedValue};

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

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_private_dbus_daemon(dir: &Path) -> anyhow::Result<PrivateDbusDaemon> {
    let sock_path = dir.join("dbus-soak.sock");
    let conf_path = dir.join("dbus-soak.conf");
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

fn resolve_workspace_binary(rel_dir: &str, bin_name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    let release = root.join(rel_dir).join("target/release").join(bin_name);
    if release.is_file() {
        return release;
    }
    let debug = root.join(rel_dir).join("target/debug").join(bin_name);
    if debug.is_file() {
        return debug;
    }
    panic!(
        "{bin_name} not found at {} or {}; build {rel_dir} first",
        release.display(),
        debug.display()
    );
}

fn read_proc_fd_count(pid: u32) -> anyhow::Result<usize> {
    let mut count = 0usize;
    for entry in fs::read_dir(format!("/proc/{pid}/fd"))? {
        if entry.is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

fn read_proc_rss_kib(pid: u32) -> anyhow::Result<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status"))?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kib_str = rest.split_whitespace().next().unwrap_or("0");
            return Ok(kib_str.parse::<u64>()?);
        }
    }
    anyhow::bail!("VmRSS not found in /proc/{pid}/status")
}

async fn wait_for_bus_owner(
    conn: &zbus::Connection,
    bus_name: &'static str,
    timeout: Duration,
) -> anyhow::Result<()> {
    let dbus = zbus::fdo::DBusProxy::new(conn).await?;
    let start = tokio::time::Instant::now();
    loop {
        let name: zbus::names::BusName<'_> = bus_name.try_into()?;
        if dbus.name_has_owner(name).await.unwrap_or(false) {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            anyhow::bail!("timed out waiting for D-Bus owner {bus_name}");
        }
        sleep(Duration::from_millis(25)).await;
    }
}

fn write_exec_script(path: &Path, body: &str) -> anyhow::Result<()> {
    fs::write(path, body)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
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

#[tokio::test]
async fn soak_config_reload_and_portal_settings_convergence_with_fd_rss_bounds()
-> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let config_dir = temp.path().join("veyra");
    fs::create_dir_all(&config_dir)?;
    let config_path = config_dir.join("config.toml");

    let services_bin = resolve_workspace_binary("veyra-services", "veyra-services");
    let portal_bin = resolve_workspace_binary("veyra-portal", "xdg-desktop-portal-veyra");

    let services_child = ChildGuard(
        Command::new(&services_bin)
            .arg("--config")
            .arg(&config_path)
            .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address)
            .env("XDG_CONFIG_HOME", temp.path())
            .env("XDG_RUNTIME_DIR", temp.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let portal_child = ChildGuard(
        Command::new(&portal_bin)
            .arg("--replace")
            .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address)
            .env("XDG_CONFIG_HOME", temp.path())
            .env("XDG_RUNTIME_DIR", temp.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?,
    );

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    wait_for_bus_owner(&client, "org.veyra.Services1", Duration::from_secs(5)).await?;
    wait_for_bus_owner(
        &client,
        "org.freedesktop.impl.portal.desktop.veyra",
        Duration::from_secs(5),
    )
    .await?;

    let services_pid = services_child.0.id();
    let portal_pid = portal_child.0.id();

    let svc_proxy = Proxy::new(
        &client,
        "org.veyra.Services1",
        "/org/veyra/Services1/Config",
        "org.veyra.Services1.Config",
    )
    .await?;
    let settings_proxy = Proxy::new(
        &client,
        "org.freedesktop.impl.portal.desktop.veyra",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.impl.portal.Settings",
    )
    .await?;

    // Settle initial watch/DBus allocations before baseline snapshot.
    let _: String = svc_proxy
        .call("SetValue", &("appearance.color_scheme", "\"dark\""))
        .await?;
    sleep(Duration::from_millis(120)).await;

    let svc_fd_before = read_proc_fd_count(services_pid)?;
    let svc_rss_before = read_proc_rss_kib(services_pid)?;
    let portal_fd_before = read_proc_fd_count(portal_pid)?;
    let portal_rss_before = read_proc_rss_kib(portal_pid)?;

    // 40 alternating mutations: 20 via D-Bus SetValue + 20 via atomic TOML rewrites.
    let accents = ["#f38ba8", "#89b4fa", "#a6e3a1", "#fab387"];
    let tmp_toml = config_dir.join("config.toml.tmp");
    for round in 0..20usize {
        let dbus_scheme = if round % 2 == 0 { "light" } else { "dark" };
        let dbus_accent = accents[round % accents.len()];
        let _: String = svc_proxy
            .call(
                "SetValue",
                &("appearance.color_scheme", format!("\"{dbus_scheme}\"")),
            )
            .await?;
        let _: String = svc_proxy
            .call(
                "SetValue",
                &("appearance.accent_color", format!("\"{dbus_accent}\"")),
            )
            .await?;

        let disk_scheme = if round == 19 {
            "light"
        } else if round % 2 == 0 {
            "dark"
        } else {
            "light"
        };
        let disk_accent = accents[(round + 1) % accents.len()];
        let toml_body = format!(
            "schema_version = 1\n\
             [appearance]\n\
             color_scheme = \"{disk_scheme}\"\n\
             accent_color = \"{disk_accent}\"\n"
        );
        fs::write(&tmp_toml, toml_body)?;
        fs::rename(&tmp_toml, &config_path)?;
        sleep(Duration::from_millis(220)).await;
    }

    // Final expected color_scheme is "light" -> portal code 2.
    let mut converged = false;
    let mut last_code = 0u32;
    for _ in 0..20 {
        let val: OwnedValue = settings_proxy
            .call("Read", &("org.freedesktop.appearance", "color-scheme"))
            .await?;
        last_code = u32::try_from(val).unwrap_or(0);
        if last_code == 2 {
            converged = true;
            break;
        }
        sleep(Duration::from_millis(100)).await;
    }
    assert!(
        converged,
        "portal Settings failed to converge to color-scheme=2 (light), last_code={last_code}"
    );

    let svc_fd_after = read_proc_fd_count(services_pid)?;
    let svc_rss_after = read_proc_rss_kib(services_pid)?;
    let portal_fd_after = read_proc_fd_count(portal_pid)?;
    let portal_rss_after = read_proc_rss_kib(portal_pid)?;

    let svc_fd_delta = svc_fd_after.saturating_sub(svc_fd_before);
    let svc_rss_delta = svc_rss_after.saturating_sub(svc_rss_before);
    let portal_fd_delta = portal_fd_after.saturating_sub(portal_fd_before);
    let portal_rss_delta = portal_rss_after.saturating_sub(portal_rss_before);

    println!(
        "SOAK METRICS (40 config mutations): \
         veyra-services fd {svc_fd_before}->{svc_fd_after} (delta={svc_fd_delta}) rss {svc_rss_before}->{svc_rss_after} KiB (delta={svc_rss_delta} KiB) | \
         veyra-portal fd {portal_fd_before}->{portal_fd_after} (delta={portal_fd_delta}) rss {portal_rss_before}->{portal_rss_after} KiB (delta={portal_rss_delta} KiB)"
    );

    assert!(
        svc_fd_delta <= 8,
        "veyra-services FD delta exceeded bound: {svc_fd_before} -> {svc_fd_after}"
    );
    assert!(
        portal_fd_delta <= 8,
        "veyra-portal FD delta exceeded bound: {portal_fd_before} -> {portal_fd_after}"
    );
    assert!(
        svc_rss_delta <= 16_384,
        "veyra-services RSS delta exceeded 16 MiB: {svc_rss_delta} KiB"
    );
    assert!(
        portal_rss_delta <= 16_384,
        "veyra-portal RSS delta exceeded 16 MiB: {portal_rss_delta} KiB"
    );

    drop(portal_child);
    drop(services_child);
    Ok(())
}

#[tokio::test]
async fn soak_repeated_service_and_shell_crashes_preserve_session_and_recover_dbus()
-> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let log_path = temp.path().join("soak-events.log");
    let config_path = temp.path().join("veyra/config.toml");
    let ipc_sock = temp.path().join("veyra-ipc-soak.sock");

    let comp_script = temp.path().join("mock-comp-soak.sh");
    write_exec_script(
        &comp_script,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             echo \"$$\" > \"{dir}/compositor.pid\"\n\
             printf 'WAYLAND_DISPLAY=wayland-soak-0\\nVEYRA_IPC_SOCKET={sock}\\n' >&3\n\
             exec 3>&-\n\
             sleep 30 &\n\
             CHILD=$!\n\
             trap 'kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; exit 0' TERM INT\n\
             wait \"$CHILD\" || true\n",
            dir = temp.path().display(),
            sock = ipc_sock.display(),
        ),
    )?;

    let services_bin = resolve_workspace_binary("veyra-services", "veyra-services");
    let srv_wrapper = temp.path().join("services-soak-wrapper.sh");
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

    let shell_script = temp.path().join("shell-soak.sh");
    write_exec_script(
        &shell_script,
        &format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             echo \"$$\" > \"{dir}/shell.pid\"\n\
             echo \"$$\" >> \"{dir}/shell.pids\"\n\
             echo \"shell:start:$$\" >> \"{log}\"\n\
             sleep 30 &\n\
             CHILD=$!\n\
             trap 'kill $CHILD 2>/dev/null || true; wait $CHILD 2>/dev/null || true; exit 0' TERM INT\n\
             wait \"$CHILD\" || true\n",
            dir = temp.path().display(),
            log = log_path.display(),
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
        initial_backoff: Duration::from_millis(35),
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
    wait_for_file(&temp.path().join("shell.pid"), Duration::from_secs(5)).await?;
    wait_for_file(&temp.path().join("services.pid"), Duration::from_secs(5)).await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;

    // 3x SIGKILL on veyra-shell.
    for crash_i in 1..=3usize {
        let cur_pid: i32 = fs::read_to_string(temp.path().join("shell.pid"))?
            .trim()
            .parse()?;
        // SAFETY: terminating our own test mock child to exercise supervisor respawn.
        unsafe { libc::kill(cur_pid, libc::SIGKILL) };
        let expected_starts = crash_i + 1;
        wait_until(
            || {
                fs::read_to_string(temp.path().join("shell.pids"))
                    .map(|s| s.lines().count() >= expected_starts)
                    .unwrap_or(false)
            },
            Duration::from_secs(5),
            "shell soak restart",
        )
        .await?;
    }

    // 2x SIGKILL on veyra-services.
    for crash_i in 1..=2usize {
        wait_for_bus_owner(&client, "org.veyra.Services1", Duration::from_secs(5)).await?;
        let cur_pid: i32 = fs::read_to_string(temp.path().join("services.pid"))?
            .trim()
            .parse()?;
        // SAFETY: terminating our own test veyra-services child to exercise supervisor respawn.
        unsafe { libc::kill(cur_pid, libc::SIGKILL) };
        let expected_starts = crash_i + 1;
        wait_until(
            || {
                fs::read_to_string(temp.path().join("services.pids"))
                    .map(|s| s.lines().count() >= expected_starts)
                    .unwrap_or(false)
            },
            Duration::from_secs(5),
            "services soak restart",
        )
        .await?;
    }

    // Verify org.veyra.Services1 recovered on D-Bus and serves valid JSON config.
    wait_for_bus_owner(&client, "org.veyra.Services1", Duration::from_secs(5)).await?;
    let svc_proxy = Proxy::new(
        &client,
        "org.veyra.Services1",
        "/org/veyra/Services1/Config",
        "org.veyra.Services1.Config",
    )
    .await?;
    let cfg_json: String = svc_proxy.call("GetConfigJson", &()).await?;
    assert!(
        cfg_json.contains("\"schema_version\""),
        "expected valid config JSON after recovery, got {cfg_json}"
    );

    // Compositor PID never changed throughout all 5 crashes.
    assert_eq!(
        fs::read_to_string(temp.path().join("compositor.pid"))?
            .trim()
            .parse::<i32>()?,
        comp_pid
    );

    // Stop compositor cleanly -> reverse teardown finishes cleanly with expected counts.
    unsafe { libc::kill(comp_pid, libc::SIGTERM) };
    let outcome = tokio::time::timeout(Duration::from_secs(8), session_task).await???;
    assert_eq!(outcome.shell_restarts, 3);
    assert_eq!(outcome.services_restarts, 2);
    Ok(())
}
