use anyhow::Result;
use serde_json::json;
use tokio::task::JoinSet;

use crate::config::{pid_path, Config};
use crate::daemon_client;

pub async fn run(cfg: &Config) -> Result<()> {
    let mut set: JoinSet<(String, bool, Option<u32>)> = JoinSet::new();
    for name in cfg.backends.keys() {
        let name = name.clone();
        set.spawn(async move {
            let alive = daemon_client::try_request(&name, json!({ "op": "ping" }))
                .await
                .ok()
                .flatten()
                .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
                .unwrap_or(false);
            let pid = pid_path(&name)
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|s| s.trim().parse::<u32>().ok());
            (name, alive, pid)
        });
    }

    let mut rows: Vec<(String, bool, Option<u32>)> = Vec::new();
    while let Some(joined) = set.join_next().await {
        rows.push(joined?);
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));

    for (name, alive, pid) in rows {
        let state = if alive { "running" } else { "stopped" };
        match pid {
            Some(p) if alive => println!("  {:<40} {}  pid {}", name, state, p),
            _ => println!("  {:<40} {}", name, state),
        }
    }
    Ok(())
}
