//! End-to-end integration tests for `veyra-portal` (`xdg-desktop-portal-veyra`):
//! 1. Direct `Settings` mirror + live `ConfigChanged` -> `SettingChanged` via real `veyra-services`.
//! 2. Real host `/usr/lib/xdg-desktop-portal` frontend round-trip calling `org.freedesktop.portal.Settings`.
//! 3. `Screenshot` consent denial, `Request::Close()` cancellation, compositor lock block, and capture.
//! 4. `ScreenCast` `app_id` ownership enforcement and `Session::Close()` stream revocation.
//! 5. `FileChooser` UTF-8 Chinese `file://` URI encoding and `Request::Close()` cancellation.
//! 6. `GlobalShortcuts` rejects reserved lock trigger (`Super+L`) and revokes on `Session::Close()`.

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, pipe},
    os::{fd::IntoRawFd, unix::fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::{io::AsyncWriteExt, net::UnixListener, sync::watch, time::sleep};
use zbus::{
    Proxy,
    zvariant::{OwnedObjectPath, OwnedValue},
};

use veyra_portal::{
    PORTAL_BUS_NAME, PORTAL_OBJECT_PATH, RESPONSE_CANCELLED, RESPONSE_OTHER, RESPONSE_SUCCESS,
    backends::{
        BackendError, BoxFuture, CaptureBackend, ConsentDecision, ConsentProvider, ConsentRequest,
        FileChooserBackend, FileChooserRequest, ScreenCastProvider, ScreenCastStream,
    },
    portal::{PortalRuntime, register_portal_server},
    request::CancelToken,
    session::ScreenCastSessionState,
    settings_sync::{SettingsStore, spawn_services_settings_sync},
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

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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
    panic!("veyra-services binary not found; build veyra-services first");
}

fn spawn_with_ready_fd(mut cmd: Command) -> anyhow::Result<ChildGuard> {
    let (mut reader, writer) = pipe()?;
    let raw_fd = writer.into_raw_fd();

    // SAFETY: Inherit write end on FD 3 using only async-signal-safe dup2/fcntl.
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(move || {
            if raw_fd == 3 {
                if libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
            } else if libc::dup2(raw_fd, 3) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    cmd.arg("--ready-fd").arg("3");
    let child = cmd.spawn()?;
    // SAFETY: `raw_fd` belongs to this test until closed here after child spawn.
    unsafe { libc::close(raw_fd) };

    let mut buf = String::new();
    reader.read_to_string(&mut buf)?;
    if buf.trim().is_empty() {
        anyhow::bail!("child closed ready-fd without payload");
    }
    Ok(ChildGuard(child))
}

struct MockConsent {
    decision: ConsentDecision,
    delay: Duration,
}

impl ConsentProvider for MockConsent {
    fn authorize<'a>(
        &'a self,
        _req: ConsentRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, ConsentDecision> {
        Box::pin(async move {
            if !self.delay.is_zero() {
                tokio::select! {
                    _ = cancel.cancelled() => return ConsentDecision::Cancelled,
                    _ = sleep(self.delay) => {}
                }
            }
            if cancel.is_cancelled() {
                ConsentDecision::Cancelled
            } else {
                self.decision
            }
        })
    }
}

struct MockCapture {
    out_dir: PathBuf,
    files_written: Arc<AtomicBool>,
}

impl CaptureBackend for MockCapture {
    fn capture_screenshot<'a>(
        &'a self,
        _app_id: &'a str,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<PathBuf, BackendError>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            fs::create_dir_all(&self.out_dir).map_err(|e| BackendError::Failed(e.to_string()))?;
            let path = self.out_dir.join("shot.png");
            fs::write(&path, b"PNGDATA").map_err(|e| BackendError::Failed(e.to_string()))?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
                .map_err(|e| BackendError::Failed(e.to_string()))?;
            self.files_written.store(true, Ordering::Relaxed);
            Ok(path)
        })
    }

    fn pick_color<'a>(
        &'a self,
        _app_id: &'a str,
        _cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<(f64, f64, f64), BackendError>> {
        Box::pin(async move { Ok((0.25, 0.5, 0.75)) })
    }
}

