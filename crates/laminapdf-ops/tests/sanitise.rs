//! The sanitiser ops (E11d, E11 plan §2.3) over `fixtures/sanitise/` (written by
//! `tools/fixtures/sanitise.py`): what each removes, that its report names every item the
//! disclosure scan found and every object it deleted, that nothing it doesn't name changes,
//! undo and redo, the post-removal scan, and the wire forms.
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests: a panic is a test failure")]

mod common;
#[path = "sanitise_hidden/mod.rs"]
mod hidden;

use std::collections::BTreeSet;

use common::{classic_with_root, fixture, open, snapshot};
use laminapdf_cos::{Object, OverlayEntry};
use laminapdf_model::Disclosure;
use laminapdf_ops::{
    Document, ModificationClass, Op, Origin, RemovedKind, Sanitise, SanitiseCategory, SanitiseReport, SanitiseWarning,
    StripActiveContent, StripAnnotations, StripAttachments, StripHiddenContent, StripMetadata,
};
use serde_json::Value;

fn file(name: &str) -> Document {
    open(&fixture(&format!("sanitise/{name}")))
}

fn expected(name: &str) -> Value {
    serde_json::from_slice(&fixture(&format!(
        "sanitise/{}",
        name.replace(".pdf", ".expected.json")
    )))
    .unwrap()
}

fn sanitise(doc: &mut Document, op: impl Into<Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// Every object number a report names, as the item or as what held it.
fn named(report: &SanitiseReport) -> BTreeSet<u32> {
    [
        &report.metadata,
        &report.annotations,
        &report.attachments,
        &report.active_content,
        &report.hidden_content,
        &report.history,
    ]
    .into_iter()
    .flatten()
    .flat_map(|r| r.object.into_iter().chain(r.holder))
    .collect()
}

/// What a category's items are, by object, as `laminapdf reveal` finds them.
fn found(d: &Disclosure, category: SanitiseCategory) -> BTreeSet<u32> {
    match category {
        SanitiseCategory::Metadata => d
            .xmp
            .iter()
            .filter_map(|x| x.object)
            .chain(d.metadata_streams.iter().copied())
            .chain(d.piece_info.iter().copied())
            .chain(d.thumbnails.iter().copied())
            .collect(),
        SanitiseCategory::Attachments => d.attachments.iter().filter_map(|a| a.object).collect(),
        SanitiseCategory::ActiveContent => d
            .actions
            .iter()
            .filter(|a| a.is_active_content())
            .filter_map(|a| a.object)
            .collect(),
        SanitiseCategory::Annotations => d
            .annotations
            .iter()
            .filter(|a| !a.is_plain())
            .filter_map(|a| a.object)
            .collect(),
        _ => BTreeSet::new(),
    }
}

const STRIPS: [(SanitiseCategory, &str); 4] = [
    (SanitiseCategory::Metadata, "only-metadata.pdf"),
    (SanitiseCategory::Annotations, "only-annotations.pdf"),
    (SanitiseCategory::Attachments, "only-attachments.pdf"),
    (SanitiseCategory::ActiveContent, "only-scripts.pdf"),
];

fn strip_op(category: SanitiseCategory) -> Op {
    match category {
        SanitiseCategory::Metadata => StripMetadata::new().into(),
        SanitiseCategory::Annotations => StripAnnotations::new().into(),
        SanitiseCategory::Attachments => StripAttachments::new().into(),
        SanitiseCategory::ActiveContent => StripActiveContent::new().into(),
        SanitiseCategory::HiddenContent => StripHiddenContent::new().into(),
        _ => panic!("no strip op for {category:?}"),
    }
}

#[test]
fn each_strip_op_empties_its_category_on_its_own_file_and_names_every_item() {
    for (category, name) in STRIPS {
        let mut doc = file(name);
        let before = found(&doc.disclosure().unwrap(), category);
        assert!(!before.is_empty(), "{name}");
        let report = sanitise(&mut doc, strip_op(category));
        let after = found(&doc.disclosure().unwrap(), category);
        let listed = named(&report);
        let want: BTreeSet<u32> = expected(name)[match category {
            SanitiseCategory::ActiveContent => "active-content",
            SanitiseCategory::Metadata => "metadata",
            SanitiseCategory::Annotations => "annotations",
            _ => "attachments",
        }]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u32::try_from(n.as_u64().unwrap()).unwrap())
        .collect();
        assert!(after.is_empty(), "{name}: {after:?} left");
        assert!(before.is_subset(&listed), "{name}: {before:?} not all in {listed:?}");
        assert!(want.is_subset(&listed), "{name}: {want:?} not all in {listed:?}");
        assert_eq!(report.categories, [SanitiseCategory::History, category], "{name}");
    }
}

