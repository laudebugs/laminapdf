//! Flattens fillable forms for `fixtures/forms/flat/`: `tools/fixtures/flat_forms.py` sets
//! `LAMINA_PDF_FLAT_FORMS_IN` to a folder of fillable PDFs and `LAMINA_PDF_FLAT_FORMS_OUT` to
//! where the flat copies go. Signature fields stay, as `FlattenForm` leaves them. Without the variables it does nothing.

use laminapdf::{Document, FlattenIntent, OpenOptions, SaveOptions};

#[test]
#[ignore = "run by tools/fixtures/flat_forms.py"]
fn flatten_every_form() {
    let (Some(input), Some(output)) = (
        std::env::var_os("LAMINA_PDF_FLAT_FORMS_IN"),
        std::env::var_os("LAMINA_PDF_FLAT_FORMS_OUT"),
    ) else {
        return;
    };
    std::fs::create_dir_all(&output).unwrap();
    let mut names: Vec<_> = std::fs::read_dir(&input)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "pdf"))
        .collect();
    names.sort();
    for path in names {
        let mut doc = Document::open_bytes(std::fs::read(&path).unwrap(), OpenOptions::default()).unwrap();
        doc.flatten_form(None, FlattenIntent::Print).unwrap();
        let saved = doc
            .save(&SaveOptions::default().with_invalidate_signatures(true))
            .unwrap();
        std::fs::write(
            std::path::Path::new(&output).join(path.file_name().unwrap()),
            saved.bytes,
        )
        .unwrap();
    }
}
