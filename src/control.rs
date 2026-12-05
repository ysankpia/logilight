//! Local control channel for the GUI.
//!
//! The daemon is the only process with Input Monitoring, so it also answers
//! requests from the settings window over a Unix socket. The GUI therefore
//! never opens a HID device itself and never needs its own TCC grant.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Mutex;

use crate::config::Config;
use crate::daemon::Scheduler;
use crate::device;
use crate::state::State;

/// Where the settings window connects.
#[must_use]
pub fn socket_path() -> PathBuf {
    crate::config::data_dir().join("control.sock")
}

/// Start serving control requests. Runs until the process exits.
pub async fn serve(scheduler: Arc<Mutex<Scheduler>>, config_path: PathBuf) {
    if let Err(error) = serve_inner(scheduler, config_path).await {
        eprintln!("control channel stopped: {error:#}");
    }
}

async fn serve_inner(scheduler: Arc<Mutex<Scheduler>>, config_path: PathBuf) -> Result<()> {
    let path = socket_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    // A stale socket from a killed daemon would make bind fail.
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).with_context(|| format!("bind {}", path.display()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .with_context(|| format!("restrict {}", path.display()))?;

    loop {
        let (stream, _) = listener.accept().await.context("accept control client")?;
        if let Err(error) = handle(stream, &scheduler, &config_path).await {
            eprintln!("control request failed: {error:#}");
        }
    }
}

/// Identify the process on the other end of the socket.
///
/// `SO_PEERCRED` is not available on macOS; `LOCAL_PEERPID` answers the same
/// question. It matters when a lighting change has to be traced back to a
/// process: an unexpected write is otherwise unattributable.
#[cfg(target_os = "macos")]
fn peer_pid(stream: &UnixStream) -> Option<i32> {
    use std::os::fd::AsRawFd;
    let mut pid: libc::pid_t = 0;
    let mut size = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let ok = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            std::ptr::addr_of_mut!(pid).cast(),
            &mut size,
        )
    };
    (ok == 0 && pid > 0).then_some(pid)
}

#[cfg(not(target_os = "macos"))]
fn peer_pid(_stream: &UnixStream) -> Option<i32> {
    None
}

/// Best-effort process name for a pid, via `ps`.
fn peer_name(pid: Option<i32>) -> String {
    let Some(pid) = pid else {
        return "unknown".to_string();
    };
    let output = std::process::Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output();
    match output {
        Ok(output) if output.status.success() => {
            let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if name.is_empty() {
                format!("pid {pid}")
            } else {
                let base = name.rsplit('/').next().unwrap_or(&name).to_string();
                format!("{base} (pid {pid})")
            }
        }
        _ => format!("pid {pid}"),
    }
}

async fn handle(
    stream: UnixStream,
    scheduler: &Arc<Mutex<Scheduler>>,
    config_path: &Path,
) -> Result<()> {
    let client = peer_name(peer_pid(&stream));
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    // A client that connects and never speaks must not stall the channel.
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        reader.read_line(&mut line),
    )
    .await
    .context("control client timed out")??;
    let response = dispatch(line.trim(), &client, scheduler, config_path).await;
    let mut stream = reader.into_inner();
    let text = match response {
        Ok(text) => text,
        Err(error) => serde_json::json!({ "ok": false, "error": format!("{error:#}") }).to_string(),
    };
    stream.write_all(text.as_bytes()).await?;
    stream.write_all(b"\n").await?;
    stream.flush().await?;
    Ok(())
}

async fn dispatch(
    line: &str,
    client: &str,
    scheduler: &Arc<Mutex<Scheduler>>,
    config_path: &Path,
) -> Result<String> {
    let mut parts = line.split_whitespace();
    let command = parts.next().unwrap_or("");
    // Record the requests that change something: when the lights move
    // unexpectedly, the log has to answer "who asked for that". Status polls
    // every couple of seconds and would drown everything else.
    if !matches!(command, "" | "status") {
        let arguments: Vec<&str> = parts.clone().collect();
        let arguments = arguments.join(" ");
        crate::daemon::log(
            &scheduler.lock().await.config,
            &format!("control: {command} {arguments} — from {client}"),
        );
    }
    match command {
        "status" => Ok(serde_json::to_string(&status(config_path))?),
        "off" => {
            let scheduler = scheduler.lock().await;
            let mut state = State::load(config_path);
            let applied = device::apply_lit(&scheduler.config, &mut state, false).await?;
            state.record(false, "manual", &applied);
            state.save(config_path)?;
            Ok(applied_json(&applied))
        }
        "on" => {
            let scheduler = scheduler.lock().await;
            let mut state = State::load(config_path);
            let applied = device::apply_lit(&scheduler.config, &mut state, true).await?;
            state.record(true, "manual", &applied);
            state.save(config_path)?;
            Ok(applied_json(&applied))
        }
        "reload" => {
            let mut scheduler = scheduler.lock().await;
            scheduler.config = Config::load_or_default(config_path)?;
            Ok(serde_json::json!({ "ok": true }).to_string())
        }
        "" => bail!("empty request"),
        other => bail!("unknown request {other}"),
    }
}

fn applied_json(applied: &[crate::state::AppliedDevice]) -> String {
    serde_json::json!({ "ok": true, "applied": applied }).to_string()
}

#[derive(Serialize)]
struct Status {
    /// The switch position the daemon holds and reconciles to.
    lit: bool,
    /// First device that accepted the last write, empty when none has.
    device: String,
    devices: Vec<String>,
    updated: Option<String>,
    action: Option<String>,
    permission: bool,
}

fn status(config_path: &Path) -> Status {
    let state = State::load(config_path);
    let devices: Vec<String> = state
        .applied
        .iter()
        .map(|device| device.name.clone())
        .collect();
    Status {
        lit: state.lit,
        device: devices.first().cloned().unwrap_or_default(),
        devices,
        updated: state.updated_at.clone(),
        action: state.last_action.clone(),
        permission: openlogi_hid::permissions::has_access(),
    }
}