#[test]
fn sanitise_all_names_every_item_of_every_category() {
    let mut doc = file("hidden-everything.pdf");
    let disclosure = doc.disclosure().unwrap();
    let report = sanitise(&mut doc, Sanitise::all());
    let listed = named(&report);
    for category in SanitiseCategory::ALL {
        let before = found(&disclosure, category);
        assert!(
            before.is_subset(&listed),
            "{category:?}: {before:?} not all in {listed:?}"
        );
        assert!(found(&doc.disclosure().unwrap(), category).is_empty(), "{category:?}");
    }
    assert!(report.kept.is_empty() && report.metadata.iter().any(|r| r.kind == RemovedKind::Info));
    // The direct SubmitForm action has no number: it is named by its button.
    assert!(
        report
            .active_content
            .iter()
            .any(|r| r.subtype.as_deref() == Some("SubmitForm") && r.holder == Some(42))
    );
    assert!(report.active_content.iter().any(|r| r.kind == RemovedKind::Xfa));
    assert_eq!(
        report
            .active_content
            .iter()
            .filter(|r| r.kind == RemovedKind::XfaPacket)
            .filter_map(|r| r.object)
            .collect::<Vec<_>>(),
        [43, 44, 45]
    );
}

#[test]
fn the_history_lists_the_earlier_revisions_and_the_orphan() {
    let mut doc = file("hidden-everything.pdf");
    let report = sanitise(&mut doc, Sanitise::new(Vec::new()));
    let revisions: Vec<Option<u32>> = report
        .history
        .iter()
        .filter(|r| r.kind == RemovedKind::Revision)
        .map(|r| r.index)
        .collect();
    assert_eq!(revisions, [Some(0), Some(1)]);
    assert!(
        report
            .history
            .iter()
            .any(|r| r.kind == RemovedKind::UnreferencedObject && r.object == Some(61))
    );
}

/// The categories that only take objects and keys away; hidden content writes pages' content
/// again (`sanitise_hidden` checks it).
fn removing_only() -> Sanitise {
    Sanitise::new(
        SanitiseCategory::ALL
            .into_iter()
            .filter(|c| *c != SanitiseCategory::HiddenContent)
            .collect(),
    )
}

/// Every object the overlay deleted, and every object it changed, against what the report names.
#[test]
fn every_deleted_object_is_named_or_belongs_to_a_named_one_and_changes_only_remove() {
    let mut doc = file("hidden-everything.pdf");
    let base = file("hidden-everything.pdf");
    let report = sanitise(&mut doc, removing_only());
    let listed = named(&report);
    // What the named objects reference in the original: their streams, popups and packets.
    let mut reach = listed.clone();
    let mut stack: Vec<u32> = listed.iter().copied().collect();
    let mut steps = 0;
    while let Some(n) = stack.pop() {
        steps += 1;
        assert!(steps < 10_000, "the closure is bounded");
        let Ok(object) = base.object(n) else { continue };
        let mut refs = Vec::new();
        collect_refs(&object, &mut refs);
        for r in refs {
            if reach.insert(r) {
                stack.push(r);
            }
        }
    }
    for (num, entry) in doc.overlay().iter() {
        match entry {
            OverlayEntry::Deleted => assert!(reach.contains(&num), "object {num} deleted but not named"),
            OverlayEntry::Modified(after) => {
                let before = base.object(num).unwrap();
                assert!(only_removed(&before, after), "object {num} changed beyond a removal");
            }
            OverlayEntry::New(_) => panic!("a sanitiser makes no object ({num})"),
            _ => {}
        }
    }
}

