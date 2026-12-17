//! Build and check tasks: `cargo xtask <task>`.

use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// Layer of each workspace crate (L0 foundation … L6 applications).
const LAYERS: &[(&str, u8)] = &[
    ("ec-core", 0),
    ("ec-i18n", 1),
    ("ec-model", 1),
    ("ec-symbol", 1),
    ("ec-rules", 2),
    ("ec-schematic", 2),
    ("ec-command", 3),
    ("ec-render", 3),
    ("ec-report", 3),
    ("ec-worksheet", 3),
    ("ec-io-*", 3),
    ("ec-store", 4),
    ("ec-store-*", 4),
    ("ec-render-*", 4),
    ("ec-protocol", 5),
    ("ec-client", 5),
    ("ec-server", 6),
    ("ec-cli", 6),
    ("ec-app", 6),
];

/// Allowed dependencies within the same layer: (dependent, dependency).
const SAME_LAYER: &[(&str, &str)] = &[
    ("ec-store-*", "ec-store"),
    ("ec-store-*", "ec-store-sql"),
    ("ec-client", "ec-protocol"),
    ("ec-schematic", "ec-rules"),
    ("ec-model", "ec-symbol"),
    ("ec-io-*", "ec-command"),
    ("ec-io-*", "ec-render"),
    ("ec-io-*", "ec-report"),
    ("ec-worksheet", "ec-command"),
];

/// Crates that must not be used by L0–L3 (no async runtime in the core).
const ASYNC_RUNTIMES: &[&str] = &["tokio", "async-std", "smol", "futures-executor"];

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix) && name.len() > prefix.len(),
        None => pattern == name,
    }
}

fn layer_entry(name: &str) -> Option<(&'static str, u8)> {
    LAYERS
        .iter()
        .find(|(p, _)| *p == name)
        .or_else(|| LAYERS.iter().find(|(p, _)| matches(p, name)))
        .copied()
}

fn same_layer_allowed(from: &str, to: &str) -> bool {
    SAME_LAYER
        .iter()
        .any(|(f, t)| matches(f, from) && matches(t, to))
}

fn check_layers() -> Result<Vec<String>> {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .context("running cargo metadata")?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let mut violations = Vec::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str().unwrap_or_default();
        if !name.starts_with("ec-") {
            continue;
        }
        let Some((_, layer)) = layer_entry(name) else {
            violations.push(format!("{name}: crate is not assigned to a layer"));
            continue;
        };
        for dep in package["dependencies"].as_array().into_iter().flatten() {
            if dep["kind"].as_str() == Some("dev") {
                continue;
            }
            let dep_name = dep["name"].as_str().unwrap_or_default();
            if layer <= 3 && ASYNC_RUNTIMES.contains(&dep_name) {
                violations.push(format!("{name} (L{layer}): must not depend on {dep_name}"));
            }
            if !dep_name.starts_with("ec-") {
                continue;
            }
            match layer_entry(dep_name) {
                None => violations.push(format!("{dep_name}: crate is not assigned to a layer")),
                Some((_, dep_layer)) => {
                    let ok = dep_layer < layer
                        || (dep_layer == layer && same_layer_allowed(name, dep_name));
                    if !ok {
                        violations.push(format!(
                            "{name} (L{layer}) must not depend on {dep_name} (L{dep_layer})"
                        ));
                    }
                }
            }
        }
    }
    Ok(violations)
}

fn main() -> Result<ExitCode> {
    let task = std::env::args().nth(1).unwrap_or_default();
    match task.as_str() {
        "check-layers" => {
            let violations = check_layers()?;
            if violations.is_empty() {
                println!("layer check passed");
                Ok(ExitCode::SUCCESS)
            } else {
                for v in &violations {
                    eprintln!("layer violation: {v}");
                }
                Ok(ExitCode::FAILURE)
            }
        }
        _ => {
            eprintln!("usage: cargo xtask check-layers");
            Ok(ExitCode::FAILURE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_rules() {
        assert_eq!(layer_entry("ec-store-mysql").map(|e| e.1), Some(4));
        assert_eq!(layer_entry("ec-store").map(|e| e.0), Some("ec-store"));
        assert!(same_layer_allowed("ec-store-sqlite", "ec-store"));
        assert!(same_layer_allowed("ec-store-mysql", "ec-store-sql"));
        assert!(!same_layer_allowed("ec-store", "ec-store-sqlite"));
        assert!(!same_layer_allowed("ec-app", "ec-server"));
        assert!(layer_entry("ec-unknown").is_none());
    }
}
