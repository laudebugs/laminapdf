//! `CreateField` with a signature spec and `UpdateFieldDef`'s `lock` and `seed` (todo E9f, E9 plan
//! §2.2): the field dictionary (`/FT /Sig`, `/Lock` and `/SV` as objects of their own, the empty
//! box or none), `/SigFlags`, what the model reads back, the refusals, undo and redo, and the
//! frozen wire samples.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::{open, snapshot};
use laminapdf_build::AnnotationAppearances;
use laminapdf_cos::{Dict, ObjRef, Object};
use laminapdf_model::{FieldFlags, FieldKind, FieldValue, LockAction, PageId, SeedEntry, TerminalField, UserSpaceRect};
use laminapdf_ops::{
    CreateField, DeleteField, Document, FieldSpec, FieldTextStyle, FormRight, LockSpec, ModificationClass, Op, Origin,
    RenameField, SeedValue, SetFieldValue, UpdateFieldDef, WidgetSpec,
};
use laminapdf_test_fixtures::fixture;

fn blank() -> Document {
    open(&fixture("forms/blank-page.pdf")).with_appearances(AnnotationAppearances)
}

fn page() -> PageId {
    "p3.0".parse().unwrap()
}

fn visible() -> WidgetSpec {
    WidgetSpec::new(page(), UserSpaceRect::from_corners(100.0, 100.0, 300.0, 150.0))
}

fn visible_widget() -> WidgetSpec {
    visible()
}

fn invisible() -> WidgetSpec {
    WidgetSpec::new(page(), UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0))
}

fn sized(size: f64) -> FieldTextStyle {
    let mut style = FieldTextStyle::default();
    style.size = size;
    style
}

fn signature(name: &str, spec: FieldSpec, widget: WidgetSpec) -> CreateField {
    CreateField::new(name, spec, vec![widget])
}

fn apply(doc: &mut Document, op: impl Into<Op>) -> laminapdf_ops::Result<laminapdf_ops::Applied> {
    doc.apply_all(Origin::Local, [op.into()])
}

fn field(doc: &Document, name: &str) -> TerminalField {
    doc.form().unwrap().field_named(name).cloned().unwrap()
}

fn dict_at(doc: &Document, r: ObjRef) -> Dict {
    doc.cos().deref(&Object::Ref(r)).unwrap().as_dict().cloned().unwrap()
}

fn field_dict(doc: &Document, name: &str) -> Dict {
    dict_at(doc, field(doc, name).id.as_lamina_id().obj_ref().unwrap())
}

fn acro(doc: &Document) -> Dict {
    let value = doc.catalog().unwrap().get("AcroForm").cloned().unwrap();
    doc.cos().deref(&value).unwrap().as_dict().unwrap().clone()
}

fn code(result: laminapdf_ops::Result<laminapdf_ops::Applied>) -> &'static str {
    result.unwrap_err().code()
}

fn locked_and_seeded() -> FieldSpec {
    FieldSpec::Signature {
        lock: Some(LockSpec::include(["name", "address.city"]).certifying(2)),
        seed: Some(
            SeedValue::new()
                .with_filter("Adobe.PPKLite")
                .with_sub_filters(["ETSI.CAdES.detached", "adbe.pkcs7.detached"])
                .with_reasons(["I approve", "I reviewed"])
                .with_mdp(2)
                .requiring(SeedEntry::SubFilter)
                .requiring(SeedEntry::Reasons),
        ),
    }
}

#[test]
fn a_visible_signature_field_is_a_merged_widget_with_an_empty_box_and_no_value() {
    let mut doc = blank();
    let applied = apply(
        &mut doc,
        signature("Sig1", FieldSpec::signature(), visible()).with_tooltip("Sign here"),
    )
    .unwrap();
    let f = field(&doc, "Sig1");
    let d = field_dict(&doc, "Sig1");
    assert_eq!(
        (
            f.kind,
            f.signed,
            f.value.clone(),
            f.tooltip.as_deref(),
            f.widgets.len(),
            d.get_name("FT"),
            d.get_int("F"),
            d.get("AP").is_some(),
            d.get("DA").is_none() && d.get("V").is_none() && d.get("Lock").is_none() && d.get("SV").is_none(),
            (f.lock.is_none(), f.seed.is_none()),
            applied.created_fields.len(),
            applied.created_annotations.len(),
        ),
        (
            FieldKind::Signature,
            false,
            None,
            Some("Sign here"),
            1,
            Some(b"Sig".as_slice()),
            Some(132),
            true,
            true,
            (true, true),
            1,
            1,
        )
    );
}

