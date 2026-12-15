//! Repository tasks: `cargo xtask arch-check`, `cargo xtask ci`, `cargo xtask site`.
#![allow(clippy::print_stdout, clippy::print_stderr, reason = "a command-line tool reports on the terminal")]

mod site;

use std::collections::BTreeSet;
use std::process::{Command, ExitCode};

/// Every workspace crate, the workspace crates it may depend on, and the external crates it may depend on.
const LAYERS: &[(&str, &[&str], &[&str])] = &[
    ("ed-base", &[], &["blake3"]),
    ("ed-model", &["ed-base"], &[]),
    ("ed-sync", &["ed-base", "ed-model"], &[]),
    ("ed-display", &["ed-base"], &[]),
    ("ed-pdf", &["ed-base", "ed-display"], &["krilla", "png"]),
    (
        "ed-docx",
        &["ed-base", "ed-display", "ed-inline", "ed-layout"],
        &["flate2", "image-webp", "imagesize", "png"],
    ),
    ("ed-html", &["ed-base", "ed-display", "ed-inline"], &[]),
    ("ed-layout", &["ed-base", "ed-display", "ed-model"], &[]),
    ("ed-text", &["ed-base"], &["harfrust", "icu_segmenter", "unicode-bidi"]),
    ("ed-inline", &["ed-base", "ed-display", "ed-layout", "ed-model", "ed-text"], &[]),
    ("ed-api", &["ed-base", "ed-display", "ed-inline", "ed-layout", "ed-model"], &[]),
    ("ed-engine", &["ed-api", "ed-base", "ed-layout", "ed-model"], &[]),
    (
        "ed-bind-server",
        &["ed-api", "ed-base", "ed-engine", "ed-model", "ed-sync"],
        &["hmac", "serde_json", "sha2", "tungstenite"],
    ),
    (
        "ed-bind-cli",
        &[
            "ed-api",
            "ed-base",
            "ed-bind-server",
            "ed-clm-cli",
            "ed-docx",
            "ed-html",
            "ed-layout",
            "ed-pdf",
            "ed-plugin-clause",
            "ed-plugin-comment",
            "ed-plugin-document",
            "ed-plugin-editing",
            "ed-plugin-field",
            "ed-plugin-heading",
            "ed-plugin-image",
            "ed-plugin-languages",
            "ed-plugin-list",
            "ed-plugin-marks",
            "ed-plugin-note",
            "ed-plugin-paragraph",
            "ed-plugin-paste",
            "ed-plugin-quote",
            "ed-plugin-rule",
            "ed-plugin-suggest",
            "ed-plugin-table",
            "ed-sync",
            "ed-text",
        ],
        &["serde_json"],
    ),
    (
        "ed-bind-wasm",
        &["ed-api", "ed-base", "ed-engine", "ed-html", "ed-layout", "ed-model", "ed-sync", "ed-text"],
        &[],
    ),
    ("ed-testkit", &["ed-api", "ed-base", "ed-layout", "ed-model"], &[]),
    ("ed-plugin-paragraph", &["ed-api"], &[]),
    ("ed-plugin-document", &["ed-api", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-marks", &["ed-api"], &[]),
    ("ed-plugin-editing", &["ed-api"], &[]),
    ("ed-plugin-heading", &["ed-api", "ed-plugin-editing", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-clause", &["ed-api", "ed-plugin-editing", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-field", &["ed-api"], &[]),
    ("ed-plugin-image", &["ed-api"], &[]),
    ("ed-plugin-list", &["ed-api", "ed-plugin-editing", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-note", &["ed-api", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-quote", &["ed-api", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-rule", &["ed-api", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-suggest", &["ed-api"], &[]),
    (
        "ed-plugin-paste",
        &[
            "ed-api",
            "ed-plugin-note",
            "ed-plugin-quote",
            "ed-plugin-clause",
            "ed-plugin-document",
            "ed-plugin-editing",
            "ed-plugin-field",
            "ed-plugin-heading",
            "ed-plugin-image",
            "ed-plugin-list",
            "ed-plugin-marks",
            "ed-plugin-paragraph",
            "ed-plugin-table",
        ],
        &[],
    ),
    ("ed-plugin-comment", &["ed-api", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-table", &["ed-api", "ed-plugin-editing", "ed-plugin-marks", "ed-plugin-paragraph"], &[]),
    ("ed-plugin-languages", &["ed-api", "ed-plugin-clause", "ed-plugin-paragraph", "ed-plugin-table"], &[]),
    (
        "ed-product-clm",
        &[
            "ed-api",
            "ed-plugin-clause",
            "ed-plugin-comment",
            "ed-plugin-document",
            "ed-plugin-editing",
            "ed-plugin-field",
            "ed-plugin-heading",
            "ed-plugin-image",
            "ed-plugin-languages",
            "ed-plugin-list",
            "ed-plugin-marks",
            "ed-plugin-paragraph",
            "ed-plugin-note",
            "ed-plugin-paste",
            "ed-plugin-quote",
            "ed-plugin-rule",
            "ed-plugin-suggest",
            "ed-plugin-table",
        ],
        &[],
    ),
    ("ed-clm-import", &["ed-api", "ed-html", "ed-product-clm"], &["serde_json"]),
    ("ed-clm-export", &["ed-api", "ed-product-clm"], &["serde_json"]),
    ("ed-clm-migrate", &["ed-bind-cli", "ed-bind-server", "ed-clm-import"], &[]),
    (
        "ed-clm-cli",
        &["ed-api", "ed-bind-server", "ed-clm-export", "ed-clm-import", "ed-product-clm"],
        &["serde_json"],
    ),
    ("ed-clm-server", &["ed-bind-cli", "ed-bind-server", "ed-clm-cli", "ed-product-clm"], &[]),
    ("ed-clm-wasm", &["ed-bind-wasm", "ed-clm-export", "ed-product-clm"], &["wasm-bindgen"]),
    ("ed-spell-wasm", &[], &["spellbook", "wasm-bindgen"]),
    ("xtask", &[], &["serde_json"]),
];

const CI_STEPS: &[&[&str]] = &[
    &["fmt", "--all", "--check"],
    &["clippy", "--workspace", "--all-targets", "--features", "ed-bind-cli/clm", "--", "-D", "warnings"],
    &["clippy", "-p", "ed-bind-cli", "--all-targets", "--", "-D", "warnings"],
    &["test", "--workspace", "--features", "ed-bind-cli/clm"],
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
        "-p",
        "ed-display",
        "-p",
        "ed-inline",
        "-p",
        "ed-product-clm",
        "-p",
        "ed-bind-wasm",
        "-p",
        "ed-clm-export",
        "-p",
        "ed-clm-wasm",
        "--target",
        "wasm32-unknown-unknown",
    ],
];

/// The browser driver the checks in a browser run with: one release, named, because each release
/// drives only the build of Chromium it downloaded itself (`uv run --with playwright==1.63.0
/// playwright install chromium` fetches it once).
const PLAYWRIGHT: &str = "playwright==1.63.0";

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result = match task.as_str() {
        "arch-check" => arch_check(),
        "ci" => ci(),
        "all" => all(),
        "wasm-test" => wasm_test(),
        "web" => web(),
        "site" => web().and_then(|()| site::build()),
        "web-test" => web().and_then(|()| web_test()),
        "webkit-test" => web().and_then(|()| webkit_test()),
        "firefox-test" => web().and_then(|()| firefox_test()),
        "monkey-test" => web().and_then(|()| monkey_test()),
        "pdf-test" => pdf_test(),
        "sync-test" => web().and_then(|()| sync_test()),
        "peers-test" => peers_test(),
        "docx-test" => docx_test(),
        _ => Err("usage: cargo xtask <arch-check|ci|all|wasm-test|web|site|web-test|webkit-test|firefox-test|monkey-test|pdf-test|docx-test|sync-test|peers-test>"
            .to_owned()),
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

/// Everything that is checked, one after another, stopping at the first that fails: the gate, then
/// the files it makes read back — a PDF, a Word file — the pages in three browsers, and two
/// browser pages writing through a server. What a change is held against before it is called done.
fn all() -> Result<(), String> {
    type Check = (&'static str, fn() -> Result<(), String>);
    let checks: [Check; 8] = [
        ("ci", ci),
        ("pdf-test", pdf_test),
        ("docx-test", docx_test),
        ("web-test", || web().and_then(|()| web_test())),
        ("webkit-test", webkit_test),
        ("firefox-test", firefox_test),
        ("sync-test", sync_test),
        ("peers-test", peers_test),
    ];
    for (name, check) in checks {
        println!("==== {name}");
        check().map_err(|why| format!("{name}: {why}"))?;
    }
    println!("==== all {} passed", checks.len());
    Ok(())
}

/// Build every test for 32-bit wasm and run it under Node: the same tests, the same expected values, on
/// the kind of machine the browser is. Needs `rustup target add wasm32-wasip1` and `node`.
fn wasm_test() -> Result<(), String> {
    // The server crates open sockets and directories, which this kind of machine has none of.
    let build = [
        "test",
        "--workspace",
        "--exclude",
        "xtask",
        "--exclude",
        "ed-bind-server",
        "--exclude",
        "ed-bind-cli",
        "--exclude",
        "ed-clm-server",
        "--exclude",
        "ed-clm-migrate",
        "--target",
        "wasm32-wasip1",
        "--no-run",
    ];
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

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    println!("== {program} {}", args.join(" "));
    let status =
        Command::new(program).args(args).status().map_err(|e| format!("cannot run {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("failed: {program} {}", args.join(" "))) }
}

/// Build the contract editor for the browser into `shell/pkg`. Needs `rustup target add
/// wasm32-unknown-unknown` and the `wasm-bindgen` tool of the version pinned in `Cargo.toml`.
fn web() -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    run(&cargo, &["build", "--release", "-p", "ed-clm-wasm", "--target", "wasm32-unknown-unknown"])?;
    let dir = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".to_owned());
    let built = format!("{dir}/wasm32-unknown-unknown/release/ed_clm_wasm.wasm");
    run("wasm-bindgen", &["--target", "web", "--out-dir", "shell/pkg", &built])?;
    // And the small program that checks spelling, fetched only where spelling is checked.
    run(&cargo, &["build", "--release", "-p", "ed-spell-wasm", "--target", "wasm32-unknown-unknown"])?;
    let built = format!("{dir}/wasm32-unknown-unknown/release/ed_spell_wasm.wasm");
    run("wasm-bindgen", &["--target", "web", "--out-dir", "shell/spell-pkg", &built])
}

/// Drive the built editor in a real browser: type, click, pick, and look at what is drawn. Needs `uv`;
/// it fetches Playwright, which needs its Chromium (`playwright install chromium`).
fn web_test() -> Result<(), String> {
    run("uv", &["run", "--with", PLAYWRIGHT, "python3", "tools/web/test.py"])
}

/// The same checks in Firefox, where Playwright brings it (`… playwright install firefox`).
fn firefox_test() -> Result<(), String> {
    run("uv", &["run", "--with", PLAYWRIGHT, "python3", "tools/web/test.py", "firefox"])
}

/// A user who does anything at random in each browser, from a few seeds: nothing may be thrown,
/// what was made must open again the same, and undone step by step must be the empty document.
fn monkey_test() -> Result<(), String> {
    for browser in ["chromium", "firefox", "webkit"] {
        for seed in ["1", "2", "3"] {
            run(
                "uv",
                &["run", "--with", PLAYWRIGHT, "python3", "tools/web/monkey.py", browser, seed, "400"],
            )?;
        }
    }
    Ok(())
}

/// The same checks in the engine Safari is built on, as far as they can be driven there: composing
/// and fingers are driven through Chromium's own tools and are left out. Needs that engine as
/// Playwright brings it (`uv run --with playwright==… playwright install webkit`).
fn webkit_test() -> Result<(), String> {
    run("uv", &["run", "--with", PLAYWRIGHT, "python3", "tools/web/test.py", "webkit"])
}

/// Two browser pages writing one document through the server. Needs what `web-test` needs.
fn sync_test() -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    run(&cargo, &["build", "-p", "ed-clm-server", "-p", "ed-clm-migrate"])?;
    let dir = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".to_owned());
    let (server, migrate) = (format!("{dir}/debug/ed-clm-server"), format!("{dir}/debug/ed-clm-migrate"));
    run("uv", &["run", "--with", PLAYWRIGHT, "python3", "tools/web/sync.py", &server, &migrate])
}

/// Pages writing together with no server, faked around `shell/peers.js`: none speaks, writes or opens a
/// path as another. Needs `node`.
fn peers_test() -> Result<(), String> {
    run("node", &["tools/web/peers.mjs"])
}

/// Write the contract example as a PDF and check the file with tools from outside: its pages, the text
/// that can be read out of it, its first page as a picture. Needs `qpdf`, `pdftotext`, `pdftoppm`, `uv`.
fn pdf_test() -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let dir = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".to_owned());
    let out = format!("{dir}/contract.pdf");
    run(&cargo, &["run", "-q", "-p", "ed-product-clm", "--example", "pdf", "--", &out])?;
    run("uv", &["run", "--with", "pillow", "python3", "tools/pdf/test.py", &out])
}

/// Write the contract example as a Word file and check the file from outside: its parts read as zip
/// and XML, and — where `LibreOffice` is at hand — opened and printed. Then the same of a document
/// whose sections and even pages have heads and feet of their own, its PDF too. Needs `python3`.
fn docx_test() -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let dir = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".to_owned());
    let out = format!("{dir}/contract.docx");
    run(&cargo, &["run", "-q", "-p", "ed-product-clm", "--example", "pdf", "--", &out])?;
    run("python3", &["tools/docx/test.py", &out])?;
    let (pdf, docx) = (format!("{dir}/ends.pdf"), format!("{dir}/ends.docx"));
    for out in [&pdf, &docx] {
        run(&cargo, &["run", "-q", "-p", "ed-product-clm", "--example", "ends", "--", out])?;
    }
    run("python3", &["tools/docx/ends.py", &pdf, &docx])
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

    /// The crates one crate depends on, each with its kind.
    type Needs<'a> = &'a [(&'a str, Option<&'a str>)];

    fn package(name: &str, dependencies: Needs<'_>) -> serde_json::Value {
        let dependencies: Vec<_> =
            dependencies.iter().map(|(name, kind)| json!({ "name": name, "kind": kind })).collect();
        json!({ "name": name, "dependencies": dependencies })
    }

    /// Every listed crate with no dependencies, but for the ones given here.
    fn workspace(given: &[(&str, Needs<'_>)]) -> serde_json::Value {
        let packages: Vec<_> = LAYERS
            .iter()
            .map(|(name, ..)| {
                let found = given.iter().find(|(crate_name, _)| crate_name == name);
                package(name, found.map_or(&[], |(_, dependencies)| dependencies))
            })
            .collect();
        json!({ "packages": packages })
    }

    #[test]
    fn accepts_the_allowed_graph() {
        let metadata = workspace(&[
            ("ed-model", &[("ed-base", None), ("proptest", Some("dev"))]),
            ("ed-text", &[("ed-base", None), ("harfrust", None)]),
            ("ed-engine", &[("ed-api", None), ("ed-model", None), ("ed-sync", Some("dev"))]),
            ("ed-plugin-document", &[("ed-api", None), ("ed-plugin-paragraph", None)]),
        ]);
        assert_eq!(violations(&metadata), Vec::<String>::new());
    }

    #[test]
    fn rejects_an_external_dependency_in_the_model() {
        assert_eq!(
            violations(&workspace(&[("ed-model", &[("serde", None)])])),
            ["ed-model: dependency on serde is not allowed"]
        );
    }

    #[test]
    fn rejects_an_upward_dependency() {
        let metadata = workspace(&[("ed-base", &[("ed-model", None)])]);
        assert_eq!(violations(&metadata), ["ed-base: dependency on ed-model is not allowed"]);
    }

    #[test]
    fn rejects_a_plugin_that_reaches_past_the_plugin_surface() {
        let metadata = workspace(&[("ed-plugin-marks", &[("ed-api", None), ("ed-model", None)])]);
        assert_eq!(violations(&metadata), ["ed-plugin-marks: dependency on ed-model is not allowed"]);
    }

    #[test]
    fn rejects_an_unlisted_crate() {
        let mut metadata = workspace(&[]);
        let packages = metadata.get_mut("packages").and_then(|p| p.as_array_mut());
        if let Some(packages) = packages {
            packages.push(package("ed-surprise", &[]));
        }
        assert_eq!(violations(&metadata), ["ed-surprise: not listed in LAYERS (tools/xtask/src/main.rs)"]);
    }
}
