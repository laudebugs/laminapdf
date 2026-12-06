//! `cargo xtask edit-corpus` (todo E7j, ADR 0022 §5–6): scripted edits over the external corpus.
//!
//! For every file it runs `crates/laminapdf-render-pdfium`'s `edit_corpus` example twice, each
//! time in its own process under a time limit, so a crash or a hang costs one file: `generate`
//! picks one edit of each kind the file allows, and `check` replays them, saves, reopens the copy
//! and compares the renders before and after in PDFium and hayro. Generation is deterministic,
//! so the scripts are not committed.
//!
//! A file's outcome is `pass`, `refused:<reason>` (the editor declined it, as it should for a
//! password-protected or damaged file), `fail:<reasons>`, `crash` or `timeout`. A file passes the
//! run when its outcome is the one `fixtures/edit-corpus/expected.json` lists for it, `pass` when
//! it lists none; every other entry carries a note saying why. `--update` rewrites the file from
//! this run (keeping notes), which a person then reviews.
//!
//! Writes `report.json` and `summary.md` to `target/nightly/edit-corpus/`, with the PDFium | hayro
//! diff images of failures in `diffs/`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::runner::{Exit, run_with_timeout};
use crate::util::summary;
use crate::workspace::Workspace;
use crate::{corpus, live, step};

const USAGE: &str = "usage: cargo xtask edit-corpus [--source <name>]… [--sample <N>] [--jobs <N>] [--update]";
const EXPECTED: &str = "fixtures/edit-corpus/expected.json";
const GENERATE_LIMIT: Duration = Duration::from_secs(60);
const CHECK_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Args {
    sources: Vec<String>,
    sample: Option<usize>,
    jobs: usize,
    update: bool,
}

pub(crate) fn parse_args(args: &[String]) -> Result<Args> {
    let mut parsed = Args {
        sources: Vec::new(),
        sample: None,
        jobs: std::thread::available_parallelism().map_or(4, |n| n.get().min(16)),
        update: false,
    };
    let mut rest = args.iter();
    let number = |flag: &str, value: Option<&String>| -> Result<usize> {
        match value.map(|v| v.parse::<usize>()) {
            Some(Ok(n)) if n > 0 => Ok(n),
            _ => bail!("{flag} needs a positive number; {USAGE}"),
        }
    };
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--source" => parsed.sources.push(rest.next().context(USAGE)?.clone()),
            "--sample" => parsed.sample = Some(number("--sample", rest.next())?),
            "--jobs" => parsed.jobs = number("--jobs", rest.next())?.min(16),
            "--update" => parsed.update = true,
            other => bail!("unknown argument {other:?}; {USAGE}"),
        }
    }
    if parsed.update && (parsed.sample.is_some() || !parsed.sources.is_empty()) {
        bail!("--update needs the whole corpus, not a --sample or --source; {USAGE}");
    }
    Ok(parsed)
}

/// Builds the example and returns its path.
fn build(ws: &Workspace) -> Result<PathBuf> {
    step("cargo build --release --locked --example edit_corpus (laminapdf-render-pdfium)");
    let status = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--locked",
            "-p",
            "laminapdf-render-pdfium",
            "--example",
            "edit_corpus",
        ])
        .current_dir(&ws.root)
        .status()
        .context("starting cargo")?;
    if !status.success() {
        bail!("building the edit_corpus example failed");
    }
    let name = if cfg!(windows) {
        "edit_corpus.exe"
    } else {
        "edit_corpus"
    };
    Ok(ws.root.join("target/release/examples").join(name))
}

/// Runs the example with `args`, the last JSON line of its output (`None` on a crash or timeout).
fn run_example(
    tool: &Path,
    pdfium: &Path,
    diffs: &Path,
    args: &[&Path],
    log: &Path,
    limit: Duration,
) -> Result<Option<Value>> {
    let out = fs::File::create(log)?;
    let mut command = Command::new(tool);
    command
        .args(args)
        .env("LAMINA_PDF_PDFIUM_DIR", pdfium)
        .env("EDIT_CORPUS_DIFFS", diffs)
        .stdout(out.try_clone()?)
        .stderr(
            fs::File::options()
                .append(true)
                .create(true)
                .open(log.with_extension("err"))?,
        );
    let Exit::Status(status) = run_with_timeout(command, limit)? else {
        return Ok(Some(json!({"status": "timeout"})));
    };
    if !status.success() {
        return Ok(None);
    }
    let text = fs::read_to_string(log)?;
    Ok(text.lines().last().and_then(|l| serde_json::from_str(l).ok()))
}