fn collect_refs(object: &Object, out: &mut Vec<u32>) {
    match object {
        Object::Ref(r) => out.push(r.num),
        Object::Array(items) => items.iter().for_each(|i| collect_refs(i, out)),
        Object::Dict(d) => d.iter().for_each(|(_, v)| collect_refs(v, out)),
        Object::Stream(s) => s.dict.iter().for_each(|(_, v)| collect_refs(v, out)),
        _ => {}
    }
}

/// Whether `after` is `before` with keys or array items taken out, and nothing added or changed.
fn only_removed(before: &Object, after: &Object) -> bool {
    match (before, after) {
        (Object::Dict(b), Object::Dict(a)) => a.iter().all(|(k, v)| {
            b.get(&String::from_utf8_lossy(k.as_bytes()))
                .is_some_and(|w| only_removed(w, v))
        }),
        (Object::Stream(b), Object::Stream(a)) => {
            b.data == a.data && only_removed(&Object::Dict(b.dict.clone()), &Object::Dict(a.dict.clone()))
        }
        (Object::Array(b), Object::Array(a)) => {
            let mut rest = b.iter();
            a.iter().all(|v| rest.any(|w| only_removed(w, v)))
        }
        _ => before == after,
    }
}

#[test]
fn the_page_text_and_the_internal_link_stay() {
    let mut doc = file("hidden-everything.pdf");
    sanitise(&mut doc, Sanitise::all());
    let d = doc.disclosure().unwrap();
    let links: Vec<&str> = d.annotations.iter().map(|a| a.subtype.as_str()).collect();
    assert_eq!(links, ["Link", "Link", "Widget", "Widget"]);
    let page = doc.pages().unwrap();
    let contents = page.get(0).unwrap().contents().unwrap();
    assert_eq!(contents.len(), 1);
    assert!(d.fields.iter().any(|f| f.name == "amount"));
}

#[test]
fn undo_puts_everything_back_and_redo_removes_it_again() {
    let mut doc = file("hidden-everything.pdf");
    let before = snapshot(&doc);
    let report = sanitise(&mut doc, Sanitise::all());
    let after = snapshot(&doc);
    doc.undo().unwrap();
    assert_eq!((snapshot(&doc), doc.overlay().is_empty()), (before, true));
    assert!(doc.rewrite_requested().is_none() && !doc.has_unsaved_changes());
    doc.redo().unwrap();
    assert_eq!(snapshot(&doc), after);
    assert!(!report.is_empty());
}

#[test]
fn a_second_run_removes_nothing_and_still_asks_for_the_rewrite() {
    let mut doc = file("hidden-everything.pdf");
    sanitise(&mut doc, Sanitise::all());
    let second = sanitise(&mut doc, Sanitise::all());
    assert!(
        second.metadata.is_empty()
            && second.annotations.is_empty()
            && second.attachments.is_empty()
            && second.active_content.is_empty()
    );
    let mut clean = file("sanitise-clean.pdf");
    let report = sanitise(&mut clean, Sanitise::all());
    assert_eq!((report.is_empty(), clean.overlay().is_empty()), (true, true));
    // The request is held apart from the pending changes, which stay empty.
    assert!(clean.rewrite_requested().is_some() && clean.has_unsaved_changes());
    assert!(clean.pending_changes().is_empty());
    clean.cancel_rewrite().unwrap();
    assert!(clean.rewrite_requested().is_none() && !clean.has_unsaved_changes());
}

#[test]
fn a_subset_keeps_the_other_categories_and_says_so() {
    let mut doc = file("hidden-everything.pdf");
    let report = sanitise(&mut doc, Sanitise::new(vec![SanitiseCategory::Metadata]));
    assert_eq!(
        report.kept,
        [
            SanitiseCategory::Attachments,
            SanitiseCategory::ActiveContent,
            SanitiseCategory::Annotations,
            SanitiseCategory::HiddenContent
        ]
    );
    let d = doc.disclosure().unwrap();
    assert!(!d.attachments.is_empty() && d.xfa && d.annotations.iter().any(|a| !a.is_plain()));
}