#[test]
fn an_invisible_signature_field_has_a_rectangle_of_no_size_and_no_appearance() {
    // It needs no appearance generator: nothing is drawn.
    let mut doc = open(&fixture("forms/blank-page.pdf"));
    apply(&mut doc, signature("Sig1", FieldSpec::signature(), invisible())).unwrap();
    let f = field(&doc, "Sig1");
    let d = field_dict(&doc, "Sig1");
    let rect = f.widgets[0].rect.map(|r| (r.x0, r.y0, r.x1, r.y1));
    assert_eq!(
        (f.kind, rect, d.get_int("F"), d.get("AP").is_none()),
        (FieldKind::Signature, Some((0.0, 0.0, 0.0, 0.0)), Some(132), true)
    );
}

#[test]
fn a_visible_signature_needs_a_generator_and_a_text_field_cannot_have_no_size() {
    let mut doc = open(&fixture("forms/blank-page.pdf"));
    let refused = apply(&mut doc, signature("Sig1", FieldSpec::signature(), visible()));
    let text = apply(&mut doc, CreateField::new("t", FieldSpec::text(), vec![invisible()]));
    assert_eq!((code(refused), code(text)), ("appearance-unavailable", "invalid-op"));
    assert!(doc.overlay().is_empty());
}

#[test]
fn the_first_signature_field_sets_sig_flags_bit_one_and_keeps_the_signers_bit() {
    let mut doc = blank();
    apply(&mut doc, signature("Sig1", FieldSpec::signature(), visible())).unwrap();
    let first = acro(&doc).get_int("SigFlags");
    // A form that already has `/SigFlags 2` (AppendOnly) keeps it.
    let mut other = open(&fixture("forms/fields.pdf")).with_appearances(AnnotationAppearances);
    let before = acro(&other).get_int("SigFlags");
    let on = page_of(&other);
    apply(
        &mut other,
        signature(
            "extra_sig",
            FieldSpec::signature(),
            WidgetSpec::new(on, UserSpaceRect::from_corners(50.0, 50.0, 200.0, 90.0)),
        ),
    )
    .unwrap();
    assert_eq!(
        (first, acro(&other).get_int("SigFlags").map(|f| f & 1), before),
        (Some(1), Some(1), before)
    );
}

fn page_of(doc: &Document) -> PageId {
    doc.pages().unwrap().iter().next().unwrap().id().clone()
}

#[test]
fn a_lock_and_seed_values_are_objects_of_their_own_and_read_back() {
    let mut doc = blank();
    apply(&mut doc, signature("Sig1", locked_and_seeded(), visible())).unwrap();
    let d = field_dict(&doc, "Sig1");
    let lock = dict_at(&doc, d.get("Lock").and_then(Object::as_ref).unwrap());
    let sv = dict_at(&doc, d.get("SV").and_then(Object::as_ref).unwrap());
    let f = field(&doc, "Sig1");
    let lock_read = f.lock.as_ref().map(|l| (l.action, l.fields.clone(), l.permission));
    let seed = f.seed.unwrap();
    assert_eq!(
        (
            lock.get_name("Type"),
            lock.get_name("Action"),
            lock.get_int("P"),
            sv.get_name("Type"),
            sv.get_int("Ff"),
            sv.get_int("V"),
            lock_read,
            seed.filter.as_deref(),
            seed.sub_filters.clone(),
            seed.reasons.clone(),
            seed.mdp,
            seed.required.clone(),
        ),
        (
            Some(b"SigFieldLock".as_slice()),
            Some(b"Include".as_slice()),
            Some(2),
            Some(b"SV".as_slice()),
            Some(2 | 8),
            Some(2),
            Some((
                LockAction::Include,
                vec!["name".to_owned(), "address.city".to_owned()],
                Some(2)
            )),
            Some("Adobe.PPKLite"),
            vec!["ETSI.CAdES.detached".to_owned(), "adbe.pkcs7.detached".to_owned()],
            vec!["I approve".to_owned(), "I reviewed".to_owned()],
            Some(2),
            vec![SeedEntry::SubFilter, SeedEntry::Reasons],
        )
    );
}

