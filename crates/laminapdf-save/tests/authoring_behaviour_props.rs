//! Property test (ADR 0018 tier 5) for the behaviour, calculation order and tab order ops (E9g,
//! ADR 0006 §3): over random sequences of setting and clearing a field's format, validation and
//! calculation, reordering the calculations and changing a page's tab order, each its own
//! transaction, undoing every step leaves the overlay empty and the next save byte-identical to
//! the base; redoing every step saves the bytes the applied document saved. The bases already hold
//! scripts, `/CO` and `/Tabs`, so steps change and clear entries the file had. An op the document
//! refuses is skipped. Seed fixed (`SEED`) so failures reproduce.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::fixture;
use common::save::{ModeSaves as _, editable};
use laminapdf_build::AnnotationAppearances;
use laminapdf_model::{FieldKind, UserSpaceRect};
use laminapdf_ops::{
    CalculateSpec, CreateField, Document, FieldSpec, FormatSpec, FunctionSpec, Op, Origin, SetCalculationOrder,
    SetFieldBehaviour, SetTabOrder, SpecialSpec, TabOrderSpec, ValidateSpec, WidgetSpec,
};
use laminapdf_save::SaveOptions;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

const SEED: u64 = 0xe9_9b_0a;

/// What a step does; `.0` picks the field or page the form has then.
#[derive(Debug, Clone)]
enum Step {
    /// A field made with the name, which may hold quotes, backslashes, Unicode and be long.
    Create(String),
    /// A format whose currency or pattern is the text.
    Format(usize, u8, String),
    ClearFormat(usize),
    Validate(usize, bool),
    ClearValidate(usize),
    Calculate(usize, u8),
    ClearCalculate(usize),
    Order(usize),
    Tabs(usize, u8),
}

/// Text the writer must quote: quotes, backslashes, line separators, controls, non-ASCII and long.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop_oneof![
            4 => prop::char::range('a', 'z'),
            2 => prop::sample::select(vec!['"', '\'', '\\', ' ', '\n', '\u{2028}', '\u{2029}', '\u{85}', '\u{202e}', 'é', '日', '\u{1f600}']),
        ],
        1..90,
    )
    .prop_map(|chars| chars.into_iter().collect())
}

fn step() -> impl Strategy<Value = Step> {
    (0usize..9, 0usize..32, 0u8..5, text()).prop_map(|(kind, at, which, text)| match kind {
        0 => Step::Create(text),
        1 => Step::Format(at, which, text),
        2 => Step::ClearFormat(at),
        3 => Step::Validate(at, which % 2 == 0),
        4 => Step::ClearValidate(at),
        5 => Step::Calculate(at, which),
        6 => Step::ClearCalculate(at),
        7 => Step::Order(at),
        _ => Step::Tabs(at, which),
    })
}

