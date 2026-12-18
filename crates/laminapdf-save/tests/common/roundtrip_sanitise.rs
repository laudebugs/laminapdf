//! The sanitiser's cases: every file of `fixtures/sanitise/` sanitised whole, and the files
//! with hidden content stripped of that alone, which must look as they did, but where a cover
//! over hidden text gave way to a box over the gap it left.
#![allow(
    unreachable_pub,
    reason = "shared by the tests and the `roundtrip` example, as `tests/common` helpers are"
)]
#![allow(clippy::unwrap_used, reason = "test support: a panic is a test failure")]

use std::collections::BTreeSet;
use std::path::Path;

use laminapdf_cos::OpenOptions;
use laminapdf_ops::{Document, KeptKind, Op, Origin, RemovedKind, Sanitise, SanitiseReport, StripHiddenContent};
use laminapdf_save::{Save, SaveMode, SaveOptions};
use serde_json::json;

use super::roundtrip::{Suite, facts};

/// Every file of `fixtures/sanitise/`.
const FIXTURES: [&str; 9] = [
    "hidden-everything",
    "only-annotations",
    "only-attachments",
    "only-hidden",
    "only-metadata",
    "only-scripts",
    "sanitise-clean",
    "xfa-dynamic",
    "xfa-static",
];

/// The ones that hide content: what a viewer shows of them doesn't change when it goes, but where
/// a cover over hidden text gives way to a box over its gap.
const HIDING: [&str; 2] = ["hidden-everything", "only-hidden"];

/// The ones with comments to see, which a whole sanitise takes: those outputs look different.
const COMMENTED: [&str; 2] = ["hidden-everything", "only-annotations"];

/// Every case, into `suite`. Lamina reopens each output with the pages and rotations it had,
/// unrepaired; the tools check it like any other, and pdf.js draws beside its source
/// (`looks_like`) each one that loses nothing a viewer shows: the files stripped of hidden
/// content, and the whole sanitises of the files without comments.
pub fn sanitised(root: &Path, suite: &mut Suite) {
    let all = FIXTURES.map(|name| (name, "all", Op::from(Sanitise::all())));
    let hidden = HIDING.map(|name| (name, "hidden", Op::from(StripHiddenContent::new())));
    for (name, case, op) in all.into_iter().chain(hidden) {
        let id = format!("sanitise-{case}-{name}");
        let source = format!("sanitise/{name}.pdf");
        let path = root.join("fixtures").join(&source);
        let mut doc = Document::open(std::fs::read(&path).unwrap(), OpenOptions::default()).unwrap();
        let applied = match doc.apply_all(Origin::Local, [op]) {
            Ok(applied) => applied,
            Err(e) => {
                suite
                    .failures
                    .push(format!("{id}: lamina refused the edit: {}", e.code()));
                continue;
            }
        };
        let redrawn = applied.sanitised.as_ref().map(redrawn).unwrap_or_default();
        let (pages, rotations, info, _) = facts(&doc);
        let mut output = Vec::new();
        let options = SaveOptions::new().with_mode(SaveMode::FullRewrite);
        let report = match doc.save(&mut output, &options) {
            Ok(report) => report,
            Err(e) => {
                suite
                    .failures
                    .push(format!("{id}: lamina refused the save: {}", e.code()));
                continue;
            }
        };
        suite.saved += 1;
        let reopened = laminapdf_model::Document::open(output.clone(), OpenOptions::default()).unwrap();
        let (got, got_rotations, _, _) = facts(&reopened);
        if (got, &got_rotations) != (pages, &rotations) || reopened.was_repaired() {
            suite.failures.push(format!(
                "{id}: lamina reopened {got} pages turned {got_rotations:?} (repaired {}), expected {pages} turned {rotations:?}",
                reopened.was_repaired()
            ));
        }
        let file = format!("{id}.pdf");
        suite.manifest.push(json!({
            "file": &file,
            "source": source,
            "mode": format!("{:?}", report.mode()),
            "pages": pages,
            "rotations": rotations,
            "title": info.first(),
            "info": null,
            "encrypted": false,
            "direct_info": matches!(reopened.trailer().get("Info"), Some(laminapdf_cos::Object::Dict(_))),
            "invalidated": 0,
            "looks_like": (case == "hidden" || !COMMENTED.contains(&name)).then_some(&path),
            "redrawn": redrawn,
        }));
        suite.outputs.push((file, output));
    }
}

/// The pages (0-based) where covered text went with its cover, which a box as wide as the gap
/// the text left replaces: those look different by design. A page that kept the cover (and
/// lists `covered-text-width`) looks as it did.
fn redrawn(report: &SanitiseReport) -> Vec<u32> {
    let kept: BTreeSet<u32> = report
        .hidden_kept
        .iter()
        .filter(|k| k.kind == KeptKind::CoveredTextWidth)
        .filter_map(|k| k.index)
        .collect();
    let covered: BTreeSet<u32> = report
        .hidden_content
        .iter()
        .filter(|r| r.kind == RemovedKind::HiddenText && r.subtype.as_deref() == Some("covered"))
        .filter_map(|r| r.index)
        .collect();
    covered.difference(&kept).copied().collect()
}
