use anyhow::{bail, Result};
use serde_json::json;
use tokio::task::JoinSet;

use crate::config::{pid_path, socket_path, Config};
use crate::daemon_client;

pub async fn run(cfg: &Config, backend: Option<&str>, all: bool) -> Result<()> {
    let targets: Vec<String> = match (backend, all) {
        (Some(b), _) => vec![b.to_string()],
        (None, true) => cfg.backends.keys().cloned().collect(),
        (None, false) => bail!("specify a backend or pass --all"),
    };

    let mut set: JoinSet<(String, bool)> = JoinSet::new();
    for name in targets {
        set.spawn(async move {
            let ok = stop_one(&name).await;
            (name, ok)
        });
    }

    while let Some(joined) = set.join_next().await {
        let (name, stopped) = joined?;
        if stopped {
            println!("{}: stopped", name);
        }
    }
    Ok(())
}

async fn stop_one(backend: &str) -> bool {
    let resp = daemon_client::try_request(backend, json!({ "op": "shutdown" })).await;
    let was_live = matches!(resp, Ok(Some(_)));
    let _ = socket_path(backend).map(|p| std::fs::remove_file(p));
    let _ = pid_path(backend).map(|p| std::fs::remove_file(p));
    was_live
}
