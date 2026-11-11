//! Repository tasks: `cargo xtask arch-check`, `cargo xtask ci`.
#![allow(clippy::print_stdout, clippy::print_stderr, reason = "a command-line tool reports on the terminal")]

use std::collections::BTreeSet;
use std::process::{Command, ExitCode};

/// Every workspace crate, the workspace crates it may depend on, and the external crates it may depend on.
const LAYERS: &[(&str, &[&str], &[&str])] = &[
    ("ed-base", &[], &["blake3"]),
    ("ed-model", &["ed-base"], &[]),
    ("ed-sync", &["ed-base", "ed-model"], &[]),
    ("ed-layout", &["ed-base", "ed-model"], &[]),
    ("ed-text", &["ed-base", "ed-layout"], &["harfrust", "icu_segmenter", "unicode-bidi"]),
    ("ed-api", &["ed-base", "ed-layout", "ed-model"], &[]),
    ("ed-engine", &["ed-api", "ed-base", "ed-layout", "ed-model"], &[]),
    ("ed-testkit", &["ed-api", "ed-base", "ed-layout", "ed-model"], &[]),
    ("xtask", &[], &["serde_json"]),
];

const CI_STEPS: &[&[&str]] = &[
    &["fmt", "--all", "--check"],
    &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
    &["test", "--workspace"],
    &[
        "check",
        "-p",
        "ed-base",
        "-p",
        "ed-model",
        "-p",
        "ed-layout",
        "-p",
        "ed-text",
        "-p",
        "ed-api",
        "-p",
        "ed-engine",
        "--target",
        "wasm32-unknown-unknown",
    ],
];

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result = match task.as_str() {
        "arch-check" => arch_check(),
        "ci" => ci(),
        "wasm-test" => wasm_test(),
        _ => Err("usage: cargo xtask <arch-check|ci|wasm-test>".to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn cargo() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
}

fn ci() -> Result<(), String> {
    for step in CI_STEPS {
        println!("== cargo {}", step.join(" "));
        let status = cargo().args(*step).status().map_err(|e| format!("cannot run cargo: {e}"))?;
        if !status.success() {
            return Err(format!("failed: cargo {}", step.join(" ")));
        }
    }
    println!("== arch-check");
    arch_check()
}

/// Build every test for 32-bit wasm and run it under Node: the same tests, the same expected values, on
/// the kind of machine the browser is. Needs `rustup target add wasm32-wasip1` and `node`.
fn wasm_test() -> Result<(), String> {
    let build = ["test", "--workspace", "--exclude", "xtask", "--target", "wasm32-wasip1", "--no-run"];
    let output = cargo()
        .args(build)
        .arg("--message-format=json")
        .output()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let mut ran = 0usize;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let Some(file) = message.get("executable").and_then(|e| e.as_str()) else { continue };
        println!("== {file}");
        let status = Command::new("node")
            .args(["--no-warnings", "tools/wasi/run.mjs", file, "--test-threads=1"])
            .status()
            .map_err(|e| format!("cannot run node: {e}"))?;
        if !status.success() {
            return Err(format!("failed inside wasm: {file}"));
        }
        ran = ran.saturating_add(1);
    }
    println!("wasm-test: {ran} test programs passed inside wasm");
    Ok(())
}

fn arch_check() -> Result<(), String> {
    let output = cargo()
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .map_err(|e| format!("cannot run cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("cannot parse cargo metadata: {e}"))?;
    let violations = violations(&metadata);
    if violations.is_empty() {
        println!("arch-check: {} crates, dependency rules hold", LAYERS.len());
        return Ok(());
    }
    Err(violations.join("\n"))
}

fn violations(metadata: &serde_json::Value) -> Vec<String> {
    let empty = Vec::new();
    let packages = metadata.get("packages").and_then(|p| p.as_array()).unwrap_or(&empty);
    let members: BTreeSet<&str> = packages.iter().filter_map(|p| p.get("name")?.as_str()).collect();
    let mut found = Vec::new();
    for package in packages {
        let Some(name) = package.get("name").and_then(|n| n.as_str()) else { continue };
        let Some((_, internal, external)) = LAYERS.iter().find(|(layer, ..)| *layer == name) else {
            found.push(format!("{name}: not listed in LAYERS (tools/xtask/src/main.rs)"));
            continue;
        };
        let dependencies = package.get("dependencies").and_then(|d| d.as_array()).unwrap_or(&empty);
        for dependency in dependencies {
            if dependency.get("kind").and_then(|k| k.as_str()) == Some("dev") {
                continue;
            }
            let Some(target) = dependency.get("name").and_then(|n| n.as_str()) else { continue };
            let allowed = if members.contains(target) { internal } else { external };
            if !allowed.contains(&target) {
                found.push(format!("{name}: dependency on {target} is not allowed"));
            }
        }
    }
    for (layer, ..) in LAYERS {
        if !members.contains(layer) {
            found.push(format!("{layer}: listed in LAYERS but not in the workspace"));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn package(name: &str, dependencies: &[(&str, Option<&str>)]) -> serde_json::Value {
        let dependencies: Vec<_> =
            dependencies.iter().map(|(name, kind)| json!({ "name": name, "kind": kind })).collect();
        json!({ "name": name, "dependencies": dependencies })
    }

    fn workspace(model_dependencies: &[(&str, Option<&str>)]) -> serde_json::Value {
        json!({ "packages": [
            package("ed-base", &[]),
            package("ed-model", model_dependencies),
            package("ed-sync", &[("ed-model", None)]),
            package("ed-layout", &[("ed-model", None)]),
            package("ed-text", &[("ed-layout", None), ("harfrust", None)]),
            package("ed-api", &[("ed-model", None)]),
            package("ed-engine", &[("ed-api", None), ("ed-model", None), ("ed-sync", Some("dev"))]),
            package("ed-testkit", &[("ed-api", None)]),
            package("xtask", &[("serde_json", None)]),
        ]})
    }

    #[test]
    fn accepts_the_allowed_graph() {
        assert_eq!(
            violations(&workspace(&[("ed-base", None), ("proptest", Some("dev"))])),
            Vec::<String>::new()
        );
    }

    #[test]
    fn rejects_an_external_dependency_in_the_model() {
        assert_eq!(
            violations(&workspace(&[("serde", None)])),
            ["ed-model: dependency on serde is not allowed"]
        );
    }

    #[test]
    fn rejects_an_upward_dependency() {
        let metadata = json!({ "packages": [
            package("ed-base", &[("ed-model", None)]),
            package("ed-model", &[]),
            package("ed-sync", &[]),
            package("ed-layout", &[]),
            package("ed-text", &[]),
            package("ed-api", &[]),
            package("ed-engine", &[]),
            package("ed-testkit", &[]),
            package("xtask", &[]),
        ]});
        assert_eq!(violations(&metadata), ["ed-base: dependency on ed-model is not allowed"]);
    }

    #[test]
    fn rejects_an_unlisted_crate() {
        let metadata = json!({ "packages": [
            package("ed-base", &[]),
            package("ed-model", &[]),
            package("ed-sync", &[]),
            package("ed-layout", &[]),
            package("ed-text", &[]),
            package("ed-api", &[]),
            package("ed-engine", &[]),
            package("ed-testkit", &[]),
            package("xtask", &[]),
            package("ed-surprise", &[]),
        ]});
        assert_eq!(violations(&metadata), ["ed-surprise: not listed in LAYERS (tools/xtask/src/main.rs)"]);
    }
}