#[test]
fn a_static_xfa_form_keeps_its_fields_and_loses_its_packets() {
    let mut doc = file("xfa-static.pdf");
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.form().unwrap().has_xfa && doc.form().unwrap().fields.len() == 1);
    for packet in [43, 44, 45] {
        assert!(!doc.object_numbers().any(|n| n == packet), "packet {packet} deleted");
    }
    assert!(!report.warnings.contains(&SanitiseWarning::XfaOnlyContentRemoved));
}

#[test]
fn a_dynamic_xfa_form_is_reported_as_xfa_only_and_loses_needs_rendering() {
    let mut doc = file("xfa-dynamic.pdf");
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(report.warnings.contains(&SanitiseWarning::XfaOnlyContentRemoved));
    assert!(!doc.catalog().unwrap().contains_key("NeedsRendering"));
}

#[test]
fn the_fields_that_lose_their_formatting_are_named() {
    let mut doc = file("only-scripts.pdf");
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(
        report
            .warnings
            .contains(&SanitiseWarning::FieldFormattingRemoved { fields: vec![41] })
    );
}

#[test]
fn a_destination_open_action_stays() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /OpenAction [3 0 R /Fit] >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
        ],
        "",
    ));
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(report.active_content.is_empty() && doc.catalog().unwrap().contains_key("OpenAction"));
}

/// An action chain that loops back on itself, and one longer than the walk follows: both end.
#[test]
fn action_chains_with_cycles_and_great_length_end() {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /OpenAction 4 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /AA << /O 5 0 R >> >>".to_owned(),
        // 4 and 6 name each other through /Next.
        "<< /S /JavaScript /JS (a) /Next 6 0 R >>".to_owned(),
    ];
    // 5 starts a chain of 12,000 actions, each naming the next in a one-item array.
    let chain = 12_000;
    objects.push("<< /S /JavaScript /JS (b) /Next [7 0 R] >>".to_owned());
    objects.push("<< /S /JavaScript /JS (c) /Next 4 0 R >>".to_owned());
    for i in 0..chain {
        objects.push(format!("<< /S /Named /N /NextPage /Next [{} 0 R] >>", 8 + i));
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let mut doc = open(&classic_with_root(&refs, ""));
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(
        report.active_content.len() <= 10_000 + 3,
        "bounded: {}",
        report.active_content.len()
    );
    assert!(!doc.catalog().unwrap().contains_key("OpenAction"));
}

/// A field's direct kid with a name of its own (a direct field merged with its widget): its
/// keystroke script goes, and the field is named as losing its formatting.
#[test]
fn a_direct_kid_field_loses_its_scripts() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            "<< /FT /Tx /T (a) /Kids [<< /T (b) /AA << /K << /S /JavaScript /JS (x) >> >> >>] >>",
        ],
        "",
    ));
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(4).unwrap().to_bytes().windows(2).any(|w| w == b"AA"));
    assert_eq!(report.active_content.len(), 1);
}

#[test]
fn every_op_is_one_document_change_that_needs_a_rewrite() {
    let ops: Vec<Op> = SanitiseCategory::ALL
        .into_iter()
        .filter(|c| *c != SanitiseCategory::History)
        .map(strip_op)
        .chain([Sanitise::all().into()])
        .collect();
    for op in ops {
        assert_eq!(
            (op.class(), op.requires_rewrite(), op.page_changes().is_empty()),
            (ModificationClass::Document, true, true),
            "{op:?}"
        );
    }
}

