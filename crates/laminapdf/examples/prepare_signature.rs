//! Prepare a form for signing: add a signature box that locks the form's other fields once it is
//! signed and asks the signer for a reason, and an invisible signature field that anyone may sign
//! into later.
//!
//! The fields stay unsigned: signing is a later step, and the lock binds nothing until it
//! happens. Because the file may already carry a signature, the save appends the new fields after
//! the original bytes.
//!
//! ```sh
//! cargo run -p laminapdf --example prepare_signature -- form.pdf [out-dir]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{
    CreateField, Document, FieldSpec, LockSpec, Op, OpenOptions, SaveMode, SaveOptions, SeedEntry, SeedValue,
    UserSpaceRect, WidgetSpec,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or("usage: prepare_signature form.pdf [out-dir]")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let (report, form) = prepare(std::fs::read(input)?)?;
    print!("{report}");
    std::fs::write(out.join("prepare_signature.pdf"), form)?;
    Ok(())
}

/// The form with a visible signature field `approval` on the first page that locks every field
/// but itself and asks for a reason, and an invisible one `countersign`; and one line for each.
pub(crate) fn prepare(bytes: Vec<u8>) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let page = doc.page_info(0)?.id;
    let others: Vec<String> = doc.form()?.fields.into_iter().map(|f| f.name).collect();
    let approval = FieldSpec::Signature {
        lock: Some(LockSpec::include(others)),
        seed: Some(
            SeedValue::new()
                .with_reasons(["I approve this form", "I have reviewed this form"])
                .requiring(SeedEntry::Reasons),
        ),
    };
    let box_ = UserSpaceRect::from_corners(300.0, 40.0, 520.0, 90.0);
    let ops: Vec<Op> = vec![
        CreateField::new("approval", approval, vec![WidgetSpec::new(page.clone(), box_)])
            .with_tooltip("Approval signature")
            .into(),
        CreateField::new(
            "countersign",
            FieldSpec::signature(),
            vec![WidgetSpec::new(page, UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0))],
        )
        .into(),
    ];
    doc.apply(ops)?;

    let lines: Vec<String> = (doc.form()?.fields.iter())
        .filter(|f| f.name == "approval" || f.name == "countersign")
        .map(|f| {
            let locked = f.lock.as_ref().map_or(0, |l| l.fields.len());
            let reasons = f.seed.as_ref().map_or(0, |s| s.reasons.len());
            format!("{}: locks {locked} field(s), offers {reasons} reason(s)\n", f.name)
        })
        .collect();
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental))?;
    Ok((lines.concat(), saved.bytes))
}
