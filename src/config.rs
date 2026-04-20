use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    pub backends: BTreeMap<String, Backend>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Backend {
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub env: HashMap<String, String>,
}

pub fn resolve_path(override_path: Option<&str>) -> Result<PathBuf> {
    let raw = override_path
        .map(|s| s.to_string())
        .unwrap_or_else(|| "~/.config/mcp-cli/config.json".to_string());
    let expanded = shellexpand::tilde(&raw).into_owned();
    Ok(PathBuf::from(expanded))
}

pub fn load(path: &Path) -> Result<Config> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("reading config from {}", path.display()))?;
    let cfg: Config = serde_json::from_str(&raw)
        .with_context(|| format!("parsing config {}", path.display()))?;
    Ok(cfg)
}

pub fn cache_dir() -> Result<PathBuf> {
    let raw = shellexpand::tilde("~/.cache/mcp-cli").into_owned();
    let dir = PathBuf::from(raw);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

pub fn socket_path(backend: &str) -> Result<PathBuf> {
    Ok(cache_dir()?.join(format!("{}.sock", backend)))
}

pub fn pid_path(backend: &str) -> Result<PathBuf> {
    Ok(cache_dir()?.join(format!("{}.pid", backend)))
}
