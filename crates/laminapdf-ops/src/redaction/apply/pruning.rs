//! The page's own resources and content once applying is done with it: which content streams
//! it draws (so the ones it stopped drawing are originals for the draw graph), and the names
//! its content no longer uses, which leave its own resources.

use std::collections::BTreeSet;

use laminapdf_content::{ContentOps, ContentOwner, PageContentWriter};
use laminapdf_cos::{Dict, Object};

use crate::error::Result;

/// Every content stream page `index` draws now (and the array holding them, when that is an
/// object of its own).
pub(super) fn contents_of(doc: &laminapdf_model::Document, index: usize) -> Result<BTreeSet<u32>> {
    let pages = doc.pages()?;
    let Some(page) = pages.get(index) else {
        return Ok(BTreeSet::new());
    };
    let Some(contents) = page.cos().dict.get("Contents") else {
        return Ok(BTreeSet::new());
    };
    let mut out: BTreeSet<u32> = contents.as_ref().map(|r| r.num).into_iter().collect();
    if let Some(Object::Array(items)) = laminapdf_cos::tolerant(doc.cos().deref(contents))?.as_deref() {
        out.extend(items.iter().filter_map(Object::as_ref).map(|r| r.num));
    }
    Ok(out)
}

/// Takes out of page `index`'s own resources every name its content no longer uses: the forms
/// it copied, and what only the removed text drew. Left alone when something the page draws
/// reads the page's resources for want of its own.
pub(super) fn prune_resources(doc: &mut laminapdf_model::Document, index: usize) -> Result<()> {
    let (cos_page, unused) = {
        let pages = doc.pages()?;
        let Some(page) = pages.get(index) else { return Ok(()) };
        let Some(resources) = page.resources() else {
            return Ok(());
        };
        if crate::content::borrows_resources(doc, resources) || lends_to_groups(doc, resources)? {
            return Ok(());
        }
        let Ok(ir) = ContentOps::read_page(doc, page.cos(), ContentOwner::Page(page.id().clone())) else {
            return Ok(());
        };
        let used = ir.resource_names();
        let mut unused = BTreeSet::new();
        for category in [
            "XObject",
            "Font",
            "ExtGState",
            "Shading",
            "Pattern",
            "ColorSpace",
            "Properties",
        ] {
            let Some(value) = resources.get(category) else { continue };
            let Some(entries) = laminapdf_cos::tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned())
            else {
                continue;
            };
            for (name, _) in entries.iter() {
                let named = laminapdf_content::ResourceName::new(category, name.clone());
                if !used.contains(&named) {
                    unused.insert(named);
                }
            }
        }
        (page.cos().clone(), unused)
    };
    if unused.is_empty() {
        return Ok(());
    }
    PageContentWriter::new(doc.cos_mut().edit(), &cos_page)?.remove_resources(&unused)?;
    Ok(())
}

/// Whether a pattern or a soft mask's group that `resources` name has no resources of its own,
/// and so may read the page's.
pub(super) fn lends_to_groups(doc: &laminapdf_model::Document, resources: &Dict) -> Result<bool> {
    let streams = |category: &str| -> Result<Vec<Dict>> {
        let Some(value) = resources.get(category) else {
            return Ok(Vec::new());
        };
        let Some(entries) = laminapdf_cos::tolerant(doc.cos().deref(value))?.and_then(|o| o.as_dict().cloned()) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (_, entry) in entries.iter() {
            let Some(object) = laminapdf_cos::tolerant(doc.cos().deref(entry))? else {
                continue;
            };
            match &*object {
                Object::Stream(s) => out.push(s.dict.clone()),
                Object::Dict(d) => {
                    // A graphics state: its soft mask's group.
                    let group = d
                        .get("SMask")
                        .map(|m| laminapdf_cos::tolerant(doc.cos().deref(m)))
                        .transpose()?
                        .flatten()
                        .and_then(|m| m.as_dict().and_then(|m| m.get("G").cloned()));
                    if let Some(group) = group
                        && let Some(Object::Stream(s)) = laminapdf_cos::tolerant(doc.cos().deref(&group))?.as_deref()
                    {
                        out.push(s.dict.clone());
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    };
    Ok(streams("Pattern")?
        .into_iter()
        .chain(streams("ExtGState")?)
        .any(|d| d.get("Resources").is_none()))
}