#[test]
fn a_lock_on_every_field_and_an_exclude_lock_are_written_with_the_right_entries() {
    let mut doc = blank();
    apply(
        &mut doc,
        signature(
            "all",
            FieldSpec::Signature {
                lock: Some(LockSpec::all()),
                seed: None,
            },
            visible(),
        ),
    )
    .unwrap();
    apply(
        &mut doc,
        signature(
            "except",
            FieldSpec::Signature {
                lock: Some(LockSpec::exclude(["note"])),
                seed: None,
            },
            WidgetSpec::new(page(), UserSpaceRect::from_corners(100.0, 200.0, 300.0, 250.0)),
        ),
    )
    .unwrap();
    let all = field(&doc, "all").lock.unwrap();
    let except = field(&doc, "except").lock.unwrap();
    let all_dict = dict_at(
        &doc,
        field_dict(&doc, "all").get("Lock").and_then(Object::as_ref).unwrap(),
    );
    assert_eq!(
        (
            all.action,
            all.fields.len(),
            all_dict.get("Fields").is_none(),
            except.action,
            except.fields
        ),
        (LockAction::All, 0, true, LockAction::Exclude, vec!["note".to_owned()])
    );
}

#[test]
fn a_signature_field_under_a_new_parent_and_in_a_signed_name_space_is_named_like_any_field() {
    let mut doc = blank();
    apply(&mut doc, signature("sign.buyer", FieldSpec::signature(), visible())).unwrap();
    let clash = apply(&mut doc, signature("sign.buyer", FieldSpec::signature(), invisible()));
    assert_eq!(
        (field(&doc, "sign.buyer").kind, code(clash)),
        (FieldKind::Signature, "field-name-taken")
    );
}

#[test]
fn what_a_signature_field_cannot_have_is_refused_before_anything_is_written() {
    let refuse = |op: CreateField| {
        let mut doc = blank();
        let code = code(apply(&mut doc, op));
        assert!(doc.overlay().is_empty(), "{code} left changes");
        code
    };
    let sig = |lock, seed| signature("s", FieldSpec::Signature { lock, seed }, visible());
    let two = CreateField::new("s", FieldSpec::signature(), vec![visible(), visible()]);
    assert_eq!(
        [
            refuse(sig(Some(LockSpec::exclude(["a"]).certifying(0)), None)),
            refuse(sig(Some(LockSpec::exclude(["a"]).certifying(4)), None)),
            refuse(sig(Some(LockSpec::exclude(["a..b"])), None)),
            refuse(sig(
                Some({
                    let mut all = LockSpec::all();
                    all.fields = vec!["a".into()];
                    all
                }),
                None
            )),
            refuse(sig(None, Some(SeedValue::new().with_mdp(4)))),
            refuse(sig(None, Some(SeedValue::new().requiring(SeedEntry::Reasons)))),
            refuse(sig(None, Some(SeedValue::new().with_filter("")))),
            refuse(two),
            refuse(signature("s", FieldSpec::signature(), visible()).with_flags(FieldFlags::REQUIRED)),
            refuse(signature("s", FieldSpec::signature(), visible()).with_style(sized(f64::NAN))),
            refuse(signature("s", FieldSpec::signature(), visible()).with_value(FieldValue::Text("x".into()))),
        ],
        [
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "invalid-op",
            "field-value-invalid"
        ]
    );
}

#[test]
fn set_field_value_still_refuses_a_signature_field() {
    let mut doc = blank();
    apply(&mut doc, signature("s", FieldSpec::signature(), visible())).unwrap();
    let id = field(&doc, "s").id;
    let set = apply(&mut doc, SetFieldValue::new(id, FieldValue::Text("x".into())));
    assert_eq!(code(set), "field-is-signature");
}

