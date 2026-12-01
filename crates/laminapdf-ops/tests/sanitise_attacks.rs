//! Files built to slip active content, comments or metadata past the sanitiser (E11d review):
//! after a sanitise that succeeds, nothing the full rewrite would write may still hold what the
//! op removes. Each file plants a marker, `LEAK`, in the data that must go; the check walks
//! every object the trailer reaches, as the full writer does, and looks for it.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use std::collections::BTreeSet;

use common::{classic_with_root, open};
use laminapdf_cos::Object;
use laminapdf_model::ActionKind;
use laminapdf_ops::{
    Document, Origin, RemovedKind, Sanitise, SanitiseCategory, SanitiseReport, StripActiveContent, StripAnnotations,
};

const LEAK: &[u8] = b"LEAK";

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// Every object the trailer reaches (all its keys but `/ID`, as the full writer keeps them),
/// as written: whether any holds `LEAK`. The walk is counted.
fn leaks(doc: &Document) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack: Vec<Object> = doc
        .trailer()
        .iter()
        .filter(|(k, _)| k.as_bytes() != b"ID")
        .map(|(_, v)| v.clone())
        .collect();
    let mut steps = 0;
    let mut found = false;
    while let Some(obj) = stack.pop() {
        steps += 1;
        assert!(steps < 1_000_000, "the walk is bounded");
        match obj {
            Object::Ref(r) => {
                if seen.insert(r.num)
                    && let Ok(value) = doc.object(r.num)
                {
                    found |= value.to_bytes().windows(LEAK.len()).any(|w| w == LEAK);
                    stack.push((*value).clone());
                }
            }
            Object::Array(items) => stack.extend(items),
            Object::Dict(d) => stack.extend(d.iter().map(|(_, v)| v.clone())),
            Object::Stream(s) => {
                found |= s.data.windows(LEAK.len()).any(|w| w == LEAK);
                stack.extend(s.dict.iter().map(|(_, v)| v.clone()));
            }
            _ => {}
        }
    }
    found
        || doc
            .trailer()
            .iter()
            .any(|(_, v)| v.to_bytes().windows(LEAK.len()).any(|w| w == LEAK))
}

fn with(objects: &[&str], trailer: &str) -> Document {
    open(&classic_with_root(objects, trailer))
}

const CATALOG_PAGES: [&str; 2] = [
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
];

/// S1: an outline item with a stray `/S` key is still an action's holder.
#[test]
fn an_outline_script_goes_whatever_keys_its_item_has() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R >>",
            CATALOG_PAGES[0],
            CATALOG_PAGES[1],
            "<< /Type /Outlines /First 5 0 R /Last 5 0 R /Count 1 >>",
            "<< /Title (x) /Parent 4 0 R /S /X /A << /S /JavaScript /JS (LEAK) >> >>",
        ],
        "",
    );
    let before = doc.disclosure().unwrap();
    assert!(
        before.actions.iter().any(|a| a.kind == ActionKind::JavaScript),
        "the scan reads outlines"
    );
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!leaks(&doc));
}

/// S2: an action whose `/S` is a reference to the name.
#[test]
fn an_indirect_action_type_is_resolved() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            CATALOG_PAGES[0],
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [6 0 R] >>",
            "<< /Type /Pages >>",
            "/JavaScript",
            "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S 5 0 R /JS (LEAK) >> >>",
        ],
        "",
    );
    assert!(
        doc.disclosure()
            .unwrap()
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::JavaScript),
        "the scan resolves /S"
    );
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(!leaks(&doc));
    // Listed by its resolved type.
    assert_eq!(report.active_content[0].subtype.as_deref(), Some("JavaScript"));
}

/// Objects for a link whose `/A` runs `named` `Named` actions, then a script.
fn long_link_chain(named: usize, trigger: &str) -> Vec<String> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        CATALOG_PAGES[0].to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>".to_owned(),
        format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] {trigger} >>"),
    ];
    for i in 0..named {
        objects.push(format!("<< /S /Named /N /NextPage /Next {} 0 R >>", 6 + i));
    }
    objects.push("<< /S /JavaScript /JS (LEAK) >>".to_owned());
    objects
}

/// S3: a script past the walk's limit still takes its trigger with it.
#[test]
fn a_script_past_the_chain_limit_still_goes() {
    for trigger in ["/A 5 0 R", "/AA << /E 5 0 R >>"] {
        let objects = long_link_chain(10_001, trigger);
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let mut doc = with(&refs, "");
        // The walk stops at its limit and counts the rest as outward: the trigger goes.
        sanitise(&mut doc, StripActiveContent::new());
        assert!(!leaks(&doc), "{trigger}");
    }
}

/// S4: a field's direct widget kid, without `/T`, with a keystroke script.
#[test]
fn a_direct_widget_kid_loses_its_scripts() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>",
            CATALOG_PAGES[0],
            CATALOG_PAGES[1],
            "<< /FT /Tx /T (a) /Kids [<< /Type /Annot /Subtype /Widget /Rect [0 0 1 1] \
             /AA << /K << /S /JavaScript /JS (LEAK) >> >> >>] >>",
        ],
        "",
    );
    assert!(
        doc.disclosure()
            .unwrap()
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::JavaScript),
        "the scan reads direct widget kids"
    );
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!leaks(&doc));
}

