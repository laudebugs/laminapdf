//! [`StripActiveContent`](super::StripActiveContent)'s removals (ISO 32000-2 §12.6, §12.7.9;
//! E11 plan §2.3): the document's `/OpenAction` action and named scripts, every `/AA`
//! dictionary, every `/A` whose actions run a script, launch, submit, import or leave the file
//! (`GoToR`, `URI`), and the form's XFA part with its packet streams.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_cos::{Dict, Object, tolerant};
use laminapdf_model::{set_catalog_entry, set_names_entry};

use super::report::{Removed, RemovedKind, SanitiseReport, SanitiseWarning};
use super::walk::{MAX_CHAIN, delete, direct_annotations, every_object, number, object_ref};
use crate::error::Result;
use crate::pages::edit_form;

/// One action of a chain a trigger fires.
struct Link {
    object: Option<u32>,
    kind: String,
    /// It runs a script, launches, submits, imports or leaves the file: removed wherever it
    /// is, so its object is deleted too.
    outward: bool,
}

/// Whether an action of kind `s` (with dictionary `dict`) acts outside the page: a script, a
/// launch, a form submission or import, a link out of the file, or a rendition carrying a
/// script (§12.6.4.14's `/JS`).
fn outward(s: &[u8], dict: &Dict) -> bool {
    matches!(
        s,
        b"JavaScript" | b"Launch" | b"SubmitForm" | b"ImportData" | b"GoToR" | b"URI"
    ) || (s == b"Rendition" && dict.contains_key("JS"))
}

/// The actions `start` fires: the action itself and those its `/Next` reaches (a dictionary or
/// an array of them), each once, within [`MAX_CHAIN`] steps.
fn chain(doc: &laminapdf_model::Document, start: &Object) -> Result<Vec<Link>> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![start.clone()];
    let mut steps = 0_usize;
    while let Some(obj) = stack.pop() {
        steps += 1;
        if steps > MAX_CHAIN {
            break;
        }
        let object = number(&obj);
        if let Some(n) = object
            && !seen.insert(n)
        {
            continue;
        }
        let Some(value) = tolerant(doc.cos().deref(&obj))? else {
            continue;
        };
        if let Some(items) = value.as_array() {
            stack.extend(items.iter().rev().cloned());
            continue;
        }
        let Some(dict) = value.as_dict() else { continue };
        let Some(s) = dict.get_name("S") else { continue };
        out.push(Link {
            object,
            kind: String::from_utf8_lossy(s).into_owned(),
            outward: outward(s, dict),
        });
        if let Some(next) = dict.get("Next") {
            stack.push(next.clone());
        }
    }
    Ok(out)
}

/// The fully qualified name of each form field, by the object numbers of the field, the
/// objects that share its name and its widgets: whose `/AA` keystroke and format scripts are
/// the field's formatting.
/// The names come in the form's order too.
fn field_names(doc: &laminapdf_model::Document) -> Result<(BTreeMap<u32, String>, Vec<String>)> {
    let mut names = BTreeMap::new();
    let mut order = Vec::new();
    for field in doc.form()?.fields {
        order.push(field.name.clone());
        let objects = std::iter::once(field.id.as_lamina_id())
            .chain(field.shared.iter().map(laminapdf_model::FieldId::as_lamina_id))
            .chain(field.widgets.iter().map(|w| w.id.as_lamina_id()));
        for id in objects {
            if let Some(r) = id.obj_ref() {
                names.entry(r.num).or_insert_with(|| field.name.clone());
            }
        }
    }
    Ok((names, order))
}

/// Removes the actions `trigger`'s value fires, listing each.
struct Stripper<'r> {
    report: &'r mut SanitiseReport,
    /// Outward actions' objects, deleted once every trigger is cut.
    doomed: BTreeSet<u32>,
}

impl Stripper<'_> {
    fn list(&mut self, links: Vec<Link>, holder: Option<u32>, trigger: &str) {
        for link in links {
            if link.outward
                && let Some(n) = link.object
            {
                self.doomed.insert(n);
            }
            self.report.active_content.push(
                Removed::new(RemovedKind::Action, link.object)
                    .held_by(holder)
                    .of_subtype(Some(link.kind))
                    .fired_by(trigger.to_owned()),
            );
        }
    }
}

impl Stripper<'_> {
    /// Takes out of `dict` (held by `holder`) its `/AA` and every `/A` or `/PA` whose actions
    /// act outside the page, listing each action; a field's format or keystroke script adds its
    /// name to `losing_format`. Whether it changed `dict`.
    fn strip_dict(
        &mut self,
        doc: &laminapdf_model::Document,
        dict: &mut Dict,
        holder: Option<u32>,
        field: Option<&String>,
        losing_format: &mut Vec<String>,
    ) -> Result<bool> {
        // An action dictionary's own `/Next` is handled through the chain that reaches it.
        if dict.contains_key("S") && !dict.contains_key("Subtype") {
            return Ok(false);
        }
        let mut changed = false;
        for key in ["A", "PA"] {
            if let Some(a) = dict.get(key) {
                let links = chain(doc, a)?;
                if links.iter().any(|l| l.outward) {
                    self.list(links, holder, key);
                    dict.remove(key);
                    changed = true;
                }
            }
        }
        let Some(aa) = dict.remove("AA") else {
            return Ok(changed);
        };
        if let Some(aa) = tolerant(doc.cos().deref(&aa))?
            && let Some(aa) = aa.as_dict()
        {
            if (aa.contains_key("F") || aa.contains_key("K"))
                && let Some(name) = field
                && !losing_format.contains(name)
            {
                losing_format.push(name.clone());
            }
            for (trigger, action) in aa.iter() {
                let links = chain(doc, action)?;
                self.list(
                    links,
                    holder,
                    &format!("AA/{}", String::from_utf8_lossy(trigger.as_bytes())),
                );
            }
        }
        Ok(true)
    }
}