fn op(doc: &Document, step: &Step, n: usize) -> Option<Op> {
    let form = doc.form().unwrap();
    let texts: Vec<_> = form.fields.iter().filter(|f| f.kind == FieldKind::Text).collect();
    let pick = |at: usize| texts.get(at % texts.len().max(1)).copied();
    let pages: Vec<_> = doc.pages().unwrap().iter().map(|p| p.id().clone()).collect();
    let behaviour = |at: usize| pick(at).map(|f| SetFieldBehaviour::new(f.id.clone()));
    Some(match step {
        Step::Create(name) => {
            let y = 40.0 + 12.0 * f64::from(u32::try_from(n).unwrap());
            CreateField::new(
                format!("{name}{n}"),
                FieldSpec::text(),
                vec![WidgetSpec::new(
                    pages.first()?.clone(),
                    UserSpaceRect::from_corners(30.0, y, 230.0, y + 10.0),
                )],
            )
            .into()
        }
        Step::Format(at, which, text) => {
            let spec = match which {
                0 => FormatSpec::Number {
                    decimals: 2,
                    separator: None,
                    negative: None,
                    currency: Some(text.clone()),
                    prepend: true,
                },
                1 => FormatSpec::Percent {
                    decimals: 1,
                    separator: None,
                    prepend: false,
                },
                2 => FormatSpec::Date {
                    pattern: text.chars().take(128).collect(),
                },
                3 => FormatSpec::Time {
                    pattern: "h:MM tt".to_owned(),
                },
                _ => FormatSpec::Special { kind: SpecialSpec::Zip },
            };
            behaviour(*at)?.with_format(Some(spec)).into()
        }
        Step::ClearFormat(at) => behaviour(*at)?.with_format(None).into(),
        Step::Validate(at, bounded) => behaviour(*at)?
            .with_validate(Some(ValidateSpec::new(Some(0.0), bounded.then_some(100.0))))
            .into(),
        Step::ClearValidate(at) => behaviour(*at)?.with_validate(None).into(),
        Step::Calculate(at, which) => {
            let function = FunctionSpec::ALL.get(usize::from(*which) % 5).copied()?;
            // The names of every other field, long and odd ones included.
            let others: Vec<String> = texts
                .iter()
                .filter(|f| Some(f.id.clone()) != pick(*at).map(|p| p.id.clone()))
                .map(|f| f.name.clone())
                .collect();
            behaviour(*at)?
                .with_calculate(Some(CalculateSpec::new(function, others)))
                .into()
        }
        Step::ClearCalculate(at) => behaviour(*at)?.with_calculate(None).into(),
        Step::Order(at) => {
            let mut calculated = Vec::new();
            for f in &form.fields {
                if doc.calculates(f).unwrap() {
                    calculated.push(f.id.clone());
                }
            }
            let len = calculated.len().max(1);
            calculated.rotate_left(at % len);
            SetCalculationOrder::new(calculated).into()
        }
        Step::Tabs(at, which) => {
            let page = pages.get(at % pages.len().max(1))?.clone();
            let order = match which {
                0 => TabOrderSpec::Rows,
                1 => TabOrderSpec::Columns,
                2 => TabOrderSpec::Structure,
                _ => {
                    let mut widgets: Vec<laminapdf_model::AnnotId> = doc
                        .page_widgets(&page)
                        .unwrap()
                        .iter()
                        .map(|w| format!("a{}.0", w.widget.num).parse().unwrap())
                        .collect();
                    let len = widgets.len().max(1);
                    widgets.rotate_left(at % len);
                    TabOrderSpec::Custom { widgets }
                }
            };
            SetTabOrder::new(page, order).into()
        }
    })
}

fn open(name: &str) -> Document {
    editable(&fixture(name)).with_appearances(AnnotationAppearances)
}

fn saved(doc: &mut Document) -> Vec<u8> {
    let mut out = Vec::new();
    doc.save_incremental(&mut out, &SaveOptions::new()).unwrap();
    out
}

/// Applies the steps that the document accepts; how many that was.
fn run(doc: &mut Document, steps: &[Step]) -> usize {
    let mut applied = 0;
    for (n, s) in steps.iter().enumerate() {
        if let Some(op) = op(doc, s, n)
            && doc.apply_all(Origin::Local, [op]).is_ok()
        {
            applied += 1;
        }
    }
    applied
}

fn check(name: &str, steps: &[Step]) -> Result<(), TestCaseError> {
    let base = fixture(name);
    let mut doc = open(name);
    let applied = run(&mut doc, steps);
    // The same steps in a second document, saved: what the first must save again after undoing
    // and redoing them (a save stamps the document, so the first is not saved before).
    let mut twin = open(name);
    run(&mut twin, steps);
    let after = saved(&mut twin);
    for _ in 0..applied {
        doc.undo().unwrap();
    }
    prop_assert!(doc.overlay().is_empty(), "undo left changes in the overlay");
    prop_assert_eq!(saved(&mut doc), base, "the save after undoing is not the base");
    for _ in 0..applied {
        doc.redo().unwrap();
    }
    prop_assert_eq!(saved(&mut doc), after, "redo saved other bytes");
    Ok(())
}

#[test]
fn undo_leaves_the_overlay_empty_and_redo_saves_the_same_bytes() {
    // `scripts.pdf` holds every kind of script, `/CO` and a kid widget's own `/AA`; `tabs.pdf` a
    // `/Tabs` of each value and a structure tree; `invoice.pdf` a form with calculations.
    for name in [
        "forms/scripts.pdf",
        "forms/tabs.pdf",
        "forms/invoice.pdf",
        "forms/blank-page.pdf",
    ] {
        eprintln!("proptest seed: {SEED:#x}");
        let mut runner = TestRunner::new(Config {
            cases: 64,
            rng_seed: RngSeed::Fixed(SEED),
            failure_persistence: None,
            ..Config::default()
        });
        let steps = proptest::collection::vec(step(), 1..8);
        let result = runner.run(&steps, |steps| check(name, &steps));
        assert!(result.is_ok(), "{name}: {result:?}");
    }
}