#[test]
fn update_field_def_sets_changes_and_removes_a_lock_and_seed_values_in_place() {
    let mut doc = blank();
    apply(&mut doc, signature("s", locked_and_seeded(), visible())).unwrap();
    let id = field(&doc, "s").id;
    let lock_ref = field_dict(&doc, "s").get("Lock").and_then(Object::as_ref).unwrap();
    apply(
        &mut doc,
        UpdateFieldDef::new(id.clone())
            .with_lock(Some(LockSpec::all()))
            .with_seed(Some(SeedValue::new().with_reasons(["new"]))),
    )
    .unwrap();
    let changed = field(&doc, "s");
    let in_place = field_dict(&doc, "s").get("Lock").and_then(Object::as_ref) == Some(lock_ref);
    apply(&mut doc, UpdateFieldDef::new(id.clone()).with_lock(None)).unwrap();
    let after_removal = field(&doc, "s");
    apply(
        &mut doc,
        UpdateFieldDef::new(id)
            .with_lock(Some(LockSpec::include(["x"])))
            .with_seed(None),
    )
    .unwrap();
    let last = field(&doc, "s");
    assert_eq!(
        (
            changed.lock.map(|l| l.action),
            changed.seed.map(|s| s.reasons),
            in_place,
            after_removal.lock.is_none(),
            after_removal.seed.is_some(),
            last.lock.map(|l| (l.action, l.fields)),
            last.seed.is_none(),
        ),
        (
            Some(LockAction::All),
            Some(vec!["new".to_owned()]),
            true,
            true,
            true,
            Some((LockAction::Include, vec!["x".to_owned()])),
            true
        )
    );
}

#[test]
fn update_field_def_refuses_a_lock_on_other_fields_and_other_entries_on_a_signature() {
    let mut doc = blank();
    apply(&mut doc, signature("s", FieldSpec::signature(), visible())).unwrap();
    apply(
        &mut doc,
        CreateField::new(
            "t",
            FieldSpec::text(),
            vec![WidgetSpec::new(
                page(),
                UserSpaceRect::from_corners(100.0, 300.0, 200.0, 320.0),
            )],
        ),
    )
    .unwrap();
    let (s, t) = (field(&doc, "s").id, field(&doc, "t").id);
    let size = sized(9.0);
    assert_eq!(
        [
            code(apply(
                &mut doc,
                UpdateFieldDef::new(t.clone()).with_lock(Some(LockSpec::all()))
            )),
            code(apply(
                &mut doc,
                UpdateFieldDef::new(t).with_seed(Some(SeedValue::new()))
            )),
            code(apply(&mut doc, UpdateFieldDef::new(s.clone()).with_style(size))),
            code(apply(
                &mut doc,
                UpdateFieldDef::new(s.clone()).with_flags(FieldFlags::REQUIRED)
            )),
            code(apply(
                &mut doc,
                UpdateFieldDef::new(s).with_lock(Some(LockSpec::include(["a..b"])))
            )),
        ],
        [
            "invalid-op",
            "invalid-op",
            "field-is-signature",
            "field-is-signature",
            "invalid-op"
        ]
    );
}

#[test]
fn update_field_def_gives_a_signature_field_a_tooltip() {
    let mut doc = blank();
    apply(&mut doc, signature("s", FieldSpec::signature(), visible())).unwrap();
    let id = field(&doc, "s").id;
    apply(&mut doc, UpdateFieldDef::new(id).with_tooltip("Sign")).unwrap();
    let f = field(&doc, "s");
    assert_eq!((f.tooltip.as_deref(), f.kind), (Some("Sign"), FieldKind::Signature));
}

