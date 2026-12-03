//! What [`StripHiddenContent`](crate::StripHiddenContent) does beyond page content: the
//! annotations an off group hides or that lie wholly off the page, and the off groups
//! themselves out of `/OCProperties`.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_cos::{Object, tolerant};
use laminapdf_model::{AnnotId, AnnotLink, AnnotSubtype, OffPage, PageId, Visibility};

use super::super::annotations;
use super::super::report::{KeptItem, KeptKind, SanitiseReport};
use super::super::walk::{self, Budget};
use super::Layers;
use crate::annot::every_annotation;
use crate::error::{Error, Result};

/// What happens to an annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// Nothing hides it.
    Stays,
    /// An off group hides it, or it lies wholly off the page: it goes.
    Goes,
    /// Hidden so, but a form field's widget: it stays and is listed.
    Field,
    /// Its group can't be decided: it stays and is listed.
    Undecided,
    /// Its `/Rect` is off the page, but as a viewer draws it, it may reach onto it: it stays
    /// and is listed.
    NearEdge,
}

/// What the strip does with each annotation of the document, by its own group and by where it
/// lies (`off`, [`laminapdf_model::Document::off_page_annotations`]). Unapplied redactions
/// aren't judged: they always stay.
pub(super) fn fate(
    doc: &laminapdf_model::Document,
    link: &AnnotLink,
    off: &BTreeMap<AnnotId, OffPage>,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<Fate> {
    if link.subtype == AnnotSubtype::Redact {
        return Ok(Fate::Stays);
    }
    let layer = match link.id.as_lamina_id().obj_ref() {
        Some(r) => match tolerant(doc.object(r.num))?.and_then(|o| walk::dict_of(&o).cloned()) {
            Some(dict) => annotation_state(doc, &dict, layers, budget)?,
            None => Visibility::Visible,
        },
        None => Visibility::Visible,
    };
    let place = off.get(&link.id).copied();
    Ok(if layer == Visibility::Hidden || place == Some(OffPage::Outside) {
        if link.subtype == AnnotSubtype::Widget {
            Fate::Field
        } else {
            Fate::Goes
        }
    } else if layer == Visibility::Unknown {
        Fate::Undecided
    } else if place.is_some() {
        Fate::NearEdge
    } else {
        Fate::Stays
    })
}

/// Removes the annotations an off group hides, through their own `/OC` or the one of the
/// appearance they show, and those that lie wholly off the page, with their popups; but form
/// fields' widgets stay and are listed, and unapplied redactions always stay and are listed:
/// removing one would hide that a redaction never happened.
pub(super) fn annotations(
    doc: &mut laminapdf_model::Document,
    layers: &mut Layers,
    report: &mut SanitiseReport,
    pages: &mut BTreeSet<PageId>,
    budget: &Budget,
) -> Result<()> {
    let all = every_annotation(doc)?;
    let off = doc.off_page_annotations()?;
    let mut doomed: BTreeSet<AnnotId> = BTreeSet::new();
    for (index, (_, links)) in all.iter().enumerate() {
        let index = u32::try_from(index).ok();
        for link in links {
            budget.charge()?;
            let number = link.id.as_lamina_id().obj_ref().map(|r| r.num);
            let kept = if link.subtype == AnnotSubtype::Redact {
                KeptKind::RedactionMark
            } else {
                match fate(doc, link, &off, layers, budget)? {
                    Fate::Stays => continue,
                    Fate::Goes => {
                        doomed.insert(link.id.clone());
                        continue;
                    }
                    Fate::Field => KeptKind::FormField,
                    Fate::Undecided => KeptKind::UndecidedLayer,
                    Fate::NearEdge => KeptKind::NearPageEdge,
                }
            };
            report.hidden_kept.push(KeptItem::new(kept, number, index, 1));
        }
    }
    if doomed.is_empty() {
        return Ok(());
    }
    let (removed, touched) = annotations::remove(doc, |l| doomed.contains(&l.id), false, budget)?;
    report.hidden_content.extend(removed);
    pages.extend(touched);
    Ok(())
}

/// Whether an annotation shows: its own `/OC`, and the `/OC` of the normal appearance it shows
/// (the one stream, or the one its `/AS` picks), both read through references. A normal
/// appearance in an off layer with a rollover or down appearance that would show leaves it
/// undecided.
pub(super) fn annotation_state(
    doc: &laminapdf_model::Document,
    dict: &laminapdf_cos::Dict,
    layers: &mut Layers,
    budget: &Budget,
) -> Result<Visibility> {
    let own = match dict.get("OC") {
        Some(oc) => layers.state(doc, oc, budget)?,
        None => Visibility::Visible,
    };
    let resolve = |value: Option<&Object>| -> Result<Option<Object>> {
        Ok(match value {
            Some(v) => tolerant(doc.cos().deref(v))?.as_deref().cloned(),
            None => None,
        })
    };
    let appearances = resolve(dict.get("AP"))?;
    let state_name = walk::name(doc, dict, "AS")?;
    // The appearance stream a key of `/AP` shows: the one stream, or the one `/AS` picks.
    let mut shown = |key: &str| -> Result<Option<Visibility>> {
        let entry = resolve(
            appearances
                .as_ref()
                .and_then(|ap| ap.as_dict())
                .and_then(|ap| ap.get(key)),
        )?;
        let stream = match entry {
            None => return Ok(None),
            Some(Object::Dict(states)) => match &state_name {
                Some(state) => resolve(
                    states
                        .iter()
                        .find(|(k, _)| k.as_bytes() == state.as_slice())
                        .map(|(_, v)| v),
                )?,
                None => None,
            },
            other => other,
        };
        Ok(Some(
            match stream.as_ref().and_then(walk::dict_of).and_then(|d| d.get("OC")) {
                Some(oc) => layers.state(doc, oc, budget)?,
                None => Visibility::Visible,
            },
        ))
    };
    let normal = shown("N")?.unwrap_or(Visibility::Visible);
    // A rollover or down appearance that would still show leaves it undecided.
    let other = [shown("R")?, shown("D")?]
        .into_iter()
        .flatten()
        .any(|state| state != Visibility::Hidden);
    let normal = if normal == Visibility::Hidden && other {
        Visibility::Unknown
    } else {
        normal
    };
    Ok(super::within(own, normal))
}

/// Takes the groups `gone` out of `/OCProperties`: `/OCGs`, and each configuration's `/ON`,
/// `/OFF`, `/Order` (an order's nested arrays left without a group go too), `/RBGroups`,
/// `/Locked` and `/AS` usage lists. The pieces are written back as direct objects of a new
/// `/OCProperties`; without a group left, `/OCProperties` goes.
pub(super) fn prune_properties(
    doc: &mut laminapdf_model::Document,
    gone: &BTreeSet<u32>,
    budget: &Budget,
) -> Result<()> {
    if gone.is_empty() {
        return Ok(());
    }
    let catalog = doc.catalog()?;
    let Some(value) = catalog.get("OCProperties") else {
        return Ok(());
    };
    let Some(Object::Dict(mut properties)) = tolerant(doc.cos().deref(value))?.as_deref().cloned() else {
        return Ok(());
    };
    let resolve = |doc: &laminapdf_model::Document, value: &Object| -> Result<Option<Object>> {
        Ok(tolerant(doc.cos().deref(value))?.as_deref().cloned())
    };
    let groups = match properties.get("OCGs").map(|v| resolve(doc, v)).transpose()?.flatten() {
        Some(Object::Array(items)) => prune_array(doc, &items, gone, budget, 0)?,
        _ => Vec::new(),
    };
    if groups.is_empty() {
        laminapdf_model::set_catalog_entry(&mut doc.cos_mut().edit(), "OCProperties", None)?;
        return Ok(());
    }
    properties.insert("OCGs", Object::Array(groups));
    let prune_config = |doc: &laminapdf_model::Document, config: &Object| -> Result<Object> {
        let Some(Object::Dict(mut d)) = resolve(doc, config)? else {
            return Ok(config.clone());
        };
        for key in ["ON", "OFF", "Order", "RBGroups", "Locked"] {
            if let Some(Some(Object::Array(items))) = d.get(key).map(|v| resolve(doc, v)).transpose()? {
                d.insert(key, Object::Array(prune_array(doc, &items, gone, budget, 0)?));
            }
        }
        if let Some(Some(Object::Array(usages))) = d.get("AS").map(|v| resolve(doc, v)).transpose()? {
            let mut out = Vec::with_capacity(usages.len());
            for usage in usages {
                budget.charge()?;
                if let Some(Object::Dict(mut u)) = resolve(doc, &usage)? {
                    if let Some(Some(Object::Array(items))) = u.get("OCGs").map(|v| resolve(doc, v)).transpose()? {
                        u.insert("OCGs", Object::Array(prune_array(doc, &items, gone, budget, 0)?));
                    }
                    out.push(Object::Dict(u));
                }
            }
            d.insert("AS", Object::Array(out));
        }
        Ok(Object::Dict(d))
    };
    if let Some(d) = properties.get("D").cloned() {
        let d = prune_config(doc, &d)?;
        properties.insert("D", d);
    }
    if let Some(Some(Object::Array(configs))) = properties.get("Configs").map(|v| resolve(doc, v)).transpose()? {
        let mut out = Vec::with_capacity(configs.len());
        for config in configs {
            budget.charge()?;
            out.push(prune_config(doc, &config)?);
        }
        properties.insert("Configs", Object::Array(out));
    }
    laminapdf_model::set_catalog_entry(
        &mut doc.cos_mut().edit(),
        "OCProperties",
        Some(Object::Dict(properties)),
    )?;
    Ok(())
}

/// `items` without references to `gone`; a nested array is pruned too, and goes when no group is
/// left in it (a label alone names nothing).
fn prune_array(
    doc: &laminapdf_model::Document,
    items: &[Object],
    gone: &BTreeSet<u32>,
    budget: &Budget,
    depth: usize,
) -> Result<Vec<Object>> {
    budget.charge()?;
    if depth > 64 {
        return Err(Error::SanitiseLimit);
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if item.as_ref().is_some_and(|r| gone.contains(&r.num)) {
            continue;
        }
        let nested = match item {
            Object::Array(inner) => Some(inner.clone()),
            Object::Ref(_) => match tolerant(doc.cos().deref(item))?.as_deref() {
                Some(Object::Array(inner)) => Some(inner.clone()),
                _ => None,
            },
            _ => None,
        };
        match nested {
            Some(inner) => {
                let pruned = prune_array(doc, &inner, gone, budget, depth + 1)?;
                if pruned.iter().any(|o| !matches!(o, Object::String(_))) {
                    out.push(Object::Array(pruned));
                }
            }
            None => out.push(item.clone()),
        }
    }
    Ok(out)
}
