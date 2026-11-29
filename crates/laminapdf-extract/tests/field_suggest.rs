//! Precision and recall of `suggest_fields` on `fixtures/forms/flat/` (todo E9d, E9 plan §10,
//! question 1): flat forms whose original fields are listed beside each file in `.labels.json`.
//! A suggestion is right when its kind matches an original field's and its box overlaps that
//! field's by an intersection over union of 0.5 or more; each field is matched once, best
//! overlap first.
//!
//! A date or signature suggestion is a text field with a refinement, and a combo or list box is
//! drawn as a text box, so each counts as right for a text field: the kinds the labels can say
//! are the original field types, which has no date or signature text field.
//!
//! The scores are reported and asserted for each source apart, because the whole set flatters
//! them: the four forms Lamina PDF drew (and tuned the rules on) score 1.00, so third-party forms
//! are what says how well the rules do. The thresholds in `src/forms/` were tuned on every form
//! but the one in `held-out/`, which no rule was fitted to; its score is the honest one for a form
//! the rules haven't seen. Each floor below is the measured number rounded down to two places (the IRS recall, 0.7399, prints as 0.740 and has the floor 0.73).
#![expect(clippy::unwrap_used, clippy::indexing_slicing, reason = "test code")]

use std::path::Path;

use laminapdf_extract::{FieldSuggestion, SuggestedKind, suggest_fields};
use laminapdf_model::{Document, OpenOptions};
use laminapdf_syntax::CancelToken;
use laminapdf_test_fixtures::fixtures_dir;

const MIN_PRECISION: f64 = 0.85;
const MIN_RECALL: f64 = 0.70;
const MIN_IOU: f64 = 0.5;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Tally {
    suggested: usize,
    labelled: usize,
    matched: usize,
}

impl Tally {
    fn precision(self) -> f64 {
        ratio(self.matched, self.suggested)
    }

    fn recall(self) -> f64 {
        ratio(self.matched, self.labelled)
    }
}

fn ratio(a: usize, b: usize) -> f64 {
    if b == 0 {
        1.0
    } else {
        f64::from(u32::try_from(a).unwrap()) / f64::from(u32::try_from(b).unwrap())
    }
}

struct Label {
    kind: String,
    rect: [f64; 4],
}

fn iou(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = w * h;
    let union = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - inter;
    if union > 0.0 { inter / union } else { 0.0 }
}

/// The label kind a suggestion of `kind` counts for.
fn counts_for(kind: SuggestedKind) -> &'static str {
    match kind {
        SuggestedKind::Text | SuggestedKind::Date | SuggestedKind::Signature => "text",
        SuggestedKind::CheckBox => "checkbox",
        SuggestedKind::Radio => "radio",
        _ => "other",
    }
}

fn label_kind(kind: &str) -> &str {
    if kind == "choice" { "text" } else { kind }
}

/// Matches `suggestions` to `labels` one to one, best overlap first.
fn score(suggestions: &[FieldSuggestion], labels: &[Label]) -> Tally {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, s) in suggestions.iter().enumerate() {
        let r = [s.rect.x0.get(), s.rect.y0.get(), s.rect.x1.get(), s.rect.y1.get()];
        for (j, l) in labels.iter().enumerate() {
            let value = iou(&r, &l.rect);
            if value >= MIN_IOU && counts_for(s.kind) == label_kind(&l.kind) {
                pairs.push((value, i, j));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut used_s, mut used_l) = (vec![false; suggestions.len()], vec![false; labels.len()]);
    let mut matched = 0;
    for (_, i, j) in pairs {
        if !used_s[i] && !used_l[j] {
            used_s[i] = true;
            used_l[j] = true;
            matched += 1;
        }
    }
    if std::env::var_os("FIELD_SUGGEST_VERBOSE").is_some() {
        for (i, s) in suggestions.iter().enumerate().filter(|(i, _)| !used_s[*i]) {
            let r = [s.rect.x0.get(), s.rect.y0.get(), s.rect.x1.get(), s.rect.y1.get()];
            eprintln!(
                "    extra {i} {:?} {:?} {:?} {r:.0?} {:?}",
                s.kind, s.reason, s.label, s.group
            );
        }
        for l in labels.iter().enumerate().filter(|(j, _)| !used_l[*j]).map(|(_, l)| l) {
            eprintln!("    missed {} {:.0?}", l.kind, l.rect);
        }
    }
    Tally {
        suggested: suggestions.len(),
        labelled: labels.len(),
        matched,
    }
}

fn labels(dir: &Path, name: &str) -> Vec<Vec<Label>> {
    let text = std::fs::read_to_string(dir.join(format!("{name}.labels.json"))).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| {
            page["fields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| {
                    let r = f["rect"].as_array().unwrap();
                    Label {
                        kind: f["kind"].as_str().unwrap().to_owned(),
                        rect: [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap()),
                    }
                })
                .collect()
        })
        .collect()
}

