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

/// Whether a pattern or a soft mask's group that `resources` name (a graphics state's, or a
/// shading pattern's graphics state's) has no resources of its own, and so may read the page's.
pub(super) fn lends_to_groups(doc: &laminapdf_model::Document, resources: &Dict) -> Result<bool> {
    let resolve = |value: &Object| -> Result<Option<Object>> {
        Ok(laminapdf_cos::tolerant(doc.cos().deref(value))?.map(|o| (*o).clone()))
    };
    // The group of the soft mask the graphics state `state` sets.
    let group_of = |state: &Dict| -> Result<Option<Dict>> {
        let Some(mask) = state.get("SMask").map(resolve).transpose()?.flatten() else {
            return Ok(None);
        };
        let Some(group) = mask.as_dict().and_then(|m| m.get("G").cloned()) else {
            return Ok(None);
        };
        Ok(match resolve(&group)? {
            Some(Object::Stream(s)) => Some(s.dict),
            _ => None,
        })
    };
    let mut lacking = false;
    for category in ["Pattern", "ExtGState"] {
        let Some(entries) = resources.get(category).map(resolve).transpose()?.flatten() else {
            continue;
        };
        let Some(entries) = entries.as_dict() else { continue };
        for (_, entry) in entries.iter() {
            let streams = match resolve(entry)? {
                Some(Object::Stream(s)) => vec![s.dict],
                // A graphics state, or a shading pattern with one of its own.
                Some(Object::Dict(d)) => {
                    let state = match d.get("ExtGState") {
                        Some(state) => resolve(state)?.and_then(|o| o.as_dict().cloned()),
                        None => Some(d),
                    };
                    match state {
                        Some(state) => group_of(&state)?.into_iter().collect(),
                        None => Vec::new(),
                    }
                }
                _ => Vec::new(),
            };
            lacking |= streams.iter().any(|d| d.get("Resources").is_none());
        }
    }
    Ok(lacking)
}
