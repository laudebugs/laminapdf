//! Add a total to a form: two price fields that show dollars and take only whole numbers
//! above zero, and a total that adds them up and shows the sum the same way.
//!
//! The ops write the helper calls Acrobat writes (`AFNumber_Format`, `AFRange_Validate`,
//! `AFSimple_Calculate`) on each field and list the total in the form's calculation order, so the
//! total adds up in Acrobat, pdf.js and Lamina PDF alike. Nothing is run: Lamina PDF does the
//! work of each helper itself. Setting a price then recalculates the total. The save appends the
//! changes after the original bytes.
//!
//! ```sh
//! cargo run -p laminapdf --example add_a_total -- form.pdf [out-dir]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{
    CalculateSpec, CreateField, Document, FieldId, FieldSpec, FieldValue, FormatSpec, FunctionSpec, Op, OpenOptions,
    SaveMode, SaveOptions, SetCalculationOrder, SetFieldBehaviour, SetFieldValue, UserSpaceRect, ValidateSpec,
    WidgetSpec,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or("usage: add_a_total form.pdf [out-dir]")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let (report, form) = add_a_total(std::fs::read(input)?)?;
    print!("{report}");
    std::fs::write(out.join("add_a_total.pdf"), form)?;
    Ok(())
}

/// The form with fields `price1`, `price2` and `total` on its first page, the first two set to
/// 10 and 2.5; and one line saying what the total holds and shows.
pub(crate) fn add_a_total(bytes: Vec<u8>) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let page = doc.page_info(0)?.id;
    let field = |name: &str, y: f64| -> Op {
        CreateField::new(
            name,
            FieldSpec::text(),
            vec![WidgetSpec::new(
                page.clone(),
                UserSpaceRect::from_corners(140.0, y, 300.0, y + 20.0),
            )],
        )
        .into()
    };
    let made = doc.apply(vec![
        field("price1", 100.0),
        field("price2", 140.0),
        field("total", 180.0),
    ])?;
    let [price1, price2, total] = <[_; 3]>::try_from(made.created_fields).map_err(|_| "three fields were made")?;
    doc.apply(behaviours(&price1, &price2, &total))?;
    doc.apply(vec![
        SetFieldValue::new(price1, FieldValue::Text("10".into())).into(),
        SetFieldValue::new(price2, FieldValue::Text("2.5".into())).into(),
    ])?;

    let held = doc
        .form()?
        .fields
        .into_iter()
        .find(|f| f.name == "total")
        .and_then(|f| f.value);
    let Some(FieldValue::Text(held)) = held else {
        return Err("the total holds no value".into());
    };
    let shown = doc.validate(&total, &held)?.shown.text;
    let saved = doc.save(&SaveOptions::new().with_mode(SaveMode::Incremental))?;
    Ok((format!("total: holds {held}, shows {shown}\n"), saved.bytes))
}

/// The ops that show every price in dollars, keep it above zero, and make the total their sum.
fn behaviours(price1: &FieldId, price2: &FieldId, total: &FieldId) -> Vec<Op> {
    let dollars = || FormatSpec::Number {
        decimals: 2,
        separator: None,
        negative: None,
        currency: Some("$".to_owned()),
        prepend: true,
    };
    let positive = ValidateSpec::new(Some(0.0), None);
    vec![
        SetFieldBehaviour::new(price1.clone())
            .with_format(Some(dollars()))
            .with_validate(Some(positive))
            .into(),
        SetFieldBehaviour::new(price2.clone())
            .with_format(Some(dollars()))
            .with_validate(Some(positive))
            .into(),
        SetFieldBehaviour::new(total.clone())
            .with_format(Some(dollars()))
            .with_calculate(Some(CalculateSpec::new(FunctionSpec::Sum, ["price1", "price2"])))
            .into(),
        SetCalculationOrder::new(vec![total.clone()]).into(),
    ]
}
