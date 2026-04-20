use anyhow::Result;
use serde_json::json;
use tokio::task::JoinSet;

use crate::config::Config;
use crate::daemon_client;
use crate::mcp::Tool;

pub async fn run(cfg: &Config, config_override: Option<&str>, as_json: bool) -> Result<()> {
    let mut set: JoinSet<(String, Result<Vec<Tool>, String>)> = JoinSet::new();
    for name in cfg.backends.keys() {
        let name = name.clone();
        let cfg_override = config_override.map(|s| s.to_string());
        set.spawn(async move {
            let res = fetch_tools(&name, cfg_override.as_deref()).await;
            (name, res)
        });
    }

    let mut entries: Vec<(String, Vec<Tool>)> = Vec::new();
    while let Some(joined) = set.join_next().await {
        let (name, res) = joined?;
        match res {
            Ok(tools) => entries.push((name, tools)),
            Err(e) => eprintln!("{}: {}", name, e),
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    if as_json {
        let out = entries
            .iter()
            .map(|(name, tools)| {
                json!({
                    "backend": name,
                    "tools": tools.iter().map(|t| json!({
                        "name": t.name,
                        "description": t.description,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        for (name, tools) in &entries {
            println!("{}", name);
            for tool in tools {
                let desc = tool
                    .description
                    .as_deref()
                    .unwrap_or("")
                    .lines()
                    .next()
                    .unwrap_or("");
                println!("  {:<40} {}", tool.name, desc);
            }
        }
    }
    Ok(())
}

async fn fetch_tools(backend: &str, config_override: Option<&str>) -> Result<Vec<Tool>, String> {
    let resp = daemon_client::request(backend, config_override, json!({ "op": "list" }))
        .await
        .map_err(|e| e.to_string())?;
    if resp.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return Err(resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown daemon error")
            .to_string());
    }
    let tools_val = resp.get("tools").cloned().unwrap_or(json!([]));
    serde_json::from_value::<Vec<Tool>>(tools_val).map_err(|e| e.to_string())
}
