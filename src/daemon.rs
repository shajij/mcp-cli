use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, Notify};
use tokio::time::Instant;

use crate::config::{pid_path, socket_path, Backend};
use crate::mcp::McpClient;

const IDLE_TIMEOUT: Duration = Duration::from_secs(600);
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(30);

pub async fn run(backend_name: &str, backend: &Backend) -> Result<()> {
    let sock = socket_path(backend_name)?;
    let pid = pid_path(backend_name)?;

    if UnixStream::connect(&sock).await.is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock)
        .with_context(|| format!("binding socket {}", sock.display()))?;
    std::fs::write(&pid, std::process::id().to_string())
        .with_context(|| format!("writing pid file {}", pid.display()))?;

    let client = McpClient::spawn(backend).await?;
    let client = Arc::new(Mutex::new(client));
    let activity = Arc::new(Mutex::new(Instant::now()));
    let shutdown = Arc::new(Notify::new());

    let activity_watch = activity.clone();
    let shutdown_watch = shutdown.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(IDLE_CHECK_INTERVAL).await;
            let last = *activity_watch.lock().await;
            if last.elapsed() > IDLE_TIMEOUT {
                shutdown_watch.notify_one();
                return;
            }
        }
    });

    let shutdown_sig = shutdown.clone();
    tokio::spawn(async move {
        let mut term = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut int = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
            Ok(s) => s,
            Err(_) => return,
        };
        tokio::select! {
            _ = term.recv() => {},
            _ = int.recv() => {},
        }
        shutdown_sig.notify_one();
    });

    let result = accept_loop(&listener, client, activity, shutdown).await;

    let _ = std::fs::remove_file(&sock);
    let _ = std::fs::remove_file(&pid);
    result
}

async fn accept_loop(
    listener: &UnixListener,
    client: Arc<Mutex<McpClient>>,
    activity: Arc<Mutex<Instant>>,
    shutdown: Arc<Notify>,
) -> Result<()> {
    loop {
        tokio::select! {
            _ = shutdown.notified() => return Ok(()),
            accept = listener.accept() => {
                let (stream, _) = accept?;
                let client = client.clone();
                let activity = activity.clone();
                let shutdown = shutdown.clone();
                tokio::spawn(async move {
                    let _ = handle_conn(stream, client, activity, shutdown).await;
                });
            }
        }
    }
}

async fn handle_conn(
    stream: UnixStream,
    client: Arc<Mutex<McpClient>>,
    activity: Arc<Mutex<Instant>>,
    shutdown: Arc<Notify>,
) -> Result<()> {
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read).lines();

    while let Some(line) = reader.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        *activity.lock().await = Instant::now();

        let req: Value = serde_json::from_str(&line)
            .map_err(|e| anyhow!("parsing request: {}", e))?;
        let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("");

        let resp = match op {
            "ping" => json!({ "ok": true }),
            "list" => {
                let mut c = client.lock().await;
                match c.list_tools().await {
                    Ok(tools) => json!({ "ok": true, "tools": tools }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            "call" => {
                let name = req.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = req.get("args").cloned().unwrap_or(json!({}));
                let mut c = client.lock().await;
                match c.call_tool(name, args).await {
                    Ok(r) => json!({ "ok": true, "result": r }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            "shutdown" => {
                let r = json!({ "ok": true });
                write_response(&mut write, &r).await?;
                shutdown.notify_one();
                return Ok(());
            }
            other => json!({ "ok": false, "error": format!("unknown op: {}", other) }),
        };

        write_response(&mut write, &resp).await?;
    }
    Ok(())
}

async fn write_response(
    write: &mut tokio::net::unix::OwnedWriteHalf,
    resp: &Value,
) -> Result<()> {
    let mut line = serde_json::to_string(resp)?;
    line.push('\n');
    write.write_all(line.as_bytes()).await?;
    write.flush().await?;
    Ok(())
}
