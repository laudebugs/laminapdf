//! Remove what a PDF hides before you share it: metadata, attachments, scripts, comments and
//! hidden content (layers that are off, text no one can see), with a report of every item removed. The save rewrites the whole file, so no earlier
//! revision keeps what was removed.
//!
//! ```sh
//! cargo run -p laminapdf --example sanitise_a_file -- file.pdf [out-dir]
//! ```

use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use laminapdf::{Document, Op, OpenOptions, Sanitise, SaveOptions};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: sanitise_a_file file.pdf [out-dir]";
    let file = PathBuf::from(args.next().ok_or(usage)?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let (report, clean) = sanitise(std::fs::read(file)?)?;
    print!("{report}");
    std::fs::write(out.join("sanitise_a_file.pdf"), clean)?;
    Ok(())
}

/// What removing every category took out of `bytes`, as text, and the file as it saves.
pub(crate) fn sanitise(bytes: Vec<u8>) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let edited = doc.apply(vec![Op::from(Sanitise::all())])?;
    let report = edited.sanitised.ok_or("a sanitise always reports")?;
    let mut text = String::new();
    for (category, items) in [
        ("metadata", &report.metadata),
        ("attachments", &report.attachments),
        ("active-content", &report.active_content),
        ("annotations", &report.annotations),
        ("hidden-content", &report.hidden_content),
        ("history", &report.history),
    ] {
        writeln!(text, "{category}: {} removed", items.len())?;
    }
    writeln!(text, "hidden content kept: {}", report.hidden_kept.len())?;
    for warning in &report.warnings {
        writeln!(text, "warning: {}", warning.code())?;
    }
    Ok((text, doc.save(&SaveOptions::new())?.bytes))
}
