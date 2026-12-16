//! Integration tests for `veyra-services`:
//! 1. Config file-watch hot reload -> mock compositor IPC push + invalid TOML rollback.
//! 2. Compositor socket deferred state + automatic reconnect + sync.
//! 3. `org.veyra.Services1` D-Bus round-trip and `ConfigChanged` signal on private bus.

use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};

use serde_json::json;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader as AsyncBufReader},
    net::UnixListener,
    sync::Mutex,
    time::sleep,
};
use veyra_services::{compositor_bridge, config::VeyraConfig, dbus, state::ServiceState, watcher};

struct MockCompositorStats {
    received_commands: Mutex<Vec<serde_json::Value>>,
    scale: Mutex<f64>,
    mode: Mutex<String>,
    outer_gap: Mutex<i32>,
    corner_radius: Mutex<f32>,
}

fn mock_state_line(scale: f64, mode: &str, outer_gap: i32, corner_radius: f32) -> String {
    let strategy = if (scale - 1.5).abs() < 1e-4 && mode == "auto" {
        "Supersample(3)"
    } else if (scale - 2.0).abs() < 1e-4 {
        "NativeInteger"
    } else {
        "NativeFractional"
    };
    let fallback: serde_json::Value = if (scale - 1.25).abs() < 1e-4 && mode == "auto" {
        json!("exact ratio R=5 exceeds budget")
    } else {
        serde_json::Value::Null
    };
    json!({
        "version": 1,
        "type": "state",
        "outputs": [{
            "name": "HDMI-A-3",
            "active": true,
            "physical_w": 3840,
            "physical_h": 2160,
            "logical_w": (3840.0 / scale).round() as i32,
            "logical_h": (2160.0 / scale).round() as i32,
            "requested_scale": scale,
            "requested_mode": mode,
            "effective_strategy": strategy,
            "preferred_client_scale": scale,
            "preferred_buffer_scale": scale.ceil() as i32,
            "estimated_target_bytes": if strategy.starts_with("Supersample") { 132_710_400_u64 } else { 0_u64 },
            "fallback_reason": fallback,
        }],
        "flow": {
            "outer_gap": outer_gap,
            "column_gap": 12,
            "row_gap": 12,
            "corner_radius": corner_radius,
            "blur_enabled": true,
            "blur_ignore_alpha": 0.45,
        },
        "keyboard": {
            "layouts": ["English (US)"],
            "active_layout": 0,
            "caps_lock": false,
            "num_lock": false,
        },
        "input": {
            "natural_scroll": false,
            "pointer_accel": 0.0,
            "ime_popup_count": 0,
        }
    })
    .to_string()
}

fn spawn_mock_compositor(listener: UnixListener, stats: Arc<MockCompositorStats>) {
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let stats_conn = Arc::clone(&stats);
            tokio::spawn(async move {
                let (read_half, mut write_half) = stream.into_split();
                let initial = {
                    let s = *stats_conn.scale.lock().await;
                    let m = stats_conn.mode.lock().await.clone();
                    let g = *stats_conn.outer_gap.lock().await;
                    let r = *stats_conn.corner_radius.lock().await;
                    mock_state_line(s, &m, g, r)
                };
                if write_half
                    .write_all(format!("{initial}\n").as_bytes())
                    .await
                    .is_err()
                {
                    return;
                }

                let mut reader = AsyncBufReader::new(read_half);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                        let cmd = val
                            .get("cmd")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        stats_conn.received_commands.lock().await.push(val.clone());

                        match cmd.as_str() {
                            "set_output_policy" => {
                                if let Some(sc) = val.get("scale").and_then(|v| v.as_f64()) {
                                    *stats_conn.scale.lock().await = sc;
                                }
                                if let Some(md) = val.get("prism_mode").and_then(|v| v.as_str()) {
                                    *stats_conn.mode.lock().await = md.to_string();
                                }
                                let _ = write_half
                                    .write_all(b"{\"version\":1,\"type\":\"reply\",\"ok\":true}\n")
                                    .await;
                            }
                            "set_flow_config" => {
                                if let Some(g) = val.get("outer_gap").and_then(|v| v.as_i64()) {
                                    *stats_conn.outer_gap.lock().await = g as i32;
                                }
                                if let Some(r) = val.get("corner_radius").and_then(|v| v.as_f64()) {
                                    *stats_conn.corner_radius.lock().await = r as f32;
                                }
                                let _ = write_half
                                    .write_all(b"{\"version\":1,\"type\":\"reply\",\"ok\":true}\n")
                                    .await;
                            }
                            "get_state" => {
                                let s = *stats_conn.scale.lock().await;
                                let m = stats_conn.mode.lock().await.clone();
                                let g = *stats_conn.outer_gap.lock().await;
                                let r = *stats_conn.corner_radius.lock().await;
                                let snap = mock_state_line(s, &m, g, r);
                                let _ = write_half
                                    .write_all(
                                        format!(
                                            "{snap}\n{{\"version\":1,\"type\":\"reply\",\"ok\":true}}\n"
                                        )
                                        .as_bytes(),
                                    )
                                    .await;
                            }
                            _ => {
                                let _ = write_half
                                    .write_all(b"{\"version\":1,\"type\":\"reply\",\"ok\":true}\n")
                                    .await;
                            }
                        }
                        let _ = write_half.flush().await;
                    }
                    line.clear();
                }
            });
        }
    });
}