fn forms(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let path = e.unwrap().path();
            (path.extension()? == "pdf").then(|| path.file_stem().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names
}

fn evaluate(name: &str, dir: &Path) -> Tally {
    let doc = Document::open(
        std::fs::read(dir.join(format!("{name}.pdf"))).unwrap(),
        OpenOptions::default(),
    )
    .unwrap();
    let mut total = Tally::default();
    for (page, expected) in labels(dir, name).iter().enumerate() {
        let found = suggest_fields(&doc, page, &CancelToken::new()).unwrap();
        let t = score(&found, expected);
        if std::env::var_os("FIELD_SUGGEST_VERBOSE").is_some() {
            eprintln!("  {name} p{page}: {t:?}");
        }
        add(&mut total, t);
    }
    total
}

/// Which source a flat form is from.
fn source(name: &str) -> &'static str {
    match name {
        "sba-413" => "sba",
        n if n.starts_with("irs-") => "irs",
        _ => "own",
    }
}

fn add(total: &mut Tally, t: Tally) {
    total.suggested += t.suggested;
    total.labelled += t.labelled;
    total.matched += t.matched;
}

fn report(group: &str, t: Tally) {
    eprintln!(
        "== {group}: precision {:.3}, recall {:.3} {t:?}",
        t.precision(),
        t.recall()
    );
}

/// A source's floors: the measured precision and recall, rounded down to two places.
fn at_least(group: &str, t: Tally, precision: f64, recall: f64) {
    assert!(
        t.precision() >= precision,
        "{group}: precision {:.3} < {precision}",
        t.precision()
    );
    assert!(t.recall() >= recall, "{group}: recall {:.3} < {recall}", t.recall());
}

#[test]
fn the_rules_meet_the_targets_on_the_labelled_set_and_each_source_keeps_its_floor() {
    let dir = fixtures_dir().join("forms/flat");
    let (mut all, mut own, mut sba, mut irs) = (Tally::default(), Tally::default(), Tally::default(), Tally::default());
    for name in forms(&dir) {
        let t = evaluate(&name, &dir);
        eprintln!("{name}: precision {:.2}, recall {:.2} {t:?}", t.precision(), t.recall());
        add(&mut all, t);
        match source(&name) {
            "sba" => add(&mut sba, t),
            "irs" => add(&mut irs, t),
            _ => add(&mut own, t),
        }
    }
    let mut third = sba;
    add(&mut third, irs);
    for (group, t) in [
        ("all", all),
        ("own", own),
        ("third-party", third),
        ("sba", sba),
        ("irs", irs),
    ] {
        report(group, t);
    }
    // The targets as the plan states them, on the whole set.
    assert!(all.precision() >= MIN_PRECISION, "precision {:.3}", all.precision());
    assert!(all.recall() >= MIN_RECALL, "recall {:.3}", all.recall());
    // Each source's own floor.
    at_least("own", own, 1.0, 1.0);
    at_least("sba", sba, 0.93, 0.95);
    at_least("irs", irs, 0.76, 0.73);
    at_least("third-party", third, 0.84, 0.84);
}

/// A form no rule was tuned on: reported, with a floor at what it measured, so a change that
/// makes unseen forms worse is seen.
#[test]
fn a_form_the_rules_were_not_tuned_on_keeps_its_measured_score() {
    let dir = fixtures_dir().join("forms/flat/held-out");
    let mut held = Tally::default();
    for name in forms(&dir) {
        let t = evaluate(&name, &dir);
        eprintln!("{name}: precision {:.2}, recall {:.2} {t:?}", t.precision(), t.recall());
        add(&mut held, t);
    }
    report("held-out", held);
    at_least("held-out", held, 0.72, 0.75);
}