pub(super) fn strip(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport) -> Result<()> {
    let (fields, order) = field_names(doc)?;
    let catalog_num = doc.trailer().get("Root").and_then(number);
    let catalog = doc.catalog()?;
    let mut s = Stripper {
        report,
        doomed: BTreeSet::new(),
    };
    // An `/OpenAction` array is a destination, which stays (§12.3.2).
    if let Some(open) = catalog.get("OpenAction")
        && tolerant(doc.cos().deref(open))?.is_some_and(|o| o.as_dict().is_some())
    {
        let links = chain(doc, open)?;
        s.list(links, catalog_num, "OpenAction");
        set_catalog_entry(&mut doc.cos_mut().edit(), "OpenAction", None)?;
    }
    let scripts = match doc.name_tree("JavaScript")? {
        Some(tree) => Some(tree.entries()?),
        None => None,
    };
    if let Some(entries) = scripts {
        for (_, action) in entries {
            let links = chain(doc, &action)?;
            s.list(links, catalog_num, "JavaScript");
        }
        set_names_entry(&mut doc.cos_mut().edit(), "JavaScript", None)?;
    }
    strip_xfa(doc, s.report)?;
    let mut losing_format: Vec<String> = Vec::new();
    for (num, object) in every_object(doc)? {
        let (mut edited, holder) = ((*object).clone(), Some(num));
        let dict = match &mut edited {
            Object::Dict(d) => d,
            Object::Stream(st) => &mut st.dict,
            _ => continue,
        };
        if s.strip_dict(doc, dict, holder, fields.get(&num), &mut losing_format)? {
            let r = object_ref(doc, num);
            doc.cos_mut().edit().set(r, edited)?;
        }
    }
    direct_annotations(doc, |doc, dict, page| {
        s.strip_dict(doc, dict, Some(page), None, &mut losing_format)
    })?;
    let doomed = std::mem::take(&mut s.doomed);
    for n in doomed {
        delete(doc, n)?;
    }
    if !losing_format.is_empty() {
        losing_format.sort_by_key(|n| order.iter().position(|o| o == n));
        report
            .warnings
            .push(SanitiseWarning::FieldFormattingRemoved { fields: losing_format });
    }
    Ok(())
}

/// Removes `/AcroForm /XFA` whole (a stream, or an array of names and packet streams) with its
/// packets, and the catalog's `/NeedsRendering`. The `AcroForm` fields stay as the static
/// fallback; a form with none was XFA only, which the report says.
fn strip_xfa(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport) -> Result<()> {
    let form = doc.form()?;
    if !form.has_xfa {
        return Ok(());
    }
    let acro = doc.catalog()?.get("AcroForm").cloned();
    let xfa = match acro {
        Some(acro) => tolerant(doc.cos().deref(&acro))?.and_then(|a| a.as_dict().and_then(|d| d.get("XFA").cloned())),
        None => None,
    };
    let Some(xfa) = xfa else { return Ok(()) };
    let acro_num = doc.catalog()?.get("AcroForm").and_then(number);
    report
        .active_content
        .push(Removed::new(RemovedKind::Xfa, number(&xfa)).held_by(acro_num));
    let mut packets: Vec<u32> = Vec::new();
    if let Some(value) = tolerant(doc.cos().deref(&xfa))? {
        match value.as_array() {
            Some(items) => packets.extend(items.iter().take(MAX_CHAIN).filter_map(number)),
            None => packets.extend(number(&xfa)),
        }
    }
    // The array's own object, when it has one, is the `Xfa` item; its members are packets.
    packets.retain(|p| Some(*p) != number(&xfa));
    edit_form(doc, |f| {
        f.remove("XFA");
    })?;
    if doc.catalog()?.contains_key("NeedsRendering") {
        set_catalog_entry(&mut doc.cos_mut().edit(), "NeedsRendering", None)?;
    }
    for p in &packets {
        report
            .active_content
            .push(Removed::new(RemovedKind::XfaPacket, Some(*p)).held_by(number(&xfa).or(acro_num)));
        delete(doc, *p)?;
    }
    if let Some(n) = number(&xfa) {
        delete(doc, n)?;
    }
    if form.fields.is_empty() {
        report.warnings.push(SanitiseWarning::XfaOnlyContentRemoved);
    }
    Ok(())
}
