//! Reshape and recolour the vector shapes a page already draws.
//!
//! Reads the first page's shapes with `path_details`, then changes two of them in one edit:
//! pulls the first shape's top edge up by 20 points (every point of its outline keeps its place
//! except the ones on that edge), and gives the second shape an orange fill and a dashed 3-point
//! black stroke. The edit names each shape as `content_objects` lists it, and only the shapes it
//! names are written again: the rest of the page keeps its bytes.
//!
//! ```sh
//! cargo run -p laminapdf --example edit_vector -- in.pdf [out-dir]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{
    AnnotColor, ContentEdit, ContentObjectKind, Document, EditContent, LineSetting, OpenOptions, Outline, OutlineStep,
    PaintSetting, SaveOptions, StrokeDash,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or("usage: edit_vector in.pdf [out-dir]")?);
    let out = PathBuf::from(args.next().unwrap_or_else(|| "target/examples-out".into()));
    std::fs::create_dir_all(&out)?;
    let edited = edit(std::fs::read(input)?)?;
    std::fs::write(out.join("edit_vector.pdf"), edited)?;
    Ok(())
}

/// The document with its first two shapes changed.
pub(crate) fn edit(bytes: Vec<u8>) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let shapes: Vec<_> = doc
        .content_objects(0)?
        .into_iter()
        .filter(|o| o.kind == ContentObjectKind::Path && o.read_only.is_none())
        .collect();
    let [first, second, ..] = shapes.as_slice() else {
        return Err("the page needs two shapes".into());
    };
    let details = doc.path_details(0, first.object)?;
    let page = doc.page_info(0)?.id;
    let edits = vec![
        ContentEdit::EditPath {
            object: first.object,
            path: raise_top_edge(&details.path),
        },
        ContentEdit::SetPaint {
            object: second.object,
            fill: Some(PaintSetting::Colour(AnnotColor::Rgb(1.0, 0.5, 0.0))),
            stroke: Some(PaintSetting::Colour(AnnotColor::Gray(0.0))),
            line: Some(LineSetting::new().with_width(3.0).with_dash(StrokeDash::Dashed)),
        },
    ];
    doc.apply(vec![EditContent::new(page, edits).into()])?;
    Ok(doc.save(&SaveOptions::new())?.bytes)
}

/// `path` with the points on its top edge (the least y, which is the highest on the page) 20
/// points higher. Page space: points from the top-left, y down.
fn raise_top_edge(path: &Outline) -> Outline {
    let ys = path.steps.iter().flat_map(|step| match *step {
        OutlineStep::Move([_, y]) | OutlineStep::Line([_, y]) => vec![y],
        OutlineStep::Curve([_, y1, _, y2, _, y]) => vec![y1, y2, y],
        _ => Vec::new(),
    });
    let top = ys.fold(f64::INFINITY, f64::min);
    let raise = |y: f64| if (y - top).abs() < 1e-6 { y - 20.0 } else { y };
    Outline::new(
        path.steps
            .iter()
            .map(|step| match *step {
                OutlineStep::Move([x, y]) => OutlineStep::Move([x, raise(y)]),
                OutlineStep::Line([x, y]) => OutlineStep::Line([x, raise(y)]),
                OutlineStep::Curve([x1, y1, x2, y2, x, y]) => {
                    OutlineStep::Curve([x1, raise(y1), x2, raise(y2), x, raise(y)])
                }
                other => other,
            })
            .collect(),
    )
}
