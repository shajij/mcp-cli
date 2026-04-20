use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

use crate::config::{self, Backend, Config};

pub fn run(
    from: &str,
    keep: &[String],
    dest_override: Option<&str>,
    force: bool,
    dry_run: bool,
) -> Result<()> {
    let from_path = expand(from);
    let source = std::fs::read_to_string(&from_path)
        .with_context(|| format!("reading source config {}", from_path))?;
    let source_json: Value = serde_json::from_str(&source)
        .with_context(|| format!("parsing source config {}", from_path))?;

    let servers = source_json
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .with_context(|| format!("source config has no `mcpServers` object: {}", from_path))?;

    if servers.is_empty() {
        bail!("source config has empty `mcpServers` object");
    }

    let keep_set: HashSet<&str> = keep.iter().map(String::as_str).collect();

    let mut to_move: BTreeMap<String, Backend> = BTreeMap::new();
    let mut kept: Vec<String> = Vec::new();
    let mut skipped: Vec<(String, String)> = Vec::new();

    for (name, entry) in servers {
        if keep_set.contains(name.as_str()) {
            kept.push(name.clone());
            continue;
        }
        let obj = match entry.as_object() {
            Some(o) => o,
            None => {
                skipped.push((name.clone(), "not an object".into()));
                continue;
            }
        };
        let command = match obj.get("command").and_then(|v| v.as_str()) {
            Some(c) => c.to_string(),
            None => {
                let reason = if obj.contains_key("url") || obj.contains_key("type") {
                    "non-stdio transport (http/sse) not yet supported"
                } else {
                    "missing `command` field"
                };
                skipped.push((name.clone(), reason.into()));
                continue;
            }
        };
        let args = obj
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let env = obj
            .get("env")
            .and_then(|v| v.as_object())
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();

        to_move.insert(name.clone(), Backend { command, args, env });
    }

    let dest_path = config::resolve_path(dest_override)?;
    let mut existing: BTreeMap<String, Backend> = if dest_path.exists() {
        let raw = std::fs::read_to_string(&dest_path)
            .with_context(|| format!("reading existing {}", dest_path.display()))?;
        let cfg: Config = serde_json::from_str(&raw)
            .with_context(|| format!("parsing existing {}", dest_path.display()))?;
        cfg.backends
    } else {
        BTreeMap::new()
    };

    let conflicts: Vec<String> = to_move
        .keys()
        .filter(|k| existing.contains_key(k.as_str()))
        .cloned()
        .collect();

    if !conflicts.is_empty() && !force {
        eprintln!("error: {} backend(s) already exist in {}:", conflicts.len(), dest_path.display());
        for c in &conflicts {
            eprintln!("  - {}", c);
        }
        eprintln!("re-run with --force to overwrite.");
        std::process::exit(2);
    }

    for (name, backend) in &to_move {
        existing.insert(name.clone(), backend.clone());
    }

    let merged = Config { backends: existing };

    // Summary
    println!("Source: {}", from_path);
    println!("Dest:   {}", dest_path.display());
    println!();
    if !kept.is_empty() {
        println!("Kept in source ({}):", kept.len());
        for k in &kept {
            println!("  = {}", k);
        }
        println!();
    }
    if !to_move.is_empty() {
        println!("Moving to mcp-cli ({}):", to_move.len());
        for name in to_move.keys() {
            let marker = if conflicts.iter().any(|c| c == name) { "!" } else { "+" };
            println!("  {} {}", marker, name);
        }
        println!();
    }
    if !skipped.is_empty() {
        println!("Skipped ({}):", skipped.len());
        for (name, why) in &skipped {
            println!("  - {}  ({})", name, why);
        }
        println!();
    }

    if dry_run {
        println!("Dry run — no files written.");
        return Ok(());
    }

    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let pretty = serde_json::to_string_pretty(&merged)? + "\n";
    std::fs::write(&dest_path, pretty)
        .with_context(|| format!("writing {}", dest_path.display()))?;
    println!("Wrote {} backends to {}", merged.backends.len(), dest_path.display());

    if !to_move.is_empty() {
        println!();
        println!("Next step — remove these keys from {}:", from_path);
        println!("  mcpServers:");
        for name in to_move.keys() {
            println!("    - {}", name);
        }
        println!();
        println!("(init does not touch the source file.)");
    }

    Ok(())
}

fn expand(p: &str) -> String {
    shellexpand::tilde(p).into_owned()
}