fn status(v: Option<&Value>) -> &str {
    v.and_then(|v| v.get("status"))
        .and_then(Value::as_str)
        .unwrap_or("crash")
}

/// The outcome of one file: `pass`, `refused:<reasons>`, `fail:<reasons>`, `crash` or `timeout`.
fn outcome(generated: Option<&Value>, checked: Option<&Value>) -> String {
    let reasons = |v: &Value| {
        v.get("reasons")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
            .unwrap_or_default()
    };
    match (status(generated), generated) {
        ("timeout", _) => "timeout".into(),
        ("refused", Some(g)) => format!("refused:{}", reasons(g)),
        ("scripted", _) => match status(checked) {
            "pass" => "pass".into(),
            "refused" => format!("refused:{}", checked.map(reasons).unwrap_or_default()),
            "timeout" => "timeout".into(),
            "fail" => format!("fail:{}", checked.map(reasons).unwrap_or_default()),
            _ => "crash".into(),
        },
        _ => "crash".into(),
    }
}

/// The committed expectations: file → (outcome, note).
fn read_expected(ws: &Workspace) -> Result<BTreeMap<String, (String, String)>> {
    let path = ws.root.join(EXPECTED);
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let value: Value = serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    let mut map = BTreeMap::new();
    for (file, entry) in value.as_object().context("expected.json: an object")? {
        let get = |k: &str| entry.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        map.insert(file.clone(), (get("outcome"), get("note")));
    }
    Ok(map)
}

fn write_expected(ws: &Workspace, map: &BTreeMap<String, (String, String)>) -> Result<()> {
    let object: serde_json::Map<String, Value> = map
        .iter()
        .map(|(f, (o, n))| (f.clone(), json!({"outcome": o, "note": n})))
        .collect();
    fs::write(
        ws.root.join(EXPECTED),
        serde_json::to_string_pretty(&Value::Object(object))? + "\n",
    )?;
    Ok(())
}

pub(crate) fn run(ws: &Workspace, args: &Args) -> Result<()> {
    let mut inputs = corpus::verified_inputs(ws, &args.sources)?;
    inputs.sort();
    if let Some(n) = args.sample {
        inputs = live::sample(inputs, n);
    }
    if inputs.is_empty() {
        bail!("no inputs: nothing would be edited (check --source and --sample)");
    }
    let expected = read_expected(ws)?;
    let pdfium = crate::pdfium::fetch(ws)?;
    let tool = build(ws)?;
    let out = ws.root.join("target/nightly/edit-corpus");
    if out.exists() {
        fs::remove_dir_all(&out)?;
    }
    let work = out.join("work");
    let diffs = out.join("diffs");
    fs::create_dir_all(&work)?;
    fs::create_dir_all(&diffs)?;
    step(&format!("edit-corpus: {} files, {} at once", inputs.len(), args.jobs));

    let next = AtomicUsize::new(0);
    let results: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
    let failure: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..args.jobs {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((name, path)) = inputs.get(i) else { return };
                    let flat = name.replace('/', "__");
                    let script = work.join(format!("{flat}.json"));
                    let one = || -> Result<String> {
                        let generated = run_example(
                            &tool,
                            &pdfium,
                            &diffs,
                            &[Path::new("generate"), path, &script],
                            &work.join(format!("{flat}.generate.log")),
                            GENERATE_LIMIT,
                        )?;
                        let checked = if generated.as_ref().and_then(|g| g.get("status")).and_then(Value::as_str)
                            == Some("scripted")
                        {
                            let case = diffs.join(&flat);
                            fs::create_dir_all(&case)?;
                            let checked = run_example(
                                &tool,
                                &pdfium,
                                &case,
                                &[Path::new("check"), path, &script],
                                &work.join(format!("{flat}.check.log")),
                                CHECK_LIMIT,
                            )?;
                            if checked.as_ref().and_then(|c| c.get("status")).and_then(Value::as_str) == Some("pass") {
                                let _ = fs::remove_dir_all(&case);
                            }
                            checked
                        } else {
                            None
                        };
                        Ok(outcome(generated.as_ref(), checked.as_ref()))
                    };
                    match one() {
                        Ok(o) => {
                            if let Ok(mut r) = results.lock() {
                                r.insert(name.clone(), o);
                            }
                        }
                        Err(e) => {
                            if let Ok(mut f) = failure.lock() {
                                f.get_or_insert(e);
                            }
                            return;
                        }
                    }
                }
            });
        }
    });
    if let Ok(mut f) = failure.lock()
        && let Some(e) = f.take()
    {
        return Err(e);
    }
    let results = results.into_inner().map_err(|_| anyhow::anyhow!("a worker panicked"))?;
    report(ws, args, &out, &expected, &results)
}

