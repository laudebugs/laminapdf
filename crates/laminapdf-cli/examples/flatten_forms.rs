//! Flattens every fillable PDF in a folder into another, for `fixtures/forms/flat/`:
//! `tools/fixtures/flat_forms.py` runs it. Signature fields stay, as `FlattenForm` leaves them.
//!
//! ```sh
//! cargo run -p laminapdf-cli --example flatten-forms -- <fillable-dir> <flat-dir>
//! ```

use std::error::Error;
use std::path::Path;

use laminapdf::{Document, FlattenIntent, OpenOptions, SaveOptions};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        return Err("usage: flatten-forms <fillable-dir> <flat-dir>".into());
    };
    std::fs::create_dir_all(&output)?;
    let mut names: Vec<_> = std::fs::read_dir(&input)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    names.retain(|p| p.extension().is_some_and(|e| e == "pdf"));
    names.sort();
    for path in names {
        let mut doc = Document::open_bytes(std::fs::read(&path)?, OpenOptions::default())?;
        doc.flatten_form(None, FlattenIntent::Print)?;
        // A usage-rights signature (Reader-extended forms) can't survive any edit.
        let saved = doc.save(&SaveOptions::default().with_invalidate_signatures(true))?;
        let name = path.file_name().ok_or("a file without a name")?;
        std::fs::write(Path::new(&output).join(name), saved.bytes)?;
        println!("{}", path.display());
    }
    Ok(())
}
