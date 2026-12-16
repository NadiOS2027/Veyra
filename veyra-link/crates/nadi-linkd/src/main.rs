// SPDX-License-Identifier: MIT
//! `nadi-link` entrypoint: background D-Bus daemon and CLI controller for Link to Nadi OS.

mod clipboard;
mod config;
mod daemon;
mod dbus;
mod dedup;
mod notify;
mod watcher;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use serde_json::Value;
use tracing_subscriber::EnvFilter;

use crate::config::default_state_dir;
use crate::daemon::{LinkDaemonSnapshot, StartedDaemon};
use crate::dbus::{DBUS_NAME, DBUS_PATH};

#[derive(Debug, Parser)]
#[command(
    name = "nadi-link",
    version = nadi_link_core::version::VERSION_NAME,
    long_version = nadi_link_core::version::VERSION_FULL_LABEL,
    about = "连接到 Nadi OS · 局域网安全协同守护进程与控制工具"
)]
struct Cli {
    /// Override persistent state directory (defaults to `~/.local/state/veyra/link`).
    #[arg(long)]
    state_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run background D-Bus + mTLS daemon.
    Daemon,
    /// Print daemon status and paired peers as JSON.
    Status,
    /// List paired and discovered nearby LAN peers.
    Peers,
    /// Print local QR pairing URI and device fingerprint.
    Qr,
    /// Initiate 6-digit SAS pairing with a discovered peer.
    Pair { device_id: String },
    /// Probe IP:port manually and initiate 6-digit SAS pairing.
    PairDirect {
        ip: String,
        #[arg(default_value_t = 45887)]
        port: u16,
    },
    /// Approve an active SAS pairing session.
    Approve { session_id: String },
    /// Reject an active SAS pairing session.
    Reject { session_id: String },
    /// Revoke trust / unpair a device immediately.
    Unpair { device_id: String },
    /// Send local files over LAN to a paired device.
    Send {
        peer_id: String,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Execute a root shell command on a paired root-enabled peer.
    RootExec {
        peer_id: String,
        #[arg(required = true)]
        command: Vec<String>,
    },
}

async fn call_dbus<B>(method: &str, body: &B) -> anyhow::Result<String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let conn = zbus::Connection::session().await?;
    let reply: String = conn
        .call_method(Some(DBUS_NAME), DBUS_PATH, Some(DBUS_NAME), method, body)
        .await?
        .body()
        .deserialize()?;
    Ok(reply)
}

fn check_ok(raw: &str) -> anyhow::Result<Value> {
    let v: Value = serde_json::from_str(raw)?;
    if v.get("ok").and_then(Value::as_bool) == Some(false) {
        let msg = v
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown daemon error");
        anyhow::bail!("{msg}");
    }
    Ok(v)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .compact()
        .init();

    let cli = Cli::parse();
    let state_dir = cli.state_dir.unwrap_or_else(default_state_dir);

    match cli.command.unwrap_or(Commands::Daemon) {
        Commands::Daemon => {
            let started = StartedDaemon::start(state_dir).await?;
            started.wait_until_shutdown().await;
            Ok(())
        }
        Commands::Status => {
            let raw = call_dbus("GetStateJson", &()).await?;
            let snap: LinkDaemonSnapshot = serde_json::from_str(&raw)?;
            println!(
                "设备名称: {} ({})\n指纹: {}\n平台: {} | 启用: {} | 剪贴板暂停: {}\n下载目录: {}",
                snap.device_name,
                snap.device_id,
                snap.fingerprint,
                snap.platform.as_str(),
                snap.enabled,
                snap.sync_paused,
                snap.receive_dir
            );
            Ok(())
        }
        Commands::Peers => {
            let raw = call_dbus("GetStateJson", &()).await?;
            let snap: LinkDaemonSnapshot = serde_json::from_str(&raw)?;
            println!("=== 已配对设备 ({}) ===", snap.paired_peers.len());
            for p in &snap.paired_peers {
                println!(
                    "- {} [{}] | {} | {} | online={} rtt={:?}ms",
                    p.device_name,
                    p.device_id,
                    p.platform.as_str(),
                    p.tier.as_str(),
                    p.connected,
                    p.rtt_ms
                );
            }
            println!("=== 附近发现的未配对设备 ({}) ===", snap.discovered_peers.len());
            for d in &snap.discovered_peers {
                println!(
                    "- {} [{}] @ {}:{} ({}, {})",
                    d.device_name,
                    d.device_id,
                    d.ip,
                    d.tls_port,
                    d.platform.as_str(),
                    d.tier.as_str()
                );
            }
            Ok(())
        }
        Commands::Qr => {
            let raw = call_dbus("GetStateJson", &()).await?;
            let snap: LinkDaemonSnapshot = serde_json::from_str(&raw)?;
            println!("{}", snap.qr_uri);
            Ok(())
        }
        Commands::Pair { device_id } => {
            let raw = call_dbus("StartPair", &(device_id,)).await?;
            let v = check_ok(&raw)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
        Commands::PairDirect { ip, port } => {
            let raw = call_dbus("StartPairDirect", &(ip, port)).await?;
            let v = check_ok(&raw)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
        Commands::Approve { session_id } => {
            let raw = call_dbus("ApprovePair", &(session_id,)).await?;
            let v = check_ok(&raw)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
        Commands::Reject { session_id } => {
            let raw = call_dbus("RejectPair", &(session_id,)).await?;
            check_ok(&raw)?;
            println!("已拒绝配对请求");
            Ok(())
        }
        Commands::Unpair { device_id } => {
            let raw = call_dbus("Unpair", &(device_id,)).await?;
            check_ok(&raw)?;
            println!("已取消配对");
            Ok(())
        }
        Commands::Send { peer_id, files } => {
            let str_paths: Vec<String> = files
                .into_iter()
                .map(|p| {
                    std::fs::canonicalize(&p)
                        .unwrap_or(p)
                        .to_string_lossy()
                        .to_string()
                })
                .collect();
            let raw = call_dbus("SendFiles", &(peer_id, str_paths)).await?;
            check_ok(&raw)?;
            println!("已提交传输任务");
            Ok(())
        }
        Commands::RootExec { peer_id, command } => {
            let joined = command.join(" ");
            let raw = call_dbus("ExecRootCommand", &(peer_id, joined, 15u64)).await?;
            let v = check_ok(&raw)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
    }
}
