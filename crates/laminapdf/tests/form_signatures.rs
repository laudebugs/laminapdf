//! Signature fields through the façade (todo E9f): a visible, an invisible and a locked and
//! seeded signature field on `fixtures/forms/blank-page.pdf`, each saved into a byte golden in
//! `fixtures/golden/forms/authoring/`, the same state saved to the same bytes twice, and the
//! saved file read again. `UPDATE_GOLDEN=1` rewrites the goldens.
#![expect(clippy::unwrap_used, clippy::panic, reason = "tests: a panic is a test failure")]

#[path = "common/golden.rs"]
mod golden;
use laminapdf::{
    CreateField, Document, FieldKind, FieldSpec, LockAction, LockSpec, Op, OpenOptions, SaveMode, SaveOptions,
    SeedEntry, SeedValue, UpdateFieldDef, UserSpaceRect, WidgetSpec,
};
use laminapdf_test_fixtures::fixture;

fn open() -> Document {
    Document::open_bytes(fixture("forms/blank-page.pdf"), OpenOptions::new()).unwrap()
}

fn widget(rect: UserSpaceRect) -> WidgetSpec {
    WidgetSpec::new("p3.0".parse().unwrap(), rect)
}

fn visible() -> UserSpaceRect {
    UserSpaceRect::from_corners(100.0, 100.0, 300.0, 150.0)
}

/// The ops of the scenario `name`.
fn scenario(name: &str) -> Vec<Op> {
    match name {
        "visible" => vec![CreateField::new("Sig1", FieldSpec::signature(), vec![widget(visible())]).into()],
        "invisible" => vec![
            CreateField::new(
                "Sig1",
                FieldSpec::signature(),
                vec![widget(UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0))],
            )
            .into(),
        ],
        "locked" => {
            let spec = FieldSpec::Signature {
                lock: Some(LockSpec::exclude(["notes"]).certifying(2)),
                seed: Some(
                    SeedValue::new()
                        .with_sub_filters(["ETSI.CAdES.detached"])
                        .with_reasons(["I approve"])
                        .requiring(SeedEntry::SubFilter),
                ),
            };
            vec![
                CreateField::new("Sig1", spec, vec![widget(visible())])
                    .with_tooltip("Sign here")
                    .into(),
            ]
        }
        other => panic!("no scenario {other}"),
    }
}

const SCENARIOS: [&str; 3] = ["visible", "invisible", "locked"];

fn made(name: &str) -> Vec<u8> {
    let mut doc = open();
    doc.apply(scenario(name)).unwrap();
    doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental))
        .unwrap()
        .bytes
}

/// Compares `bytes` with the golden `name` in `fixtures/golden/forms/authoring/`;
/// `UPDATE_GOLDEN=1` rewrites it.
fn check_golden(name: &str, bytes: &[u8]) {
    golden::check("golden/forms/authoring", name, bytes);
}

#[test]
fn every_signature_field_saves_into_its_golden() {
    for name in SCENARIOS {
        check_golden(&format!("signature-{name}.pdf"), &made(name));
    }
}

#[test]
fn the_same_signature_field_saves_the_same_bytes() {
    for name in SCENARIOS {
        assert_eq!(made(name), made(name), "{name}");
    }
}

#[test]
fn a_saved_signature_field_reads_back_with_its_lock_and_seed_values_and_is_unsigned() {
    let doc = Document::open_bytes(made("locked"), OpenOptions::new()).unwrap();
    let form = doc.form().unwrap();
    let sig = form.fields.iter().find(|f| f.name == "Sig1").unwrap();
    assert_eq!(
        (
            sig.kind,
            sig.signed,
            sig.tooltip.as_deref(),
            sig.lock.as_ref().map(|l| (l.action, l.fields.clone(), l.permission)),
            sig.seed
                .as_ref()
                .map(|s| (s.sub_filters.clone(), s.reasons.clone(), s.required.clone())),
        ),
        (
            FieldKind::Signature,
            false,
            Some("Sign here"),
            Some((LockAction::Exclude, vec!["notes".to_owned()], Some(2))),
            Some((
                vec!["ETSI.CAdES.detached".to_owned()],
                vec!["I approve".to_owned()],
                vec![SeedEntry::SubFilter]
            )),
        )
    );
}