/// S5: a comment reached only through a popup's `/Parent`, and a popup carrying text of its own.
#[test]
fn a_comment_behind_a_popup_goes() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            CATALOG_PAGES[0],
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R 6 0 R] >>",
            "<< /Type /Annot /Subtype /Popup /Rect [0 0 1 1] /Parent 5 0 R >>",
            "<< /Type /Annot /Subtype /Text /Rect [0 0 1 1] /T (Jane) /Contents (LEAK) >>",
            "<< /Type /Annot /Subtype /Popup /Rect [0 0 1 1] /Contents (LEAK too) >>",
        ],
        "",
    );
    sanitise(&mut doc, StripAnnotations::new());
    assert!(!leaks(&doc));
}

/// S6: data reached only from a trailer key the format doesn't define.
#[test]
fn an_unknown_trailer_key_goes_with_what_it_holds() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            CATALOG_PAGES[0],
            CATALOG_PAGES[1],
            "<< /Author (LEAK) >>",
        ],
        "/Info2 4 0 R",
    );
    let report = sanitise(&mut doc, Sanitise::new(Vec::new()));
    assert!(!leaks(&doc));
    assert!(report.history.iter().any(|r| r.kind == RemovedKind::TrailerEntry));
}

/// S7: one long chain shared by many triggers is walked and listed once.
#[test]
fn a_chain_shared_by_many_triggers_is_listed_once() {
    let chain = 2_000;
    let annots = 200;
    let first = 4 + annots;
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        CATALOG_PAGES[0].to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [{}] >>",
            (4..first).map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ")
        ),
    ];
    for _ in 0..annots {
        objects.push(format!(
            "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /AA << /O {first} 0 R >> >>"
        ));
    }
    for i in 0..chain {
        objects.push(format!("<< /S /Named /N /NextPage /Next {} 0 R >>", first + 1 + i));
    }
    objects.push("<< /S /JavaScript /JS (LEAK) >>".to_owned());
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let mut doc = with(&refs, "");
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(
        report.active_content.len() <= annots + chain + 1,
        "{} items",
        report.active_content.len()
    );
    assert!(!leaks(&doc));
}

/// S9: a rendition carrying a script, a 3D stream's start-up script and a rich-media script list.
#[test]
fn renditions_3d_and_rich_media_scripts_go() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            CATALOG_PAGES[0],
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R 5 0 R] >>",
            "<< /Type /Annot /Subtype /3D /Rect [0 0 1 1] /3DD 6 0 R >>",
            "<< /Type /Annot /Subtype /RichMedia /Rect [0 0 1 1] /RichMediaSettings << /Activation << /Scripts [7 0 R] >> >> >>",
            "<< /Type /3D /Subtype /U3D /OnInstantiate 8 0 R /Length 0 >> stream\n\nendstream",
            "<< /Type /Filespec /F (LEAK.js) >>",
            "<< /Length 4 >> stream\nLEAK\nendstream",
        ],
        "",
    );
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!leaks(&doc));
}

/// S9: metadata outside the places the first walk looked.
#[test]
fn nested_and_untyped_metadata_goes() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Parent 2 0 R /MediaBox [0 0 100 100] /Thumb 4 0 R /LastModified (D:2026LEAK) \
             /Resources << /Properties << /P0 << /Metadata 5 0 R >> >> >> >>",
            "<< /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Length 4 >> stream\nLEAK\nendstream",
            "<< /Length 4 >> stream\nLEAK\nendstream",
        ],
        "",
    );
    sanitise(&mut doc, laminapdf_ops::StripMetadata::new());
    assert!(!leaks(&doc));
}

/// A strip that misses something fails the op: here every category but the one with the data.
#[test]
fn the_categories_left_alone_are_not_checked() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (x) >> >>",
            CATALOG_PAGES[0],
            CATALOG_PAGES[1],
        ],
        "",
    );
    let report = sanitise(&mut doc, Sanitise::new(vec![SanitiseCategory::Metadata]));
    assert!(report.kept.contains(&SanitiseCategory::ActiveContent));
}

/// A kept redaction mark replying to a comment no page lists: its `/IRT` goes, so the full
/// rewrite doesn't keep the comment through it (and the op succeeds).
#[test]
fn a_kept_reply_to_a_removed_comment_loses_the_link() {
    let mut doc = with(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            CATALOG_PAGES[0],
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [5 0 R] >>",
            "<< /Type /Annot /Subtype /Text /Rect [0 0 1 1] /Contents (LEAK) >>",
            "<< /Type /Annot /Subtype /Redact /Rect [0 0 1 1] /IRT 4 0 R >>",
        ],
        "",
    );
    sanitise(&mut doc, StripAnnotations::new());
    assert!(!leaks(&doc));
}
