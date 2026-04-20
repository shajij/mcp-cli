use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::os::unix::process::CommandExt;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::time::{sleep, Instant};

use crate::config::socket_path;

const SPAWN_WAIT: Duration = Duration::from_secs(30);
const SPAWN_POLL: Duration = Duration::from_millis(50);

pub async fn request(
    backend: &str,
    config_override: Option<&str>,
    op: Value,
) -> Result<Value> {
    let stream = match UnixStream::connect(socket_path(backend)?).await {
        Ok(s) => s,
        Err(_) => {
            spawn_daemon(backend, config_override)?;
            wait_for_socket(backend).await?;
            UnixStream::connect(socket_path(backend)?)
                .await
                .with_context(|| format!("connecting to daemon for '{}'", backend))?
        }
    };
    send_op(stream, op).await
}

pub async fn try_request(backend: &str, op: Value) -> Result<Option<Value>> {
    match UnixStream::connect(socket_path(backend)?).await {
        Ok(s) => Ok(Some(send_op(s, op).await?)),
        Err(_) => Ok(None),
    }
}

async fn send_op(mut stream: UnixStream, op: Value) -> Result<Value> {
    let mut line = serde_json::to_string(&op)?;
    line.push('\n');
    stream.write_all(line.as_bytes()).await?;
    stream.flush().await?;

    let (read, _write) = stream.into_split();
    let mut reader = BufReader::new(read).lines();
    let resp_line = reader
        .next_line()
        .await?
        .ok_or_else(|| anyhow!("daemon closed connection without response"))?;
    let resp: Value = serde_json::from_str(&resp_line)
        .with_context(|| format!("parsing daemon response: {}", resp_line))?;
    Ok(resp)
}

fn spawn_daemon(backend: &str, config_override: Option<&str>) -> Result<()> {
    let exe = std::env::current_exe().context("resolving current exe path")?;
    let mut cmd = std::process::Command::new(&exe);
    if let Some(c) = config_override {
        cmd.arg("--config").arg(c);
    }
    cmd.arg("daemon").arg(backend);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.process_group(0);
    cmd.spawn()
        .with_context(|| format!("spawning daemon for '{}'", backend))?;
    Ok(())
}

async fn wait_for_socket(backend: &str) -> Result<()> {
    let path = socket_path(backend)?;
    let deadline = Instant::now() + SPAWN_WAIT;
    while Instant::now() < deadline {
        if path.exists() {
            if UnixStream::connect(&path).await.is_ok() {
                return Ok(());
            }
        }
        sleep(SPAWN_POLL).await;
    }
    bail!("daemon for '{}' did not start within {:?}", backend, SPAWN_WAIT)
}