#[test]
fn renaming_a_field_a_lock_names_follows_in_the_lock_of_the_unsigned_field() {
    let mut doc = blank();
    apply(
        &mut doc,
        CreateField::new(
            "name",
            FieldSpec::text(),
            vec![WidgetSpec::new(
                page(),
                UserSpaceRect::from_corners(100.0, 300.0, 200.0, 320.0),
            )],
        ),
    )
    .unwrap();
    apply(
        &mut doc,
        signature(
            "s",
            FieldSpec::Signature {
                lock: Some(LockSpec::include(["name"])),
                seed: None,
            },
            visible(),
        ),
    )
    .unwrap();
    let name = field(&doc, "name").id;
    apply(&mut doc, RenameField::new(name, "full_name")).unwrap();
    assert_eq!(
        field(&doc, "s").lock.map(|l| l.fields),
        Some(vec!["full_name".to_owned()])
    );
}

#[test]
fn an_invisible_signature_field_is_class_signature_and_every_other_create_is_document() {
    let invisible = Op::from(signature("s", locked_and_seeded(), invisible()));
    let visible = Op::from(signature("s", locked_and_seeded(), visible()));
    let text = Op::from(CreateField::new("t", FieldSpec::text(), vec![visible_widget()]));
    let update = Op::from(UpdateFieldDef::new("f1.0".parse().unwrap()).with_lock(None));
    let classes = |op: &Op| op.authored_fields().iter().map(|a| a.class).collect::<Vec<_>>();
    assert_eq!(
        (
            [invisible.class(), visible.class(), text.class(), update.class()],
            invisible.requires_rewrite() || visible.requires_rewrite() || update.requires_rewrite(),
            [invisible.form_right(), visible.form_right()],
            [invisible.judged_by_own_right(), visible.judged_by_own_right()],
            (classes(&invisible), classes(&visible)),
            invisible
                .authored_fields()
                .iter()
                .map(|a| a.names.clone())
                .collect::<Vec<_>>(),
        ),
        (
            [
                ModificationClass::Signature,
                ModificationClass::Document,
                ModificationClass::Document,
                ModificationClass::Document
            ],
            false,
            [Some(FormRight::Add), Some(FormRight::Add)],
            [false, true],
            (vec![ModificationClass::Signature], vec![ModificationClass::Document]),
            vec![vec!["s".to_owned()]],
        )
    );
}

#[test]
fn undo_leaves_the_overlay_empty_and_redo_makes_the_same_bytes_for_create_update_and_remove() {
    let mut doc = blank();
    let before = snapshot(&doc);
    apply(&mut doc, signature("s", locked_and_seeded(), visible())).unwrap();
    let created = snapshot(&doc);
    let id = field(&doc, "s").id;
    apply(
        &mut doc,
        UpdateFieldDef::new(id.clone()).with_lock(None).with_seed(None),
    )
    .unwrap();
    let removed = snapshot(&doc);
    apply(&mut doc, UpdateFieldDef::new(id).with_lock(Some(LockSpec::all()))).unwrap();
    let relocked = snapshot(&doc);
    for expected in [&removed, &created, &before] {
        doc.undo().unwrap();
        assert_eq!(&snapshot(&doc), expected);
    }
    for expected in [&created, &removed, &relocked] {
        doc.redo().unwrap();
        assert_eq!(&snapshot(&doc), expected);
    }
}

#[test]
fn deleting_a_signature_field_removes_it_and_its_widget() {
    let mut doc = blank();
    apply(&mut doc, signature("s", locked_and_seeded(), visible())).unwrap();
    let id = field(&doc, "s").id;
    apply(&mut doc, DeleteField::new(id)).unwrap();
    assert!(doc.form().unwrap().field_named("s").is_none());
}