#[tokio::test]
async fn config_file_watch_hot_reloads_and_pushes_to_mock_compositor() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join("veyra").join("config.toml");
    let sock_path = temp.path().join("veyra-ipc.sock");

    let stats = Arc::new(MockCompositorStats {
        received_commands: Mutex::new(Vec::new()),
        scale: Mutex::new(1.0),
        mode: Mutex::new("auto".to_string()),
        outer_gap: Mutex::new(12),
        corner_radius: Mutex::new(12.0),
    });

    let listener = UnixListener::bind(&sock_path)?;
    spawn_mock_compositor(listener, Arc::clone(&stats));

    let state = ServiceState::load_or_create(config_path.clone())?;
    let watcher_handle = watcher::spawn_config_watcher(state.clone());
    let bridge_handle = compositor_bridge::spawn_compositor_bridge(state.clone(), Some(sock_path));

    // Wait for initial sync to finish.
    let mut connected = false;
    for _ in 0..40 {
        if state.effective_snapshot().await.compositor_connected {
            connected = true;
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(connected, "bridge should connect to mock compositor");

    // Simulate a user editing config.toml via atomic write-and-rename (e.g. vim/sed -i).
    let mut next = VeyraConfig::default();
    next.display.default_scale = 1.5;
    next.desktop.outer_gap = 20;
    next.appearance.corner_radius = 16.0;
    next.input.xkb_layout = "us,cn".to_string();
    let new_toml = next.to_toml_string()?;
    let tmp_edit = config_path.with_extension("edit.tmp");
    fs::write(&tmp_edit, &new_toml)?;
    fs::rename(&tmp_edit, &config_path)?;

    let mut synced = false;
    for _ in 0..40 {
        let snap = state.effective_snapshot().await;
        if snap
            .outputs
            .first()
            .is_some_and(|o| o.effective_strategy == "Supersample(3)")
            && snap.flow.as_ref().is_some_and(|f| f.outer_gap == 20)
        {
            synced = true;
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        synced,
        "external TOML edit should hot-reload and push to compositor"
    );

    // Verify invalid TOML preserves last-known-good applied_config and reports last_error.
    fs::write(&config_path, "this = [unterminated_toml\n")?;
    let mut saw_error = false;
    for _ in 0..40 {
        let guard = state.inner.read().await;
        if guard.effective.last_error.is_some() {
            assert_eq!(guard.applied_config.display.default_scale, 1.5);
            assert_eq!(guard.applied_config.desktop.outer_gap, 20);
            saw_error = true;
            break;
        }
        drop(guard);
        sleep(Duration::from_millis(50)).await;
    }
    assert!(
        saw_error,
        "invalid TOML should surface error without clobbering applied config"
    );

    watcher_handle.abort();
    bridge_handle.abort();
    Ok(())
}

#[tokio::test]
async fn compositor_reconnect_and_deferred_state_reporting() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let config_path = temp.path().join("config.toml");
    let sock_path = temp.path().join("delayed-ipc.sock");

    let mut cfg = VeyraConfig::default();
    cfg.display.default_scale = 2.0;
    cfg.save_atomic(&config_path)?;

    let state = ServiceState::load_or_create(config_path)?;
    let bridge_handle =
        compositor_bridge::spawn_compositor_bridge(state.clone(), Some(sock_path.clone()));

    sleep(Duration::from_millis(120)).await;
    let initial_eff = state.effective_snapshot().await;
    assert!(!initial_eff.compositor_connected);
    assert!(initial_eff.apply_status.starts_with("deferred"));

    let stats = Arc::new(MockCompositorStats {
        received_commands: Mutex::new(Vec::new()),
        scale: Mutex::new(1.0),
        mode: Mutex::new("auto".to_string()),
        outer_gap: Mutex::new(12),
        corner_radius: Mutex::new(12.0),
    });
    let listener = UnixListener::bind(&sock_path)?;
    spawn_mock_compositor(listener, Arc::clone(&stats));

    let mut reconnected = false;
    for _ in 0..40 {
        let snap = state.effective_snapshot().await;
        if snap.compositor_connected
            && snap
                .outputs
                .first()
                .is_some_and(|o| o.effective_strategy == "NativeInteger")
        {
            reconnected = true;
            break;
        }
        sleep(Duration::from_millis(75)).await;
    }
    assert!(
        reconnected,
        "bridge should reconnect once socket appears and apply scale 2.0 -> NativeInteger"
    );

    bridge_handle.abort();
    Ok(())
}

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

fn spawn_private_dbus_daemon(dir: &std::path::Path) -> anyhow::Result<PrivateDbusDaemon> {
    let sock = dir.join("dbus-session.sock");
    let conf = dir.join("session.conf");
    let conf_body = format!(
        "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\"\n\
         \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
         <busconfig>\n\
           <type>session</type>\n\
           <listen>unix:path={}</listen>\n\
           <standard_session_servicedirs />\n\
           <policy context=\"default\">\n\
             <allow send_destination=\"*\"/>\n\
             <allow eavesdrop=\"true\"/>\n\
             <allow own=\"*\"/>\n\
           </policy>\n\
         </busconfig>\n",
        sock.display()
    );
    fs::write(&conf, conf_body)?;

    let mut child = Command::new("dbus-daemon")
        .arg("--config-file")
        .arg(&conf)
        .arg("--nofork")
        .arg("--nopidfile")
        .arg("--print-address=1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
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

#[tokio::test]
async fn dbus_config_roundtrip_and_signal_on_private_bus() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let daemon = spawn_private_dbus_daemon(temp.path())?;
    let config_path = temp.path().join("veyra").join("config.toml");

    let server_conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;
    let client_conn = zbus::connection::Builder::address(daemon.address.as_str())?
        .build()
        .await?;

    let state = ServiceState::load_or_create(config_path.clone())?;
    let signal_handle = dbus::serve_on_connection(&server_conn, state.clone()).await?;
    let watcher_handle = watcher::spawn_config_watcher(state.clone());

    let proxy = zbus::Proxy::new(
        &client_conn,
        dbus::DBUS_BUS_NAME,
        dbus::DBUS_CONFIG_PATH,
        "org.veyra.Services1.Config",
    )
    .await?;

    let mut changed_stream = proxy.receive_signal("ConfigChanged").await?;

    let ver: u32 = proxy.call("GetSchemaVersion", &()).await?;
    assert_eq!(ver, 1);

    let set_reply: String = proxy
        .call("SetValue", &("appearance.color_scheme", "\"light\""))
        .await?;
    let reply_val: serde_json::Value = serde_json::from_str(&set_reply)?;
    assert_eq!(reply_val["ok"], json!(true));
    assert_eq!(
        reply_val["applied"]["appearance"]["color_scheme"],
        json!("light")
    );

    let on_disk = fs::read_to_string(&config_path)?;
    assert!(on_disk.contains("color_scheme = \"light\""));

    let got_json: String = proxy.call("GetConfigJson", &()).await?;
    let got_val: serde_json::Value = serde_json::from_str(&got_json)?;
    assert_eq!(got_val["appearance"]["color_scheme"], json!("light"));

    // Receive the signal from SetValue first.
    let first_sig = tokio::time::timeout(Duration::from_secs(2), async {
        use std::future::poll_fn;
        use std::task::Poll;
        poll_fn(|cx| match changed_stream.poll_next_unpin(cx) {
            Poll::Ready(v) => Poll::Ready(v),
            Poll::Pending => Poll::Pending,
        })
        .await
    })
    .await?;
    assert!(first_sig.is_some());

    // Now simulate editing TOML directly on disk and verify ConfigChanged fires over D-Bus!
    let updated_toml = on_disk.replace("default_scale = 1.0", "default_scale = 1.5");
    fs::write(&config_path, updated_toml)?;

    use futures_util_compat::StreamExtShim as _;
    let ext_sig = tokio::time::timeout(Duration::from_secs(3), async {
        changed_stream.next_msg().await
    })
    .await?;
    let msg = ext_sig.expect("expected ConfigChanged signal after TOML edit");
    let (changed_keys, cfg_json): (Vec<String>, String) = msg.body().deserialize()?;
    assert!(changed_keys.contains(&"display.default_scale".to_string()));
    assert!(cfg_json.contains("\"default_scale\":1.5"));

    watcher_handle.abort();
    signal_handle.abort();
    Ok(())
}

mod futures_util_compat {
    use std::{
        future::Future,
        pin::Pin,
        task::{Context, Poll},
    };
    use zbus::proxy::SignalStream;

    pub trait StreamExtShim {
        fn poll_next_unpin(&mut self, cx: &mut Context<'_>) -> Poll<Option<zbus::Message>>;
        fn next_msg(&mut self) -> NextMsg<'_, Self>
        where
            Self: Unpin + Sized,
        {
            NextMsg(self)
        }
    }

    impl StreamExtShim for SignalStream<'_> {
        fn poll_next_unpin(&mut self, cx: &mut Context<'_>) -> Poll<Option<zbus::Message>> {
            use zbus::export::futures_core::Stream;
            Pin::new(self).poll_next(cx)
        }
    }

    pub struct NextMsg<'a, S>(&'a mut S);

    impl<S: StreamExtShim + Unpin> Future for NextMsg<'_, S> {
        type Output = Option<zbus::Message>;

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            self.0.poll_next_unpin(cx)
        }
    }
}
