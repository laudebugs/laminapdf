//! Make a sign-up form on a page that has none: text fields, a drop-down list, a check box, radio
//! buttons and a push button, each placed beside the label the page already prints.
//!
//! Each field is one op with its kind, its name and where its widgets go. The op draws the
//! widgets, creates the document's form if it has none, and refuses a name another field holds.
//! The new fields fill in any PDF reader, and the save appends them after the original bytes.
//!
//! ```sh
//! cargo run -p laminapdf --example author_form -- page.pdf [out-dir]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{
    ButtonAction, CreateField, Document, FieldFlags, FieldOption, FieldSpec, FieldValue, Op, OpenOptions, SaveMode,
    SaveOptions, SubmitEncoding, UserSpaceRect, WidgetSpec,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or("usage: author_form page.pdf [out-dir]")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let (report, form) = author(std::fs::read(input)?)?;
    print!("{report}");
    std::fs::write(out.join("author_form.pdf"), form)?;
    Ok(())
}

/// Where the fields start and how large they are, in points from the page's lower left; each
/// row down the page is `ROW` below the last, as the page's printed labels are.
const LEFT: f64 = 140.0;
const TOP: f64 = 700.0;
const ROW: f64 = 40.0;
const WIDTH: f64 = 160.0;
const HEIGHT: f64 = 20.0;
const BOX: f64 = 16.0;

/// The page with the sign-up form added, and one line for each field it now has.
pub(crate) fn author(bytes: Vec<u8>) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let page = doc.page_info(0)?.id;
    let at = |row: f64, width: f64, height: f64| {
        let y = TOP - ROW * row;
        WidgetSpec::new(
            page.clone(),
            UserSpaceRect::from_corners(LEFT, y, LEFT + width, y + height),
        )
    };
    let mut fields = text_fields(&at);
    fields.extend(choice_fields(&at));
    doc.apply(fields.into_iter().map(Op::from).collect())?;

    let lines: Vec<String> = (doc.form()?.fields.iter())
        .map(|f| format!("{} ({}): {} widget(s)\n", f.name, f.kind.as_str(), f.widgets.len()))
        .collect();
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental))?;
    Ok((lines.concat(), saved.bytes))
}

fn text_fields(at: &dyn Fn(f64, f64, f64) -> WidgetSpec) -> Vec<CreateField> {
    vec![
        CreateField::new("name", FieldSpec::text(), vec![at(0.0, WIDTH, HEIGHT)]).with_tooltip("Your name"),
        CreateField::new("email", FieldSpec::text(), vec![at(1.0, WIDTH, HEIGHT)])
            .with_tooltip("Your email address")
            .with_flags(FieldFlags::REQUIRED),
    ]
}

/// The choices, below the text fields.
fn choice_fields(at: &dyn Fn(f64, f64, f64) -> WidgetSpec) -> Vec<CreateField> {
    let countries = vec![
        FieldOption::new("UK").shown_as("United Kingdom"),
        FieldOption::new("FR"),
    ];
    let plans = vec![at(4.0, BOX, BOX).exporting("free"), at(5.0, BOX, BOX).exporting("team")];
    let submit = ButtonAction::SubmitForm {
        url: "https://example.org/sign-up".to_owned(),
        format: SubmitEncoding::Html,
        fields: Vec::new(),
        include: true,
    };
    let button = FieldSpec::PushButton {
        caption: "Sign up".to_owned(),
        action: Some(submit),
    };
    let list = FieldSpec::ComboBox {
        options: countries,
        editable: false,
    };
    vec![
        CreateField::new("country", list, vec![at(2.0, WIDTH, HEIGHT)])
            .with_value(FieldValue::Choice(vec!["UK".to_owned()])),
        CreateField::new("newsletter", FieldSpec::CheckBox, vec![at(3.0, BOX, BOX)]),
        CreateField::new("plan", FieldSpec::radio_group(), plans)
            .with_value(FieldValue::Button(Some("free".to_owned()))),
        CreateField::new("send", button, vec![at(6.0, WIDTH / 2.0, HEIGHT)]),
    ]
}