struct MockScreenCast {
    revoked: Arc<AtomicBool>,
}

impl ScreenCastProvider for MockScreenCast {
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
            Ok(vec![ScreenCastStream {
                node_id: 42,
                source_type: 1,
                size: Some((1920, 1080)),
            }])
        })
    }

    fn revoke_session(&self, _session_id: &str) {
        self.revoked.store(true, Ordering::Relaxed);
    }
}

struct MockFileChooser {
    result_path: PathBuf,
    delay: Duration,
}

impl FileChooserBackend for MockFileChooser {
    fn choose<'a>(
        &'a self,
        _req: FileChooserRequest,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Vec<PathBuf>, BackendError>> {
        Box::pin(async move {
            if !self.delay.is_zero() {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(BackendError::Cancelled),
                    _ = sleep(self.delay) => {}
                }
            }
            Ok(vec![self.result_path.clone()])
        })
    }
}

mod stream_compat {
    use std::{
        future::Future,
        pin::Pin,
        task::{Context, Poll},
    };
    use zbus::proxy::SignalStream;

    pub fn next_msg<'a, 'b>(stream: &'a mut SignalStream<'b>) -> NextMsg<'a, 'b> {
        NextMsg(stream)
    }

    pub struct NextMsg<'a, 'b>(&'a mut SignalStream<'b>);

    impl Future for NextMsg<'_, '_> {
        type Output = Option<zbus::Message>;

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            use zbus::export::futures_core::Stream;
            Pin::new(&mut *self.0).poll_next(cx)
        }
    }
}

#[tokio::test]
async fn settings_portal_mirrors_veyra_services_and_emits_setting_changed() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let cfg_path = temp.path().join("veyra/config.toml");

    let mut srv_cmd = Command::new(real_veyra_services_bin());
    srv_cmd
        .arg("--config")
        .arg(&cfg_path)
        .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address);
    let _srv = spawn_with_ready_fd(srv_cmd)?;

    let portal_conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let runtime = PortalRuntime {
        settings: SettingsStore::default(),
        ..Default::default()
    };
    register_portal_server(&portal_conn, runtime.clone(), true).await?;
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let sync_handle = spawn_services_settings_sync(
        portal_conn.clone(),
        runtime.settings.clone(),
        Some(daemon.address.clone()),
        shutdown_rx,
    );

    let client_conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let settings_proxy = Proxy::new(
        &client_conn,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.Settings",
    )
    .await?;
    let mut changed_stream = settings_proxy.receive_signal("SettingChanged").await?;

    // Wait briefly until initial sync loads color-scheme=1 from veyra-services
    let all: HashMap<String, HashMap<String, OwnedValue>> = settings_proxy
        .call("ReadAll", &(vec!["org.freedesktop.*"]))
        .await?;
    let cs = all
        .get("org.freedesktop.appearance")
        .and_then(|m| m.get("color-scheme"))
        .expect("color-scheme");
    assert_eq!(u32::try_from(cs.clone())?, 1);

    let svc_proxy = Proxy::new(
        &client_conn,
        "org.veyra.Services1",
        "/org/veyra/Services1/Config",
        "org.veyra.Services1.Config",
    )
    .await?;
    let _: String = svc_proxy
        .call("SetValue", &("appearance.color_scheme", "\"light\""))
        .await?;

    let mut saw_light = false;
    for _ in 0..8 {
        if let Ok(Some(msg)) = tokio::time::timeout(
            Duration::from_secs(2),
            stream_compat::next_msg(&mut changed_stream),
        )
        .await
            && let Ok((ns, key, val)) = msg.body().deserialize::<(String, String, OwnedValue)>()
            && ns == "org.freedesktop.appearance"
            && key == "color-scheme"
            && u32::try_from(val).ok() == Some(2)
        {
            saw_light = true;
            break;
        }
    }
    assert!(saw_light, "expected SettingChanged(color-scheme=2)");

    let read_val: OwnedValue = settings_proxy
        .call("Read", &("org.freedesktop.appearance", "color-scheme"))
        .await?;
    assert_eq!(u32::try_from(read_val)?, 2);

    let _ = shutdown_tx.send(true);
    let _ = sync_handle.await;
    Ok(())
}