#[test]
fn a_lock_and_seed_values_change_and_go_in_a_second_save() {
    let mut doc = Document::open_bytes(made("locked"), OpenOptions::new()).unwrap();
    let id = doc.form().unwrap().fields[0].id.parse().unwrap();
    doc.apply(vec![
        UpdateFieldDef::new(id)
            .with_lock(Some(LockSpec::all()))
            .with_seed(None)
            .into(),
    ])
    .unwrap();
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental)).unwrap();
    let again = Document::open_bytes(saved.bytes, OpenOptions::new()).unwrap();
    let form = again.form().unwrap();
    let sig = &form.fields[0];
    assert_eq!(
        (sig.lock.as_ref().map(|l| l.action), sig.seed.is_none()),
        (Some(LockAction::All), true)
    );
}

#[test]
fn a_lock_made_and_removed_in_one_session_is_not_in_the_saved_file() {
    let mut doc = open();
    doc.apply(scenario("locked")).unwrap();
    let id = doc.form().unwrap().fields[0].id.parse().unwrap();
    doc.apply(vec![UpdateFieldDef::new(id).with_lock(None).with_seed(None).into()])
        .unwrap();
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental)).unwrap();
    let text = String::from_utf8_lossy(&saved.bytes);
    assert!(
        !text.contains("SigFieldLock") && !text.contains("/Type /SV"),
        "the removed lock and seed values are still in the file"
    );
}

/// The lock and seed objects the field of `bytes` refers to, and what object `num` resolves to.
fn lock_and_seed_objects(bytes: &[u8]) -> (laminapdf_cos::ObjRef, laminapdf_cos::ObjRef) {
    let doc = laminapdf_model::Document::open(bytes.to_vec(), OpenOptions::default()).unwrap();
    let form = doc.form().unwrap();
    let at = form.fields.first().unwrap().id.as_lamina_id().obj_ref().unwrap();
    let target = laminapdf_cos::Object::Ref(at);
    let field = doc.deref(&target).unwrap();
    let dict = field.as_dict().unwrap();
    let held = |key: &str| dict.get(key).and_then(laminapdf_cos::Object::as_ref).unwrap();
    (held("Lock"), held("SV"))
}

fn exists(bytes: &[u8], r: laminapdf_cos::ObjRef) -> bool {
    let doc = laminapdf_model::Document::open(bytes.to_vec(), OpenOptions::default()).unwrap();
    let target = laminapdf_cos::Object::Ref(r);
    let found = doc.deref(&target).unwrap();
    found.as_dict().is_some()
}

#[test]
fn a_saved_lock_removed_in_a_later_save_is_freed_in_the_new_revision() {
    let first = made("locked");
    let (lock, seed) = lock_and_seed_objects(&first);
    let mut doc = Document::open_bytes(first.clone(), OpenOptions::new()).unwrap();
    let id = doc.form().unwrap().fields[0].id.parse().unwrap();
    doc.apply(vec![UpdateFieldDef::new(id).with_lock(None).with_seed(None).into()])
        .unwrap();
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental)).unwrap();
    let again = Document::open_bytes(saved.bytes.clone(), OpenOptions::new()).unwrap();
    let form = again.form().unwrap();
    assert_eq!(
        (
            exists(&first, lock),
            exists(&first, seed),
            exists(&saved.bytes, lock),
            exists(&saved.bytes, seed),
            form.fields[0].lock.is_none(),
            form.fields[0].seed.is_none(),
        ),
        (true, true, false, false, true, true)
    );
}