#[test]
fn the_wire_forms_take_no_arguments_or_known_categories() {
    for (json, op) in [
        (r#"{"op":"stripMetadata","args":{}}"#, Op::from(StripMetadata::new())),
        (r#"{"op":"stripAnnotations","args":{}}"#, StripAnnotations::new().into()),
        (r#"{"op":"stripAttachments","args":{}}"#, StripAttachments::new().into()),
        (
            r#"{"op":"stripActiveContent","args":{}}"#,
            StripActiveContent::new().into(),
        ),
        (
            r#"{"op":"stripHiddenContent","args":{}}"#,
            StripHiddenContent::new().into(),
        ),
        (
            r#"{"op":"sanitise","args":{"categories":["history","metadata","attachments","active-content","annotations","hidden-content"]}}"#,
            Sanitise::all().into(),
        ),
    ] {
        assert_eq!(serde_json::to_string(&op).unwrap(), json);
        assert_eq!(serde_json::from_str::<Op>(json).unwrap(), op);
    }
    for bad in [
        r#"{"op":"stripMetadata","args":{"all":true}}"#,
        r#"{"op":"sanitise","args":{"categories":["forms"]}}"#,
        r#"{"op":"sanitise","args":{"categories":["layers"]}}"#,
        r#"{"op":"sanitise","args":{}}"#,
    ] {
        assert!(serde_json::from_str::<Op>(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_report_serialises_with_its_schema_and_kebab_case_kinds() {
    let mut doc = file("only-metadata.pdf");
    let report = sanitise(&mut doc, StripMetadata::new());
    let json: Value = serde_json::to_value(&report).unwrap();
    assert_eq!(json["schema"], "laminapdf.sanitise/1");
    assert_eq!(json["metadata"][0]["kind"], "info");
    assert_eq!(json["activeContent"], serde_json::json!([]));
    let back: SanitiseReport = serde_json::from_value(json).unwrap();
    assert_eq!(back, report);
}

#[test]
fn the_frozen_samples_apply() {
    for (sample, name) in [
        ("strip-metadata", "only-metadata.pdf"),
        ("strip-annotations", "only-annotations.pdf"),
        ("strip-attachments", "only-attachments.pdf"),
        ("strip-active-content", "only-scripts.pdf"),
        ("strip-hidden-content", "only-hidden.pdf"),
        ("sanitise", "hidden-everything.pdf"),
    ] {
        let op: Op = serde_json::from_slice(&fixture(&format!("ops/v1/{sample}.json"))).unwrap();
        let mut doc = file(name);
        let report = sanitise(&mut doc, op);
        assert!(!report.is_empty(), "{sample}");
    }
}

#[test]
fn direct_annotations_lose_their_scripts_and_associated_files() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [<< /Type /Annot /Subtype /Link \
             /Rect [0 0 10 10] /AA << /E << /S /JavaScript /JS (x) >> >> /A << /S /Launch /F (a.exe) >> \
             /AF [4 0 R] >>] >>",
            "<< /Type /Filespec /F (a.txt) /EF << /F 5 0 R >> >>",
            "<< /Length 1 >> stream\nx\nendstream",
        ],
        "",
    ));
    let report = sanitise(
        &mut doc,
        Sanitise::new(vec![SanitiseCategory::ActiveContent, SanitiseCategory::Attachments]),
    );
    let triggers: Vec<Option<&str>> = report.active_content.iter().map(|r| r.trigger.as_deref()).collect();
    assert_eq!(triggers, [Some("A"), Some("AA/E")]);
    assert!(report.active_content.iter().all(|r| r.holder == Some(3)));
    assert!(
        report
            .attachments
            .iter()
            .any(|r| r.kind == RemovedKind::AssociatedFiles && r.holder == Some(3))
    );
    let page = doc.object(3).unwrap();
    let annot = page.as_dict().unwrap().get("Annots").unwrap().as_array().unwrap()[0].clone();
    let annot = annot.as_dict().unwrap();
    assert!(!annot.contains_key("AA") && !annot.contains_key("A") && !annot.contains_key("AF"));
}

#[test]
fn embedded_streams_and_the_catalog_af_go_with_their_files() {
    let mut doc = file("only-attachments.pdf");
    let report = sanitise(&mut doc, StripAttachments::new());
    for stream in [23, 24] {
        assert!(!doc.object_numbers().any(|n| n == stream), "stream {stream} deleted");
    }
    assert!(!doc.catalog().unwrap().contains_key("AF") && !doc.catalog().unwrap().contains_key("Collection"));
    assert!(
        report
            .attachments
            .iter()
            .any(|r| r.kind == RemovedKind::AssociatedFiles && r.holder == Some(1))
    );
}

#[test]
fn an_orphaned_metadata_stream_is_deleted_and_named() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
            "<< /Type /Metadata /Subtype /XML /Length 5 >> stream\n<x/>\nendstream",
        ],
        "",
    ));
    let report = sanitise(&mut doc, StripMetadata::new());
    assert!(!doc.object_numbers().any(|n| n == 4));
    assert!(
        report
            .metadata
            .iter()
            .any(|r| r.kind == RemovedKind::MetadataStream && r.object == Some(4) && r.holder.is_none())
    );
}

