//! `cargo xtask check redaction`: the redaction engine behind its compiler `cfg` (E12 plan §7).
//! `ApplyRedactions` and the text rewrite it uses build only with
//! `RUSTFLAGS="--cfg laminapdf_unstable_redaction"` until redaction is complete, so no other check compiles them:
//! this one runs clippy (native and `wasm32`) and the tests of `laminapdf-content` and
//! `laminapdf-ops` with the flag, in a target directory of its own so the flag doesn't
//! invalidate the main one's build.

use anyhow::Result;

use crate::workspace::Workspace;
use crate::{WASM_TARGET, run_env, step};

/// The flag that builds the gated engine.
const FLAGS: &str = "--cfg laminapdf_unstable_redaction";

/// The crates the gated engine lives in.
const CRATES: [&str; 4] = ["-p", "laminapdf-content", "-p", "laminapdf-ops"];

pub(crate) fn check(ws: &Workspace) -> Result<()> {
    step("redaction: clippy and tests of the gated engine (--cfg laminapdf_unstable_redaction)");
    let target = ws.target_dir.join("redaction");
    let target = target.to_string_lossy().into_owned();
    let env = [("RUSTFLAGS", FLAGS), ("CARGO_TARGET_DIR", target.as_str())];
    let mut native = vec![
        "clippy",
        "--locked",
        "--all-targets",
        "--features",
        "laminapdf-ops/content-edit",
    ];
    native.extend(CRATES);
    native.extend(["--", "-D", "warnings"]);
    run_env(&ws.root, "cargo", &native, &env)?;
    let mut wasm = vec![
        "clippy",
        "--locked",
        "--lib",
        "--target",
        WASM_TARGET,
        "--features",
        "laminapdf-ops/content-edit",
    ];
    wasm.extend(CRATES);
    wasm.extend(["--", "-D", "warnings"]);
    run_env(&ws.root, "cargo", &wasm, &env)?;
    let nextest = crate::doctor::cargo_nextest();
    let probe = nextest.probe(ws);
    let mut tests = if crate::use_nextest(&probe) {
        vec!["nextest", "run", "--locked", "--features", "laminapdf-ops/content-edit"]
    } else {
        vec!["test", "--locked", "--features", "laminapdf-ops/content-edit"]
    };
    tests.extend(CRATES);
    run_env(&ws.root, "cargo", &tests, &env)
}