#[tokio::test]
async fn real_xdg_desktop_portal_frontend_roundtrip_with_veyra_backend() -> anyhow::Result<()> {
    let xdp_bin = Path::new("/usr/lib/xdg-desktop-portal");
    if !xdp_bin.is_file() {
        anyhow::bail!("/usr/lib/xdg-desktop-portal is required for frontend verification");
    }

    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let cfg_path = temp.path().join("cfg/veyra/config.toml");

    // Prepare XDG_DESKTOP_PORTAL_DIR and portals.conf for Veyra
    let portal_dir = temp.path().join("portals");
    fs::create_dir_all(&portal_dir)?;
    fs::write(
        portal_dir.join("veyra.portal"),
        "[portal]\nDBusName=org.freedesktop.impl.portal.desktop.veyra\nInterfaces=org.freedesktop.impl.portal.Settings;org.freedesktop.impl.portal.Screenshot;org.freedesktop.impl.portal.ScreenCast;org.freedesktop.impl.portal.FileChooser;org.freedesktop.impl.portal.GlobalShortcuts;org.freedesktop.impl.portal.Access;\nUseIn=Veyra\n",
    )?;
    let xdp_cfg_dir = temp.path().join("cfg/xdg-desktop-portal");
    fs::create_dir_all(&xdp_cfg_dir)?;
    fs::write(
        xdp_cfg_dir.join("veyra-portals.conf"),
        "[preferred]\ndefault=veyra\norg.freedesktop.impl.portal.Settings=veyra\n",
    )?;
    let runtime_dir = temp.path().join("runtime");
    fs::create_dir_all(&runtime_dir)?;
    fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700))?;

    // 1. Start real veyra-services
    let mut srv_cmd = Command::new(real_veyra_services_bin());
    srv_cmd
        .arg("--config")
        .arg(&cfg_path)
        .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address);
    let _srv = spawn_with_ready_fd(srv_cmd)?;

    // 2. Start real xdg-desktop-portal-veyra backend
    let portal_bin = env!("CARGO_BIN_EXE_xdg-desktop-portal-veyra");
    let mut backend_cmd = Command::new(portal_bin);
    backend_cmd
        .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address)
        .env("XDG_RUNTIME_DIR", &runtime_dir);
    let _backend = spawn_with_ready_fd(backend_cmd)?;

    // 3. Start real host /usr/lib/xdg-desktop-portal frontend
    let mut xdp_cmd = Command::new(xdp_bin);
    xdp_cmd
        .env("DBUS_SESSION_BUS_ADDRESS", &daemon.address)
        .env("XDG_DESKTOP_PORTAL_DIR", &portal_dir)
        .env("XDG_CONFIG_HOME", temp.path().join("cfg"))
        .env("XDG_RUNTIME_DIR", &runtime_dir)
        .env("XDG_CURRENT_DESKTOP", "Veyra")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let _xdp = ChildGuard(xdp_cmd.spawn()?);

    // Wait for org.freedesktop.portal.Desktop to appear on the private bus
    let client_conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let fdo = zbus::fdo::DBusProxy::new(&client_conn).await?;
    let start = tokio::time::Instant::now();
    loop {
        if fdo
            .name_has_owner("org.freedesktop.portal.Desktop".try_into()?)
            .await
            .unwrap_or(false)
        {
            break;
        }
        if start.elapsed() > Duration::from_secs(5) {
            anyhow::bail!("xdg-desktop-portal did not claim org.freedesktop.portal.Desktop");
        }
        sleep(Duration::from_millis(40)).await;
    }

    let frontend = Proxy::new(
        &client_conn,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await?;
    let mut frontend_changed = frontend.receive_signal("SettingChanged").await?;

    let initial: OwnedValue = frontend
        .call("ReadOne", &("org.freedesktop.appearance", "color-scheme"))
        .await?;
    assert_eq!(u32::try_from(initial)?, 1);

    let svc = Proxy::new(
        &client_conn,
        "org.veyra.Services1",
        "/org/veyra/Services1/Config",
        "org.veyra.Services1.Config",
    )
    .await?;
    let _: String = svc
        .call("SetValue", &("appearance.color_scheme", "\"light\""))
        .await?;

    let mut saw_frontend_light = false;
    for _ in 0..8 {
        if let Ok(Some(msg)) = tokio::time::timeout(
            Duration::from_secs(2),
            stream_compat::next_msg(&mut frontend_changed),
        )
        .await
            && let Ok((ns, key, val)) = msg.body().deserialize::<(String, String, OwnedValue)>()
            && ns == "org.freedesktop.appearance"
            && key == "color-scheme"
            && u32::try_from(val).ok() == Some(2)
        {
            saw_frontend_light = true;
            break;
        }
    }
    assert!(
        saw_frontend_light,
        "expected public org.freedesktop.portal.Settings::SettingChanged=2"
    );

    let updated: OwnedValue = frontend
        .call("ReadOne", &("org.freedesktop.appearance", "color-scheme"))
        .await?;
    assert_eq!(u32::try_from(updated)?, 2);
    Ok(())
}