#[test]
fn the_frozen_samples_apply_and_unknown_actions_and_entries_are_rejected() {
    let sample = |name: &str| -> Op { serde_json::from_slice(&fixture(&format!("ops/v1/{name}.json"))).unwrap() };
    let mut doc = blank();
    doc.apply_all(Origin::Local, [sample("create-field-signature")])
        .unwrap();
    let id = field(&doc, "Sig1").id;
    let mut update = sample("update-field-def-lock");
    if let Op::UpdateFieldDef(op) = &mut update {
        op.field = id;
    }
    doc.apply_all(Origin::Local, [update]).unwrap();
    let f = field(&doc, "Sig1");
    assert_eq!(
        (
            f.kind,
            f.lock.map(|l| (l.action, l.fields, l.permission)),
            f.seed.map(|s| s.required),
        ),
        (
            FieldKind::Signature,
            Some((LockAction::Exclude, vec!["notes".to_owned()], None)),
            None,
        )
    );
    let bad = [
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "signature", "lock": { "action": "some" } }, "widgets": [] } }"#,
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "signature", "seed": { "required": ["v"] } }, "widgets": [] } }"#,
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "signature", "lock": { "action": "all", "scope": 1 } }, "widgets": [] } }"#,
        r#"{ "op": "createField", "args": { "name": "a", "kind": { "type": "signature", "colour": 1 }, "widgets": [] } }"#,
    ];
    assert!(bad.iter().all(|json| serde_json::from_str::<Op>(json).is_err()));
}

/// The envelope seed of the `ops_json` fuzz target that runs the signature ops to success, on
/// `blank-page.pdf`.
#[test]
fn the_signature_log_applies_to_the_blank_page_as_one_step() {
    let log = laminapdf_ops::OpLog::from_json(&common::fixture_text("ops/v1/signature-log.json")).unwrap();
    let mut doc = blank();
    doc.apply_all(Origin::Local, log.into_ops()).unwrap();
    let (first, second) = (field(&doc, "Sig1"), field(&doc, "Sig2"));
    assert_eq!(
        (
            first.tooltip.as_deref(),
            first.lock.is_none(),
            first.seed.is_none(),
            second.kind,
            second.widgets.len(),
        ),
        (Some("Sign here"), true, true, FieldKind::Signature, 1)
    );
}

/// Two signature fields, `a` (`f3.0`) and `b` (`f5.0`, signed), that share the seed values
/// object 6, and `a`'s `/Lock` pointing at the catalog (object 1): what a hostile file does to
/// make an op overwrite an object it must not.
fn shared_and_hostile() -> Document {
    let widget = |extra: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Sig /Rect [0 0 0 0] /P 4 0 R /SV 6 0 R {extra} >>")
    };
    let a = widget("/T (a) /Lock 1 0 R");
    let b = widget("/T (b) /V << /Type /Sig /Filter /Adobe.PPKLite >>");
    open(&common::classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [3 0 R 5 0 R] >> >>",
            "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
            &a,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Annots [3 0 R 5 0 R] >>",
            &b,
            "<< /Type /SV /Reasons [(shared)] >>",
        ],
        "",
    ))
}

fn object(doc: &Document, num: u32) -> Option<Dict> {
    doc.cos()
        .deref(&Object::Ref(ObjRef::new(num, 0)))
        .unwrap()
        .as_dict()
        .cloned()
}

#[test]
fn an_object_a_field_refers_to_is_overwritten_only_when_it_is_its_own_lock_or_seed() {
    let mut doc = shared_and_hostile();
    let (catalog, shared) = (object(&doc, 1), object(&doc, 6));
    let before = snapshot(&doc);
    apply(
        &mut doc,
        UpdateFieldDef::new("f3.0".parse().unwrap())
            .with_lock(Some(LockSpec::all()))
            .with_seed(Some(SeedValue::new().with_reasons(["mine"]))),
    )
    .unwrap();
    let held = object(&doc, 3).unwrap();
    let refs = (
        held.get("Lock").and_then(Object::as_ref),
        held.get("SV").and_then(Object::as_ref),
    );
    assert_eq!(
        (
            object(&doc, 1) == catalog,
            object(&doc, 6) == shared,
            refs.0.is_some_and(|r| r.num != 1),
            refs.1.is_some_and(|r| r.num != 6),
            field(&doc, "a").lock.map(|l| l.action),
        ),
        (true, true, true, true, Some(LockAction::All))
    );
    doc.undo().unwrap();
    assert_eq!(snapshot(&doc), before);
}

