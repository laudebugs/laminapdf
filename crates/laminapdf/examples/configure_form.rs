//! Tidy the fields of a form that already has them: give a field a label that a screen reader
//! says and make it required, move it under a group, move its box, and show it a second time on
//! another page.
//!
//! Each change is one op that names the field (or widget) by the ID the form lists. The ops
//! draw the widgets again, keep what a moved field took from its old parents, and refuse a name
//! another field holds. The save appends the changes after the original bytes.
//!
//! ```sh
//! cargo run -p laminapdf --example configure_form -- form.pdf [out-dir]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{
    AddWidget, Document, FieldFlags, MoveWidget, Op, OpenOptions, RenameField, SaveMode, SaveOptions, UpdateFieldDef,
    UserSpaceRect, WidgetSpec,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or("usage: configure_form form.pdf [out-dir]")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let (report, form) = configure(std::fs::read(input)?)?;
    print!("{report}");
    std::fs::write(out.join("configure_form.pdf"), form)?;
    Ok(())
}

/// The form with `name` labelled and required, `address` moved under `contact`, its box moved and
/// `name` shown again on the last page; and one line for each of those fields.
pub(crate) fn configure(bytes: Vec<u8>) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let form = doc.form()?;
    let field = |name: &str| {
        form.fields
            .iter()
            .find(|f| f.name == name)
            .ok_or_else(|| format!("the form has no field called {name}"))
    };
    let (name, address) = (field("name")?, field("address")?);
    let widget = address.widgets.first().ok_or("the address has no widget")?;
    let last = doc.page_info(doc.page_count()?.saturating_sub(1))?.id;
    let again = UserSpaceRect::from_corners(140.0, 700.0, 300.0, 720.0);
    let moved = UserSpaceRect::from_corners(140.0, 640.0, 360.0, 664.0);
    let ops: Vec<Op> = vec![
        UpdateFieldDef::new(name.id.parse()?)
            .with_tooltip("Your full name")
            .with_flags(FieldFlags::REQUIRED)
            .into(),
        RenameField::new(address.id.parse()?, "contact.address").into(),
        MoveWidget::new(widget.id.parse()?, moved).into(),
        AddWidget::new(name.id.parse()?, WidgetSpec::new(last, again)).into(),
    ];
    doc.apply(ops)?;

    let lines: Vec<String> = (doc.form()?.fields.iter())
        .filter(|f| f.name == "name" || f.name == "contact.address")
        .map(|f| {
            let tip = f.tooltip.as_deref().unwrap_or("no label");
            format!("{}: {tip}, {} widget(s)\n", f.name, f.widgets.len())
        })
        .collect();
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental))?;
    Ok((lines.concat(), saved.bytes))
}
