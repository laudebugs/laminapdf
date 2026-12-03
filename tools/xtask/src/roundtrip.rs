//! `cargo xtask roundtrip [--tools pdfjs,pdfium,qpdf]` (ADR 0018 tier 7; todo B3c): lamina
//! saves every fixture × proving op × mode (laminapdf-save's `roundtrip` example, which also
//! reopens each output in lamina and checks the planner's decisions), then each output is
//! checked by `qpdf --check`, pdf.js (`tools/roundtrip/pdfjs.mjs`, which also draws the files
//! stripped of hidden content beside their sources) and `PDFium`
//! (`tools/roundtrip/pdfium.py`, pypdfium2) against the manifest the example wrote.
//!
//! Needs qpdf on `PATH`, Node with pdf.js (`$LAMINA_PDF_PDFJS`, the path to a `pdfjs-dist` folder,
//! else `tools/roundtrip/node_modules/pdfjs-dist`, installed with npm from
//! `tools/roundtrip/package.json` when missing) and Python with pypdfium2
//! (`tools/roundtrip/requirements.txt`; `$LAMINA_PDF_PYTHON` or `python3`). The outputs, the
//! manifest, `versions.json` (every tool's version, for reproducing a failure) and
//! `summary.json` (the counts and each tool's result, [`Summary`], which `cargo xtask proof`
//! reads; written even when a tool fails) are in `target/xtask/roundtrip/`.

use std::fs;
use std::path::Path;
use std::process::Command;

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::doctor::QPDF_VERSION;
use crate::workspace::Workspace;
use crate::{run, step};

/// Where the suite writes, relative to the workspace root.
pub(crate) const OUT_DIR: &str = "target/xtask/roundtrip";

/// `target/xtask/roundtrip/summary.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Summary {
    /// Every case: fixture × op × mode, saved or refused.
    pub(crate) cases: u64,
    /// The cases lamina saved and reopened; each output is checked by the tools.
    pub(crate) saved: u64,
    /// The cases the save planner refused, as the suite expects.
    pub(crate) refused: u64,
    /// Each tool that ran, by name.
    pub(crate) tools: BTreeMap<String, ToolResult>,
}

/// One tool's check of every saved output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ToolResult {
    /// The version it reported, `None` when it couldn't be read.
    pub(crate) version: Option<String>,
    /// Whether every output passed.
    pub(crate) passed: bool,
}