#[test]
fn removing_a_lock_or_seed_the_field_does_not_own_leaves_the_object_alone() {
    let mut doc = shared_and_hostile();
    let (catalog, shared) = (object(&doc, 1), object(&doc, 6));
    apply(
        &mut doc,
        UpdateFieldDef::new("f3.0".parse().unwrap())
            .with_lock(None)
            .with_seed(None),
    )
    .unwrap();
    assert_eq!(
        (
            object(&doc, 1) == catalog,
            object(&doc, 6) == shared,
            field(&doc, "a").lock.is_none()
        ),
        (true, true, true)
    );
}

#[test]
fn removing_a_lock_frees_the_object_it_owned() {
    let mut doc = blank();
    apply(&mut doc, signature("s", locked_and_seeded(), visible())).unwrap();
    let held = field_dict(&doc, "s");
    let (lock, seed) = (
        held.get("Lock").and_then(Object::as_ref).unwrap(),
        held.get("SV").and_then(Object::as_ref).unwrap(),
    );
    let id = field(&doc, "s").id;
    apply(&mut doc, UpdateFieldDef::new(id).with_lock(None).with_seed(None)).unwrap();
    assert_eq!(
        (
            dict_at_opt(&doc, lock).is_none(),
            dict_at_opt(&doc, seed).is_none(),
            field_dict(&doc, "s").get("Lock").is_none(),
        ),
        (true, true, true)
    );
}

fn dict_at_opt(doc: &Document, r: ObjRef) -> Option<Dict> {
    doc.cos().deref(&Object::Ref(r)).unwrap().as_dict().cloned()
}

#[test]
fn seed_values_that_ask_for_a_certification_are_refused_in_a_file_that_is_certified_or_signed() {
    let permission = FieldSpec::Signature {
        lock: Some(LockSpec::all().certifying(2)),
        seed: None,
    };
    let mdp = FieldSpec::Signature {
        lock: None,
        seed: Some(SeedValue::new().with_mdp(1)),
    };
    let ordinary = FieldSpec::Signature {
        lock: None,
        seed: Some(SeedValue::new().with_mdp(0)),
    };
    let code_in = |file: &str, spec: FieldSpec| {
        let mut doc = open(&fixture(&format!("signed/{file}")));
        let page = doc.pages().unwrap().iter().next().unwrap().id().clone();
        let hidden = WidgetSpec::new(page, UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0));
        apply(&mut doc, signature("extra", spec, hidden))
            .map(|_| ())
            .map_err(|e| e.code())
    };
    assert_eq!(
        [
            code_in("certified-p2.pdf", permission.clone()),
            code_in("certified-p2.pdf", mdp.clone()),
            code_in("approval.pdf", permission),
            code_in("approval.pdf", mdp),
            code_in("approval.pdf", ordinary),
            code_in("certified-p2.pdf", FieldSpec::signature()),
        ],
        // A lock's `/P` is no certification: only the seed values' `/MDP` is refused.
        [Ok(()), Err("invalid-op"), Ok(()), Err("invalid-op"), Ok(()), Ok(())]
    );
    // An unsigned file takes one.
    let mut doc = blank();
    apply(&mut doc, signature("s", locked_and_seeded(), visible())).unwrap();
}

#[test]
fn seed_values_are_version_two_with_an_mdp_and_version_one_without() {
    let mut doc = blank();
    apply(
        &mut doc,
        signature(
            "a",
            FieldSpec::Signature {
                lock: None,
                seed: Some(SeedValue::new().with_mdp(2)),
            },
            visible(),
        ),
    )
    .unwrap();
    apply(
        &mut doc,
        signature(
            "b",
            FieldSpec::Signature {
                lock: None,
                seed: Some(SeedValue::new().with_reasons(["r"])),
            },
            invisible(),
        ),
    )
    .unwrap();
    let version = |name: &str| {
        let sv = field_dict(&doc, name).get("SV").and_then(Object::as_ref).unwrap();
        dict_at(&doc, sv).get_int("V")
    };
    assert_eq!((version("a"), version("b")), (Some(2), Some(1)));
}

/// A signature field `f3.0` named `a` whose `/Lock` and `/SV` both name object 6 (`<< >>`, which
/// passes both kinds' key checks), so freeing it for one entry would leave the other dangling.
fn one_object_for_both() -> Document {
    open(&common::classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [3 0 R] >> >>",
            "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
            "<< /Type /Annot /Subtype /Widget /FT /Sig /T (a) /Rect [0 0 0 0] /P 4 0 R /Lock 6 0 R /SV 6 0 R >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Annots [3 0 R] >>",
            "<< >>",
            "<< >>",
        ],
        "",
    ))
}

