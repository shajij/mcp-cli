use anyhow::{bail, Result};

use crate::config::Config;
use crate::daemon;

pub async fn run(cfg: &Config, backend: &str) -> Result<()> {
    let backend_cfg = match cfg.backends.get(backend) {
        Some(b) => b,
        None => bail!("backend '{}' not found in config", backend),
    };
    daemon::run(backend, backend_cfg).await
}
