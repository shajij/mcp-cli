use anyhow::{bail, Result};
use serde_json::json;

use crate::config::Config;
use crate::daemon_client;
use crate::mcp::Tool;

pub async fn run(
    cfg: &Config,
    config_override: Option<&str>,
    backend: &str,
    tool: &str,
) -> Result<()> {
    if !cfg.backends.contains_key(backend) {
        bail!("backend '{}' not found in config", backend);
    }

    let resp = daemon_client::request(backend, config_override, json!({ "op": "list" })).await?;
    if resp.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let err = resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown daemon error");
        bail!("{}", err);
    }
    let tools: Vec<Tool> =
        serde_json::from_value(resp.get("tools").cloned().unwrap_or(json!([])))?;

    let found = tools
        .into_iter()
        .find(|t| t.name == tool)
        .ok_or_else(|| anyhow::anyhow!("tool '{}' not found on backend '{}'", tool, backend))?;

    println!("{}", serde_json::to_string_pretty(&found)?);
    Ok(())
}