#[tokio::test]
async fn screenshot_consent_denial_cancellation_and_lock_screen_block() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;

    // Case A: Consent denied -> RESPONSE_CANCELLED, zero files written
    let files_written = Arc::new(AtomicBool::new(false));
    let conn_a = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn_a,
        PortalRuntime {
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Denied,
                delay: Duration::ZERO,
            }),
            capture: Arc::new(MockCapture {
                out_dir: temp.path().join("shots_a"),
                files_written: Arc::clone(&files_written),
            }),
            ..Default::default()
        },
        true,
    )
    .await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.Screenshot",
    )
    .await?;

    let handle_a: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/a/1".try_into()?;
    let (resp_a, _): (u32, HashMap<String, OwnedValue>) = proxy
        .call(
            "Screenshot",
            &(
                handle_a,
                "org.example.App",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(resp_a, RESPONSE_CANCELLED);
    assert!(!files_written.load(Ordering::Relaxed));
    drop(conn_a);

    // Case B: Slow consent cancelled by Request::Close() -> RESPONSE_CANCELLED immediately
    let conn_b = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn_b,
        PortalRuntime {
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Allowed,
                delay: Duration::from_secs(5),
            }),
            capture: Arc::new(MockCapture {
                out_dir: temp.path().join("shots_b"),
                files_written: Arc::clone(&files_written),
            }),
            ..Default::default()
        },
        true,
    )
    .await?;

    let handle_b: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/b/1".try_into()?;
    let proxy_b = proxy.clone();
    let handle_b_clone = handle_b.clone();
    let call_task = tokio::spawn(async move {
        proxy_b
            .call::<_, _, (u32, HashMap<String, OwnedValue>)>(
                "Screenshot",
                &(
                    handle_b_clone,
                    "org.example.App",
                    "",
                    HashMap::<String, OwnedValue>::new(),
                ),
            )
            .await
    });

    sleep(Duration::from_millis(80)).await;
    let req_proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        handle_b.as_str(),
        "org.freedesktop.impl.portal.Request",
    )
    .await?;
    let _: () = req_proxy.call("Close", &()).await?;
    let (resp_b, _) = tokio::time::timeout(Duration::from_secs(2), call_task).await???;
    assert_eq!(resp_b, RESPONSE_CANCELLED);
    assert!(!files_written.load(Ordering::Relaxed));
    drop(conn_b);

    // Case C: Locked compositor blocks Screenshot fail-closed; Unlocked + Allowed succeeds with 0600 PNG
    let lock_flag = Arc::new(AtomicBool::new(true));
    let ipc_sock = temp.path().join("compositor.sock");
    let listener = UnixListener::bind(&ipc_sock)?;
    let lock_flag_srv = Arc::clone(&lock_flag);
    tokio::spawn(async move {
        use tokio::io::{AsyncBufReadExt, BufReader};
        while let Ok((stream, _)) = listener.accept().await {
            let flag = Arc::clone(&lock_flag_srv);
            tokio::spawn(async move {
                let (r, mut w) = stream.into_split();
                let mut reader = BufReader::new(r);
                let mut req = String::new();
                while let Ok(n) = reader.read_line(&mut req).await {
                    if n == 0 {
                        break;
                    }
                    let locked = flag.load(Ordering::Relaxed);
                    let msg = format!("{{\"version\":1,\"type\":\"state\",\"locked\":{locked}}}\n");
                    if w.write_all(msg.as_bytes()).await.is_err() {
                        break;
                    }
                    req.clear();
                }
            });
        }
    });

    let conn_c = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn_c,
        PortalRuntime {
            ipc_socket: Some(ipc_sock),
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Allowed,
                delay: Duration::ZERO,
            }),
            capture: Arc::new(MockCapture {
                out_dir: temp.path().join("shots_c"),
                files_written: Arc::clone(&files_written),
            }),
            ..Default::default()
        },
        true,
    )
    .await?;

    let handle_c1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/c/1".try_into()?;
    let (resp_locked, _): (u32, HashMap<String, OwnedValue>) = proxy
        .call(
            "Screenshot",
            &(
                handle_c1,
                "org.example.App",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(resp_locked, RESPONSE_OTHER);
    assert!(!files_written.load(Ordering::Relaxed));

    lock_flag.store(false, Ordering::Relaxed);
    let handle_c2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/c/2".try_into()?;
    let (resp_ok, results): (u32, HashMap<String, OwnedValue>) = proxy
        .call(
            "Screenshot",
            &(
                handle_c2,
                "org.example.App",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(resp_ok, RESPONSE_SUCCESS);
    let uri = String::try_from(results.get("uri").expect("uri").clone())?;
    let shot_path = uri.strip_prefix("file://").expect("file://");
    let meta = fs::metadata(shot_path)?;
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    Ok(())
}

#[tokio::test]
async fn screencast_session_ownership_and_close_revocation() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let revoked = Arc::new(AtomicBool::new(false));

    let conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn,
        PortalRuntime {
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Allowed,
                delay: Duration::ZERO,
            }),
            screencast: Arc::new(MockScreenCast {
                revoked: Arc::clone(&revoked),
            }),
            ..Default::default()
        },
        true,
    )
    .await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let sc = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.ScreenCast",
    )
    .await?;

    let session_handle: OwnedObjectPath =
        "/org/freedesktop/portal/desktop/session/sc/1".try_into()?;
    let h1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc/1".try_into()?;
    let (r1, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "CreateSession",
            &(
                h1,
                &session_handle,
                "org.example.Recorder",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r1, RESPONSE_SUCCESS);

    // Mismatched app_id must be rejected
    let h2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc/2".try_into()?;
    let (r_bad, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "SelectSources",
            &(
                h2,
                &session_handle,
                "org.evil.Spy",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_bad, RESPONSE_OTHER);

    // Owner selects and starts stream
    let h3: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc/3".try_into()?;
    let (r_sel, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "SelectSources",
            &(
                h3,
                &session_handle,
                "org.example.Recorder",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_sel, RESPONSE_SUCCESS);

    let h4: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc/4".try_into()?;
    let (r_start, res_start): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "Start",
            &(
                h4,
                &session_handle,
                "org.example.Recorder",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_start, RESPONSE_SUCCESS);
    assert!(res_start.contains_key("streams"));

    // Session::Close() emits Closed and revokes stream
    let sess_proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        session_handle.as_str(),
        "org.freedesktop.impl.portal.Session",
    )
    .await?;
    let mut closed_stream = sess_proxy.receive_signal("Closed").await?;
    let _: () = sess_proxy.call("Close", &()).await?;
    let sig = tokio::time::timeout(
        Duration::from_secs(2),
        stream_compat::next_msg(&mut closed_stream),
    )
    .await?;
    assert!(sig.is_some());
    assert!(revoked.load(Ordering::Relaxed));

    // Reusing closed session must fail
    let h5: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc/5".try_into()?;
    let (r_after_close, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "Start",
            &(
                h5,
                &session_handle,
                "org.example.Recorder",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_after_close, RESPONSE_OTHER);
    Ok(())
}

#[tokio::test]
async fn file_chooser_chinese_uri_encoding_and_cancellation() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let chinese_path = temp.path().join("测试 文档.txt");

    let conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn,
        PortalRuntime {
            file_chooser: Arc::new(MockFileChooser {
                result_path: chinese_path.clone(),
                delay: Duration::ZERO,
            }),
            ..Default::default()
        },
        true,
    )
    .await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let fc = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.FileChooser",
    )
    .await?;

    let h1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/fc/1".try_into()?;
    let (resp, results): (u32, HashMap<String, OwnedValue>) = fc
        .call(
            "OpenFile",
            &(
                h1,
                "org.example.Editor",
                "",
                "Open",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(resp, RESPONSE_SUCCESS);
    let uris = Vec::<String>::try_from(results.get("uris").expect("uris").clone())?;
    assert!(uris[0].ends_with("/%E6%B5%8B%E8%AF%95%20%E6%96%87%E6%A1%A3.txt"));

    // Slow chooser cancelled via Request::Close()
    let conn2 = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn2,
        PortalRuntime {
            file_chooser: Arc::new(MockFileChooser {
                result_path: chinese_path,
                delay: Duration::from_secs(5),
            }),
            ..Default::default()
        },
        true,
    )
    .await?;

    let h2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/fc/2".try_into()?;
    let fc2 = fc.clone();
    let h2_clone = h2.clone();
    let task = tokio::spawn(async move {
        fc2.call::<_, _, (u32, HashMap<String, OwnedValue>)>(
            "OpenFile",
            &(
                h2_clone,
                "org.example.Editor",
                "",
                "Open",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await
    });
    sleep(Duration::from_millis(80)).await;
    let req_proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        h2.as_str(),
        "org.freedesktop.impl.portal.Request",
    )
    .await?;
    let _: () = req_proxy.call("Close", &()).await?;
    let (resp_cancel, _) = tokio::time::timeout(Duration::from_secs(2), task).await???;
    assert_eq!(resp_cancel, RESPONSE_CANCELLED);
    Ok(())
}

#[tokio::test]
async fn global_shortcuts_rejects_lock_trigger_and_revokes_on_session_close() -> anyhow::Result<()>
{
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(&conn, PortalRuntime::default(), true).await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let gs = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.GlobalShortcuts",
    )
    .await?;

    let session_handle: OwnedObjectPath =
        "/org/freedesktop/portal/desktop/session/gs/1".try_into()?;
    let h1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/gs/1".try_into()?;
    let (r_cs, _): (u32, HashMap<String, OwnedValue>) = gs
        .call(
            "CreateSession",
            &(
                h1,
                &session_handle,
                "org.example.Voice",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_cs, RESPONSE_SUCCESS);

    // Binding reserved compositor lock shortcut Super+L must be rejected
    let mut bad_meta = HashMap::<String, OwnedValue>::new();
    bad_meta.insert(
        "preferred_trigger".to_string(),
        OwnedValue::from(zbus::zvariant::Str::from("Super+L")),
    );
    let bad_shortcuts = vec![("steal-lock".to_string(), bad_meta)];
    let h2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/gs/2".try_into()?;
    let (r_bad, _): (u32, HashMap<String, OwnedValue>) = gs
        .call(
            "BindShortcuts",
            &(
                h2,
                &session_handle,
                bad_shortcuts,
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_bad, RESPONSE_OTHER);

    // Safe shortcut succeeds
    let mut good_meta = HashMap::<String, OwnedValue>::new();
    good_meta.insert(
        "preferred_trigger".to_string(),
        OwnedValue::from(zbus::zvariant::Str::from("Super+Shift+M")),
    );
    good_meta.insert(
        "description".to_string(),
        OwnedValue::from(zbus::zvariant::Str::from("Toggle microphone")),
    );
    let good_shortcuts = vec![("toggle-mic".to_string(), good_meta)];
    let h3: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/gs/3".try_into()?;
    let (r_good, _): (u32, HashMap<String, OwnedValue>) = gs
        .call(
            "BindShortcuts",
            &(
                h3,
                &session_handle,
                good_shortcuts,
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r_good, RESPONSE_SUCCESS);

    let h4: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/gs/4".try_into()?;
    let (r_list, _): (u32, HashMap<String, OwnedValue>) =
        gs.call("ListShortcuts", &(h4, &session_handle)).await?;
    assert_eq!(r_list, RESPONSE_SUCCESS);

    // Close session -> ListShortcuts fails
    let sess_proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        session_handle.as_str(),
        "org.freedesktop.impl.portal.Session",
    )
    .await?;
    let _: () = sess_proxy.call("Close", &()).await?;

    let h5: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/gs/5".try_into()?;
    let (r_after, _): (u32, HashMap<String, OwnedValue>) =
        gs.call("ListShortcuts", &(h5, &session_handle)).await?;
    assert_eq!(r_after, RESPONSE_OTHER);
    Ok(())
}

#[tokio::test]
async fn screencast_command_provider_starts_stream_and_revokes_child_on_session_close()
-> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    use veyra_portal::backends::CommandScreenCastProvider;

    let temp = tempfile::tempdir()?;
    let pid_file = temp.path().join("helper.pid");
    let helper_script = temp.path().join("mock-screencast-helper.sh");
    fs::write(
        &helper_script,
        format!(
            "#!/usr/bin/env bash\n\
             set -euo pipefail\n\
             echo \"$$\" > {}\n\
             printf '{{\"node_id\":77,\"width\":1920,\"height\":1080,\"source_type\":1}}\\n'\n\
             trap 'exit 0' TERM INT\n\
             while true; do sleep 0.05; done\n",
            pid_file.display()
        ),
    )?;
    fs::set_permissions(&helper_script, fs::Permissions::from_mode(0o755))?;

    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn,
        PortalRuntime {
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Allowed,
                delay: Duration::ZERO,
            }),
            screencast: Arc::new(CommandScreenCastProvider::new(Some(helper_script))),
            ..Default::default()
        },
        true,
    )
    .await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let sc = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.ScreenCast",
    )
    .await?;

    let session_handle: OwnedObjectPath =
        "/org/freedesktop/portal/desktop/session/sc_cmd/1".try_into()?;
    let h1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_cmd/1".try_into()?;
    let (r1, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "CreateSession",
            &(
                h1,
                &session_handle,
                "org.example.Streamer",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r1, RESPONSE_SUCCESS);

    let h2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_cmd/2".try_into()?;
    let (r2, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "SelectSources",
            &(
                h2,
                &session_handle,
                "org.example.Streamer",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r2, RESPONSE_SUCCESS);

    let h3: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_cmd/3".try_into()?;
    let (r3, results): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "Start",
            &(
                h3,
                &session_handle,
                "org.example.Streamer",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(r3, RESPONSE_SUCCESS);
    let streams_val = results
        .get("streams")
        .expect("Start must return PipeWire streams array");
    let debug_streams = format!("{streams_val:?}");
    assert!(
        debug_streams.contains("77"),
        "expected stream node_id 77 in {debug_streams}"
    );

    let helper_pid: u32 = fs::read_to_string(&pid_file)?.trim().parse()?;
    assert!(Path::new(&format!("/proc/{helper_pid}")).exists());

    // Close session -> revokes and terminates child helper cleanly within 2s.
    let sess_proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        session_handle.as_str(),
        "org.freedesktop.impl.portal.Session",
    )
    .await?;
    let _: () = sess_proxy.call("Close", &()).await?;

    let mut terminated = false;
    for _ in 0..40 {
        let proc_dir = format!("/proc/{helper_pid}");
        let is_zombie = fs::read_to_string(format!("{proc_dir}/stat"))
            .map(|s| s.contains(") Z "))
            .unwrap_or(true);
        if !Path::new(&proc_dir).exists() || is_zombie {
            terminated = true;
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        terminated,
        "screencast helper pid {helper_pid} should terminate on Session.Close()"
    );
    Ok(())
}

#[tokio::test]
async fn screencast_command_provider_cancels_and_fails_closed_on_helper_error() -> anyhow::Result<()>
{
    use std::os::unix::fs::PermissionsExt;
    use veyra_portal::backends::CommandScreenCastProvider;

    let temp = tempfile::tempdir()?;
    let slow_pid_file = temp.path().join("slow.pid");
    let slow_script = temp.path().join("slow-helper.sh");
    fs::write(
        &slow_script,
        format!(
            "#!/usr/bin/env bash\n\
             echo \"$$\" > {}\n\
             trap 'exit 0' TERM INT\n\
             while true; do sleep 0.05; done\n",
            slow_pid_file.display()
        ),
    )?;
    fs::set_permissions(&slow_script, fs::Permissions::from_mode(0o755))?;

    let fail_script = temp.path().join("fail-helper.sh");
    fs::write(
        &fail_script,
        "#!/usr/bin/env bash\necho 'session locked' >&2\nexit 2\n",
    )?;
    fs::set_permissions(&fail_script, fs::Permissions::from_mode(0o755))?;

    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let conn_slow = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn_slow,
        PortalRuntime {
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Allowed,
                delay: Duration::ZERO,
            }),
            screencast: Arc::new(CommandScreenCastProvider::new(Some(slow_script))),
            ..Default::default()
        },
        true,
    )
    .await?;

    let client = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let sc = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        "org.freedesktop.impl.portal.ScreenCast",
    )
    .await?;

    let session_a: OwnedObjectPath =
        "/org/freedesktop/portal/desktop/session/sc_cancel/1".try_into()?;
    let ha1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_cancel/1".try_into()?;
    let (ra1, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "CreateSession",
            &(
                ha1,
                &session_a,
                "org.example.App",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(ra1, RESPONSE_SUCCESS);

    let ha2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_cancel/2".try_into()?;
    let (ra2, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "SelectSources",
            &(
                ha2,
                &session_a,
                "org.example.App",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(ra2, RESPONSE_SUCCESS);

    let ha3: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_cancel/3".try_into()?;
    let sc_clone = sc.clone();
    let sess_clone = session_a.clone();
    let ha3_clone = ha3.clone();
    let start_task = tokio::spawn(async move {
        sc_clone
            .call::<_, _, (u32, HashMap<String, OwnedValue>)>(
                "Start",
                &(
                    ha3_clone,
                    &sess_clone,
                    "org.example.App",
                    "",
                    HashMap::<String, OwnedValue>::new(),
                ),
            )
            .await
    });

    sleep(Duration::from_millis(80)).await;
    let req_proxy = Proxy::new(
        &client,
        PORTAL_BUS_NAME,
        ha3.as_str(),
        "org.freedesktop.impl.portal.Request",
    )
    .await?;
    let _: () = req_proxy.call("Close", &()).await?;

    let (resp_cancel, _) = start_task.await??;
    assert_eq!(resp_cancel, RESPONSE_CANCELLED);

    if let Ok(raw_pid) = fs::read_to_string(&slow_pid_file)
        && let Ok(pid) = raw_pid.trim().parse::<u32>()
    {
        let mut gone = false;
        for _ in 0..30 {
            if !Path::new(&format!("/proc/{pid}")).exists() {
                gone = true;
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
        assert!(gone, "cancelled slow helper pid {pid} must exit");
    }
    drop(conn_slow);

    // Non-zero exit helper must fail closed with RESPONSE_OTHER.
    let conn_fail = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    register_portal_server(
        &conn_fail,
        PortalRuntime {
            consent: Arc::new(MockConsent {
                decision: ConsentDecision::Allowed,
                delay: Duration::ZERO,
            }),
            screencast: Arc::new(CommandScreenCastProvider::new(Some(fail_script))),
            ..Default::default()
        },
        true,
    )
    .await?;

    let session_b: OwnedObjectPath =
        "/org/freedesktop/portal/desktop/session/sc_fail/1".try_into()?;
    let hb1: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_fail/1".try_into()?;
    let (rb1, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "CreateSession",
            &(
                hb1,
                &session_b,
                "org.example.App",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(rb1, RESPONSE_SUCCESS);

    let hb2: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_fail/2".try_into()?;
    let (rb2, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "SelectSources",
            &(
                hb2,
                &session_b,
                "org.example.App",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(rb2, RESPONSE_SUCCESS);

    let hb3: OwnedObjectPath = "/org/freedesktop/portal/desktop/request/sc_fail/3".try_into()?;
    let (rb3, _): (u32, HashMap<String, OwnedValue>) = sc
        .call(
            "Start",
            &(
                hb3,
                &session_b,
                "org.example.App",
                "",
                HashMap::<String, OwnedValue>::new(),
            ),
        )
        .await?;
    assert_eq!(rb3, RESPONSE_OTHER);
    Ok(())
}