#[test]
fn an_object_that_is_both_the_lock_and_the_seed_values_is_never_freed_or_overwritten() {
    let mut doc = one_object_for_both();
    apply(&mut doc, UpdateFieldDef::new("f3.0".parse().unwrap()).with_lock(None)).unwrap();
    let after_removal = (
        object(&doc, 6).is_some(),
        object(&doc, 3).unwrap().get("SV").and_then(Object::as_ref),
    );
    // Set together, both entries get objects of their own and object 6 stays as it was.
    let mut doc = one_object_for_both();
    apply(
        &mut doc,
        UpdateFieldDef::new("f3.0".parse().unwrap())
            .with_lock(Some(LockSpec::all()))
            .with_seed(Some(SeedValue::new().with_reasons(["r"]))),
    )
    .unwrap();
    let held = object(&doc, 3).unwrap();
    let moved = |key: &str| held.get(key).and_then(Object::as_ref).is_some_and(|r| r.num != 6);
    assert_eq!(
        (
            after_removal,
            object(&doc, 6) == Some(Dict::default()),
            moved("Lock"),
            moved("SV")
        ),
        ((true, Some(ObjRef::new(6, 0))), true, true, true)
    );
}

#[test]
fn a_lock_a_parent_also_refers_to_is_not_overwritten_or_freed() {
    // `g` (object 7) is the field's parent and holds the same `/Lock` as its kid `a` (object 3).
    let mut doc = open(&common::classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R] >> >>",
            "<< /Type /Pages /Kids [4 0 R] /Count 1 >>",
            "<< /Type /Annot /Subtype /Widget /FT /Sig /T (a) /Parent 7 0 R /Rect [0 0 0 0] /P 4 0 R /Lock 6 0 R >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Annots [3 0 R] >>",
            "<< >>",
            "<< /Type /SigFieldLock /Action /All >>",
            "<< /T (g) /Kids [3 0 R] /Lock 6 0 R >>",
        ],
        "",
    ));
    let lock = object(&doc, 6);
    let before = snapshot(&doc);
    apply(
        &mut doc,
        UpdateFieldDef::new("f3.0".parse().unwrap()).with_lock(Some(LockSpec::include(["x"]))),
    )
    .unwrap();
    let moved = object(&doc, 3)
        .unwrap()
        .get("Lock")
        .and_then(Object::as_ref)
        .is_some_and(|r| r.num != 6);
    doc.undo().unwrap();
    assert_eq!(
        (object(&doc, 6) == lock, moved, snapshot(&doc) == before),
        (true, true, true)
    );
    apply(&mut doc, UpdateFieldDef::new("f3.0".parse().unwrap()).with_lock(None)).unwrap();
    assert_eq!(object(&doc, 6), lock);
}

#[test]
fn a_lock_only_its_field_refers_to_is_overwritten_in_place_and_freed() {
    let mut doc = open(&fixture("signed/signature-field-locked.pdf")).with_appearances(AnnotationAppearances);
    let id = field(&doc, "Sig1").id;
    let held = field_dict(&doc, "Sig1");
    let (lock, seed) = (
        held.get("Lock").and_then(Object::as_ref).unwrap(),
        held.get("SV").and_then(Object::as_ref).unwrap(),
    );
    apply(
        &mut doc,
        UpdateFieldDef::new(id.clone()).with_lock(Some(LockSpec::all())),
    )
    .unwrap();
    let in_place = field_dict(&doc, "Sig1").get("Lock").and_then(Object::as_ref) == Some(lock);
    apply(&mut doc, UpdateFieldDef::new(id).with_lock(None).with_seed(None)).unwrap();
    assert_eq!(
        (
            in_place,
            dict_at_opt(&doc, lock).is_none(),
            dict_at_opt(&doc, seed).is_none()
        ),
        (true, true, true)
    );
}