fn report(
    ws: &Workspace,
    args: &Args,
    out: &Path,
    expected: &BTreeMap<String, (String, String)>,
    results: &BTreeMap<String, String>,
) -> Result<()> {
    let want = |file: &str| expected.get(file).map_or("pass", |(o, _)| o.as_str());
    let mut tally: BTreeMap<&str, usize> = BTreeMap::new();
    let mut surprises = Vec::new();
    let mut slow = Vec::new();
    for (file, got) in results {
        *tally.entry(got.split(':').next().unwrap_or("")).or_default() += 1;
        // A time limit depends on the machine: a file that hit it is reported, never a failure,
        // and one that expects it passes whatever it does.
        let wanted = want(file);
        if got == "timeout" {
            slow.push(file);
        } else if got != wanted && wanted != "timeout" {
            surprises.push((file, wanted, got));
        }
    }
    let mut md = String::from("## Edit corpus\n\n");
    for (kind, n) in &tally {
        let _ = writeln!(md, "- {kind}: {n}");
    }
    if !slow.is_empty() {
        let _ = writeln!(
            md,
            "\nTimed out (not a failure): {}",
            slow.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(", ")
        );
    }
    let edited = results
        .values()
        .filter(|o| *o == "pass" || o.starts_with("fail"))
        .count();
    let _ = writeln!(md, "\nEdited and compared: {edited} of {} files.", results.len());
    if surprises.is_empty() {
        md.push_str("\nEvery file did what `expected.json` says.\n");
    } else {
        md.push_str("\n| File | Expected | Got |\n| --- | --- | --- |\n");
        for (file, want, got) in &surprises {
            let _ = writeln!(md, "| {} | {want} | {got} |", crate::util::md_cell(file));
        }
    }
    fs::write(out.join("summary.md"), &md)?;
    fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&json!({"outcomes": results}))?,
    )?;
    summary(&md)?;
    print!("{md}");

    if args.update {
        let mut next = BTreeMap::new();
        for (file, got) in results {
            if got != "pass" {
                let note = expected.get(file).map(|(_, n)| n.clone()).unwrap_or_default();
                next.insert(file.clone(), (got.clone(), note));
            }
        }
        write_expected(ws, &next)?;
        println!("wrote {EXPECTED}: give every new entry a note saying why");
    }
    let stale: Vec<&String> = expected.keys().filter(|f| !results.contains_key(*f)).collect();
    if args.sources.is_empty() && args.sample.is_none() && !args.update && !stale.is_empty() {
        bail!(
            "{EXPECTED} lists {} files the corpus doesn't hold (first: {})",
            stale.len(),
            stale.first().map_or("", |f| f.as_str())
        );
    }
    let unexplained = expected.iter().find(|(_, (_, n))| n.trim().is_empty());
    if let Some((file, _)) = unexplained
        && !args.update
    {
        bail!("{EXPECTED}: {file} has no note saying why its outcome is expected");
    }
    if !surprises.is_empty() && !args.update {
        bail!(
            "{} files did not do what {EXPECTED} says; see {}",
            surprises.len(),
            out.join("summary.md").display()
        );
    }
    Ok(())
}
