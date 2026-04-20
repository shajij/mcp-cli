use anyhow::{anyhow, bail, Result};
use serde_json::json;

use crate::config::Config;
use crate::daemon_client;

pub async fn run(
    cfg: &Config,
    config_override: Option<&str>,
    backend: &str,
    tool: &str,
    args_json: &str,
) -> Result<()> {
    if !cfg.backends.contains_key(backend) {
        bail!("backend '{}' not found in config", backend);
    }
    let args: serde_json::Value = serde_json::from_str(args_json)
        .map_err(|e| anyhow!("--args must be valid JSON: {}", e))?;

    let resp = daemon_client::request(
        backend,
        config_override,
        json!({ "op": "call", "name": tool, "args": args }),
    )
    .await?;

    if resp.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        let err = resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown daemon error");
        bail!("{}", err);
    }

    let result = resp.get("result").cloned().unwrap_or(serde_json::Value::Null);
    let is_error = result
        .get("isError")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    println!("{}", serde_json::to_string_pretty(&result)?);
    if is_error {
        std::process::exit(2);
    }
    Ok(())
}