/// A link whose internal `GoTo` chains to a script through `/Next`, one whose `/PA` leaves the
/// file, and one whose rendition carries a script: each loses the action, listed with its chain.
#[test]
fn next_chains_pa_links_and_rendition_scripts_go() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R 5 0 R 6 0 R 7 0 R] >>",
            "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /A << /S /GoTo /D [3 0 R /Fit] /Next 8 0 R >> >>",
            "<< /Type /Annot /Subtype /Link /Rect [0 20 10 30] /PA << /S /URI /URI (https://example.com/) >> >>",
            "<< /Type /Annot /Subtype /Screen /Rect [0 40 10 50] /A << /S /Rendition /OP 0 /JS (x) >> >>",
            "<< /Type /Annot /Subtype /Link /Rect [0 60 10 70] /A << /S /GoTo /D [3 0 R /Fit] >> >>",
            "<< /S /JavaScript /JS (app.alert(1)) >>",
        ],
        "",
    ));
    let report = sanitise(&mut doc, StripActiveContent::new());
    let listed: Vec<(Option<u32>, Option<&str>, Option<&str>)> = report
        .active_content
        .iter()
        .map(|r| (r.holder, r.subtype.as_deref(), r.trigger.as_deref()))
        .collect();
    assert_eq!(
        listed,
        [
            (Some(4), Some("GoTo"), Some("A")),
            (Some(5), Some("URI"), Some("PA")),
            (Some(6), Some("Rendition"), Some("A")),
            // The script object the chain reached, deleted: listed once, by itself.
            (None, Some("JavaScript"), None),
        ]
    );
    assert!(!doc.object_numbers().any(|n| n == 8), "the script object is deleted");
    assert!(
        doc.object(7).unwrap().as_dict().unwrap().contains_key("A"),
        "an internal link stays"
    );
}

#[test]
fn unapplied_redactions_stay_and_are_named() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R 5 0 R] >>",
            "<< /Type /Annot /Subtype /Redact /Rect [0 0 10 10] >>",
            "<< /Type /Annot /Subtype /Square /Rect [0 0 10 10] >>",
        ],
        "",
    ));
    let report = sanitise(&mut doc, StripAnnotations::new());
    assert_eq!(
        report.annotations.iter().map(|r| r.object).collect::<Vec<_>>(),
        [Some(5)]
    );
    assert_eq!(
        report.warnings,
        [SanitiseWarning::RedactionMarksKept { annotations: vec![4] }]
    );
}

/// A PDF/A file's claim goes with its XMP, and the report says which part it claimed.
#[test]
fn a_conformance_claim_that_goes_with_the_metadata_is_named() {
    let mut doc = open(&fixture("forms/pdfa-form.pdf"));
    let report = sanitise(&mut doc, StripMetadata::new());
    assert!(
        report
            .warnings
            .iter()
            .any(|w| matches!(w, SanitiseWarning::ConformanceClaimRemoved { pdfa: Some(2), .. }))
    );
}

/// A build with content editing removes hidden content, so no run says it stayed; a strip op
/// claims nothing about it either.
#[test]
fn a_sanitise_with_content_editing_no_longer_reports_hidden_content_as_kept() {
    let mut doc = file("hidden-everything.pdf");
    assert!(
        !sanitise(&mut doc, Sanitise::all())
            .warnings
            .contains(&SanitiseWarning::HiddenContentKept)
    );
    let mut doc = file("only-metadata.pdf");
    assert!(
        !sanitise(&mut doc, StripMetadata::new())
            .warnings
            .contains(&SanitiseWarning::HiddenContentKept)
    );
}
