//! Byte goldens for the form tests: a file compared with one under `fixtures/`, which
//! `UPDATE_GOLDEN=1` rewrites. Each test file declares it with `#[path = "common/golden.rs"]`.

use laminapdf_test_fixtures::fixtures_dir;

/// Compares `bytes` with `fixtures/<dir>/<name>`; `UPDATE_GOLDEN=1` rewrites it.
pub(crate) fn check(dir: &str, name: &str, bytes: &[u8]) {
    let golden = fixtures_dir().join(dir).join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(golden.parent().unwrap()).unwrap();
        std::fs::write(&golden, bytes).unwrap();
    }
    assert!(
        std::fs::read(&golden).unwrap() == bytes,
        "{} is stale: run with UPDATE_GOLDEN=1",
        golden.display()
    );
}