/// The version string in a checker's version value: qpdf's line, or the `version` of the
/// JSON line pdf.js and `PDFium` print.
fn version_text(version: &Value) -> Option<String> {
    match version {
        Value::String(text) => Some(text.clone()),
        Value::Object(map) => map.get("version").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

/// The external tools, in the order they run.
pub(crate) const TOOLS: [&str; 3] = ["qpdf", "pdfjs", "pdfium"];

/// Parses `roundtrip [--tools a,b]`: the tools to run (default all of [`TOOLS`]).
pub(crate) fn parse_args(args: &[String]) -> Result<Vec<&'static str>> {
    match args {
        [] => Ok(TOOLS.to_vec()),
        [flag, list] if flag == "--tools" => list
            .split(',')
            .map(|t| {
                TOOLS
                    .into_iter()
                    .find(|known| *known == t.trim())
                    .with_context(|| format!("unknown tool {t:?}; tools: {}", TOOLS.join(", ")))
            })
            .collect(),
        _ => bail!("usage: cargo xtask roundtrip [--tools {}]", TOOLS.join(",")),
    }
}

/// Runs the suite with `tools`.
pub(crate) fn run_suite(ws: &Workspace, tools: &[&str]) -> Result<()> {
    let out = ws.root.join(OUT_DIR);
    if out.exists() {
        fs::remove_dir_all(&out).with_context(|| format!("removing {}", out.display()))?;
    }
    let out_arg = out.to_string_lossy().into_owned();
    run(
        &ws.root,
        "cargo",
        &[
            "run",
            "--locked",
            "-q",
            "-p",
            "laminapdf-save",
            "--example",
            "roundtrip",
            "--",
            &out_arg,
        ],
    )?;
    let manifest: Value = serde_json::from_str(&fs::read_to_string(out.join("manifest.json"))?)?;
    let cases = manifest
        .get("cases")
        .and_then(Value::as_array)
        .context("manifest without cases")?;
    let files: Vec<String> = cases
        .iter()
        .filter_map(|c| c.get("file").and_then(Value::as_str).map(str::to_owned))
        .collect();
    // The outputs lamina encrypted with a password (the setEncryption cases).
    let passwords: BTreeMap<String, String> = cases
        .iter()
        .filter_map(|c| {
            let file = c.get("file").and_then(Value::as_str)?;
            let password = c.get("password").and_then(Value::as_str)?;
            Some((file.to_owned(), password.to_owned()))
        })
        .collect();
    let count = |key: &str| {
        manifest
            .get(key)
            .and_then(Value::as_u64)
            .with_context(|| format!("manifest without {key}"))
    };
    let (saved, refused) = (count("saved")?, count("refused")?);
    let mut summary = Summary {
        cases: saved + refused,
        saved,
        refused,
        tools: BTreeMap::new(),
    };
    let mut versions = serde_json::Map::new();
    versions.insert("cases".to_owned(), json!(files.len()));
    let mut failed = Vec::new();
    for &tool in tools {
        // Each check reports the tool's version even when it fails, so a failure is
        // reproducible.
        let Checked { version, outcome } = match tool {
            "qpdf" => qpdf(&out, &files, &passwords),
            "pdfjs" => pdfjs(ws, &out),
            _ => pdfium(ws, &out),
        };
        summary.tools.insert(
            tool.to_owned(),
            ToolResult {
                version: version_text(&version),
                passed: outcome.is_ok(),
            },
        );
        versions.insert(tool.to_owned(), version);
        if let Err(e) = outcome {
            eprintln!("{tool}: {e:#}");
            failed.push(tool);
        }
    }
    fs::write(out.join("versions.json"), serde_json::to_string_pretty(&versions)?)?;
    fs::write(out.join("summary.json"), serde_json::to_string_pretty(&summary)? + "\n")?;
    step(&format!("versions: {}", serde_json::to_string(&versions)?));
    if !failed.is_empty() {
        bail!("round trip failed in: {}", failed.join(", "));
    }
    step(&format!(
        "round trip: {} outputs clean in lamina and {}",
        files.len(),
        tools.join(", ")
    ));
    Ok(())
}

/// What one tool's check found: its version (`null` when it couldn't be read) and whether
/// every output passed.
struct Checked {
    version: Value,
    outcome: Result<()>,
}

impl Checked {
    fn failed(version: Value, e: anyhow::Error) -> Self {
        Self {
            version,
            outcome: Err(e),
        }
    }
}

/// `qpdf --check` at the pinned version on `files` (relative to `dir`); exit status 0 only.
pub(crate) fn qpdf_check(dir: &Path, files: &[String]) -> Result<()> {
    qpdf(dir, files, &BTreeMap::new()).outcome
}

/// `qpdf --check` on every output, with its password when it has one; exit status 0 only (3,
/// warnings, is a failure too).
fn qpdf(out: &Path, files: &[String], passwords: &BTreeMap<String, String>) -> Checked {
    let version = match output("qpdf", &["--version"]) {
        Ok(text) => text.lines().next().unwrap_or_default().to_owned(),
        Err(e) => return Checked::failed(Value::Null, e),
    };
    let found = version.trim_start_matches("qpdf version ").trim();
    if found != QPDF_VERSION {
        return Checked::failed(
            json!(version),
            anyhow::anyhow!(
                "qpdf {found}, expected {QPDF_VERSION} (brew install qpdf, or a {QPDF_VERSION} release from https://github.com/qpdf/qpdf/releases)"
            ),
        );
    }
    step(&format!("qpdf --check on {} files", files.len()));
    let mut failures = Vec::new();
    for file in files {
        let mut command = Command::new("qpdf");
        if let Some(password) = passwords.get(file) {
            command.arg(format!("--password={password}"));
        }
        let result = match command.arg("--check").arg(out.join(file)).output() {
            Ok(result) => result,
            Err(e) => return Checked::failed(json!(version), anyhow::Error::new(e).context("running qpdf")),
        };
        if !result.status.success() {
            failures.push(format!(
                "{file}: {}\n{}{}",
                result.status,
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            ));
        }
    }
    let outcome = if failures.is_empty() {
        Ok(())
    } else {
        Err(anyhow::anyhow!(
            "{} file(s) failed `qpdf --check`:\n{}",
            failures.len(),
            failures.join("\n")
        ))
    };
    Checked {
        version: json!(version),
        outcome,
    }
}

/// pdf.js over the manifest.
fn pdfjs(ws: &Workspace, out: &Path) -> Checked {
    let tools = ws.root.join("tools/roundtrip");
    let dir = if let Some(dir) = std::env::var_os("LAMINA_PDF_PDFJS") {
        dir.into()
    } else {
        let dir = tools.join("node_modules/pdfjs-dist");
        if !dir.join("package.json").is_file()
            && let Err(e) = run(
                &tools,
                "npm",
                &["install", "--no-package-lock", "--no-audit", "--no-fund"],
            )
        {
            return Checked::failed(Value::Null, e);
        }
        dir
    };
    let script = tools.join("pdfjs.mjs");
    tool_report("node", &[script.as_os_str(), dir.as_os_str(), out.as_os_str()])
}

/// `PDFium` (pypdfium2) over the manifest.
fn pdfium(ws: &Workspace, out: &Path) -> Checked {
    let script = ws.root.join("tools/roundtrip/pdfium.py");
    tool_report(&crate::harness::python(), &[script.as_os_str(), out.as_os_str()])
}

/// Runs a checker that prints one JSON line `{ tool, version, …, failures }`. The line without
/// its failures is the version; the check fails when it lists failures, exits unsuccessfully
/// or prints no report.
fn tool_report(program: &str, args: &[&std::ffi::OsStr]) -> Checked {
    let shown: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    step(&format!("{program} {}", shown.join(" ")));
    let result = match Command::new(crate::program_path(program)).args(args).output() {
        Ok(result) => result,
        Err(e) => {
            return Checked::failed(
                Value::Null,
                anyhow::Error::new(e).context(format!("failed to start `{program}`; is it installed and on PATH?")),
            );
        }
    };
    let stdout = String::from_utf8_lossy(&result.stdout);
    let line = stdout.lines().last().unwrap_or_default();
    let Ok(mut report) = serde_json::from_str::<Value>(line) else {
        return Checked::failed(
            Value::Null,
            anyhow::anyhow!(
                "`{program}` printed no report ({}):\n{stdout}{}",
                result.status,
                String::from_utf8_lossy(&result.stderr)
            ),
        );
    };
    let failures = report
        .get("failures")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(map) = report.as_object_mut() {
        map.remove("failures");
    }
    let outcome = if failures.is_empty() && result.status.success() {
        Ok(())
    } else {
        let list: Vec<&str> = failures.iter().map(|f| f.as_str().unwrap_or_default()).collect();
        Err(anyhow::anyhow!(
            "{} failure(s) ({}):\n{}{}",
            list.len(),
            result.status,
            list.join("\n"),
            String::from_utf8_lossy(&result.stderr)
        ))
    };
    Checked {
        version: report,
        outcome,
    }
}

/// The stdout of `program args…`.
fn output(program: &str, args: &[&str]) -> Result<String> {
    let result = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("failed to start `{program}`; is it installed and on PATH?"))?;
    if !result.status.success() {
        bail!("`{program} {}` failed with {}", args.join(" "), result.status);
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn every_tool_runs_by_default() {
        assert_eq!(parse_args(&[]).unwrap(), TOOLS.to_vec());
    }

    #[test]
    fn tools_can_be_chosen() {
        assert_eq!(
            parse_args(&args(&["--tools", "qpdf,pdfium"])).unwrap(),
            ["qpdf", "pdfium"]
        );
    }

    #[test]
    fn version_text_should_read_qpdfs_line_and_the_checkers_json() {
        let checker = json!({"tool": "pdfjs", "version": "5.4.296", "files": 12});
        assert_eq!(
            [
                version_text(&json!("qpdf version 12.2.0")),
                version_text(&checker),
                version_text(&Value::Null)
            ],
            [Some("qpdf version 12.2.0".to_owned()), Some("5.4.296".to_owned()), None]
        );
    }

    #[test]
    fn an_unknown_tool_is_refused() {
        assert!(parse_args(&args(&["--tools", "mupdf"])).is_err());
    }
}
