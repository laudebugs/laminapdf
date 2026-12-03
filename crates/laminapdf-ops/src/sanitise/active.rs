//! [`StripActiveContent`](super::StripActiveContent)'s removals (ISO 32000-2 §12.6, §12.7.9,
//! §13.6, §13.7; E11 plan §2.3): the document's named scripts, and in every dictionary at any
//! depth an `/OpenAction` action, every `/AA`, every `/A` or `/PA` whose actions do anything but
//! move within the document, a 3D stream's `/OnInstantiate` and a rich-media `/Scripts` list;
//! then the form's XFA part with its packet streams.
//!
//! Whether something is an action is read from where it sits (the value of `/A`, `/PA`, an
//! `/AA` key, `/OpenAction`, `/Next`, a named script), never from the keys of what holds it, and
//! its `/S` is resolved through a reference. Every chain is walked once for the whole op: each
//! action object's verdict is kept, so a chain many triggers share costs its length once.

use std::collections::{BTreeMap, BTreeSet};

use laminapdf_cos::{Dict, Object, tolerant};
use laminapdf_model::{TargetCheck, set_catalog_entry, set_names_entry};

use super::report::{Removed, RemovedKind, SanitiseReport, SanitiseWarning};
use super::walk::{Budget, EXTERNAL_DATA, MAX_CHAIN, delete, edit_every_dict, every_object, name, number, object_ref};
use crate::error::Result;
use crate::pages::edit_form;

/// The action types that only move within the document, change how it shows or play its own
/// media (§12.6.4): a link or bookmark that fires one of these alone keeps it, unless its target
/// is another file or the web ([`laminapdf_model::Document::action_reaches_outside`]). Any other
/// type, an unknown one, or a `/S` that can't be read, acts outside the page.
const INTERNAL: [&[u8]; 13] = [
    b"GoTo",
    b"GoToE",
    b"GoToDp",
    b"Thread",
    b"Named",
    b"SetOCGState",
    b"Hide",
    b"ResetForm",
    b"Trans",
    b"GoTo3DView",
    b"Sound",
    b"Movie",
    b"Rendition",
];

/// The `/S` of `dict` (an action: it has one) as a name, resolved through a reference; `None`
/// when it can't be read as a name.
fn kind(doc: &laminapdf_model::Document, dict: &Dict) -> Result<Option<Vec<u8>>> {
    name(doc, dict, "S")
}

/// Whether an action of type `kind` (`None`: unreadable) with dictionary `dict` acts outside
/// the page: by its type, or by where an internal type's target is.
fn outward(
    doc: &laminapdf_model::Document,
    kind: Option<&[u8]>,
    dict: &Dict,
    targets: &mut TargetCheck,
    budget: &Budget,
) -> Result<bool> {
    Ok(match kind {
        None => true,
        Some(k) if !INTERNAL.contains(&k) => true,
        Some(_) => reaches_outside(doc, dict, targets, budget)?,
    })
}

/// [`laminapdf_model::Document::action_reaches_outside`] with the op's shared check. The check
/// may take at most what the op's budget has left (past it, it answers yes without reading
/// further); its steps are then charged to the budget.
pub(super) fn reaches_outside(
    doc: &laminapdf_model::Document,
    dict: &Dict,
    targets: &mut TargetCheck,
    budget: &Budget,
) -> Result<bool> {
    budget.charge()?;
    let before = targets.steps();
    targets.set_limit(before.saturating_add(budget.left()));
    let out = doc.action_reaches_outside(dict, targets)?;
    for _ in before..targets.steps() {
        budget.charge()?;
    }
    Ok(out)
}

/// Whether a movie annotation's movie (`/Movie /F`, §13.4) is another file or on the web, with
/// the op's shared check charged as [`reaches_outside`] charges it.
pub(super) fn outward_movie(
    doc: &laminapdf_model::Document,
    annot: &Dict,
    targets: &mut TargetCheck,
    budget: &Budget,
) -> Result<bool> {
    let Some(movie) = annot.get("Movie") else {
        return Ok(false);
    };
    if name(doc, annot, "Subtype")?.as_deref() != Some(b"Movie") {
        return Ok(false);
    }
    budget.charge()?;
    let Some(movie) = tolerant(doc.cos().deref(movie))? else {
        return Ok(false);
    };
    let Some(file) = movie.as_dict().and_then(|m| m.get("F")) else {
        return Ok(false);
    };
    let before = targets.steps();
    targets.set_limit(before.saturating_add(budget.left()));
    let out = doc.file_reaches_outside(file, targets)?;
    for _ in before..targets.steps() {
        budget.charge()?;
    }
    Ok(out)
}

/// What one walk from a trigger found.
struct Chain {
    /// Something in it runs a script, launches, submits, imports or leaves the file, or the walk
    /// couldn't see all of it.
    outward: bool,
    /// The first action's object and `/S`.
    head: (Option<u32>, Option<String>),
    /// The direct outward actions in it, by `/S`: removed with their trigger.
    direct: Vec<String>,
}

/// The walks of one op, sharing what each learned.
struct Actions<'b> {
    /// The op's work budget.
    budget: &'b Budget,
    /// The most links one walk follows ([`MAX_CHAIN`]; less in the tests).
    cap: usize,
    /// Each action object walked to the end: whether what it reaches is outward. A chain that is
    /// outward marks every object it holds so, which may remove an internal action that only
    /// shares the chain: never the other way round.
    verdict: BTreeMap<u32, bool>,
    /// Action objects that go, with their `/S`.
    doomed: BTreeMap<u32, String>,
    /// What checking internal actions' targets has read.
    targets: TargetCheck,
}

impl Actions<'_> {
    /// Walks the actions `start` fires, through `/Next` (a dictionary or an array of them).
    fn walk(&mut self, doc: &laminapdf_model::Document, start: &Object) -> Result<Chain> {
        let mut chain = Chain {
            outward: false,
            head: (None, None),
            direct: Vec::new(),
        };
        let mut visited: Vec<(u32, String)> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut stack = vec![start.clone()];
        let mut steps = 0_usize;
        let mut first = true;
        while let Some(obj) = stack.pop() {
            self.budget.charge()?;
            steps += 1;
            if steps > self.cap {
                // What wasn't seen may run anything: the trigger goes, and so does what was seen.
                chain.outward = true;
                break;
            }
            let object = number(&obj);
            if let Some(n) = object {
                if !seen.insert(n) {
                    continue;
                }
                if let Some(&known) = self.verdict.get(&n) {
                    chain.outward |= known;
                    if first {
                        chain.head = (Some(n), self.doomed.get(&n).cloned());
                        first = false;
                    }
                    continue;
                }
            }
            let Some(value) = tolerant(doc.cos().deref(&obj))? else {
                continue;
            };
            if let Some(items) = value.as_array() {
                stack.extend(items.iter().rev().cloned());
                continue;
            }
            // Without `/S` it is no action (a structure element's attributes, say).
            let Some(dict) = value.as_dict().filter(|d| d.contains_key("S")) else {
                continue;
            };
            let kind = kind(doc, dict)?;
            let name = kind
                .as_deref()
                .map_or_else(|| "?".to_owned(), |k| String::from_utf8_lossy(k).into_owned());
            let out = outward(doc, kind.as_deref(), dict, &mut self.targets, self.budget)?;
            chain.outward |= out;
            let head = first;
            if first {
                chain.head = (object, Some(name.clone()));
                first = false;
            }
            match object {
                Some(n) => visited.push((n, name)),
                // The trigger's own item names a direct first action.
                None if out && !head => chain.direct.push(name),
                None => {}
            }
            if let Some(next) = dict.get("Next") {
                stack.push(next.clone());
            }
        }
        for (n, name) in visited {
            self.verdict.insert(n, chain.outward);
            if chain.outward {
                self.doomed.insert(n, name);
            }
        }
        Ok(chain)
    }
}

/// What the walk over every dictionary collects.
struct Found<'r> {
    report: &'r mut SanitiseReport,
    /// The form fields whose format or keystroke scripts went, by object.
    losing_format: BTreeSet<u32>,
}

impl Found<'_> {
    /// Lists a trigger taken out with the chain it fired.
    fn trigger(&mut self, chain: &Chain, holder: Option<u32>, trigger: &str) {
        self.report.active_content.push(
            Removed::new(RemovedKind::Trigger, chain.head.0)
                .held_by(holder)
                .of_subtype(chain.head.1.clone())
                .fired_by(trigger.to_owned()),
        );
        for kind in &chain.direct {
            self.report.active_content.push(
                Removed::new(RemovedKind::Action, None)
                    .held_by(holder)
                    .of_subtype(Some(kind.clone()))
                    .fired_by(trigger.to_owned()),
            );
        }
    }
}

/// Takes out of `dict` (held by object `holder`) what runs on its own or acts outside the page,
/// listing each trigger. Whether it changed `dict`.
fn strip_dict(
    doc: &laminapdf_model::Document,
    dict: &mut Dict,
    holder: u32,
    fields: &BTreeSet<u32>,
    actions: &mut Actions<'_>,
    found: &mut Found<'_>,
) -> Result<bool> {
    let mut changed = false;
    for key in ["A", "PA"] {
        if let Some(a) = dict.get(key) {
            let chain = actions.walk(doc, a)?;
            if chain.outward {
                found.trigger(&chain, Some(holder), key);
                dict.remove(key);
                changed = true;
            }
        }
    }
    // An `/OpenAction` array is a destination, which stays (§12.3.2).
    if let Some(open) = dict.get("OpenAction")
        && tolerant(doc.cos().deref(open))?.is_some_and(|o| o.as_dict().is_some())
    {
        let chain = actions.walk(doc, open)?;
        found.trigger(&chain, Some(holder), "OpenAction");
        dict.remove("OpenAction");
        changed = true;
    }
    // A reference XObject's external file (§8.10.4): the form keeps its own content.
    if dict.contains_key("Ref")
        && name(doc, dict, "Subtype")?.as_deref() == Some(b"Form")
        && let Some(reference) = dict.remove("Ref")
    {
        found
            .report
            .active_content
            .push(Removed::new(RemovedKind::ExternalReference, number(&reference)).held_by(Some(holder)));
        changed = true;
    }
    // An output intent's profile named by reference, with where to fetch it (§14.11.5): the
    // intent keeps its names and any embedded profile.
    if let Some(profile) = dict.remove("DestOutputProfileRef") {
        found.report.active_content.push(
            Removed::new(RemovedKind::ExternalReference, number(&profile))
                .held_by(Some(holder))
                .of_subtype(Some("DestOutputProfileRef".to_owned())),
        );
        changed = true;
    }
    // An image's or form's OPI dictionary names a file elsewhere that stands in for it in
    // prepress (§14.11.7): the XObject keeps its own data.
    if dict.contains_key("OPI")
        && matches!(name(doc, dict, "Subtype")?.as_deref(), Some(b"Form" | b"Image"))
        && let Some(opi) = dict.remove("OPI")
    {
        found.report.active_content.push(
            Removed::new(RemovedKind::ExternalReference, number(&opi))
                .held_by(Some(holder))
                .of_subtype(Some("OPI".to_owned())),
        );
        changed = true;
    }
    // A movie annotation whose movie is another file or on the web (§13.4): it shows no movie.
    if outward_movie(doc, dict, &mut actions.targets, actions.budget)?
        && let Some(movie) = dict.remove("Movie")
    {
        found.report.active_content.push(
            Removed::new(RemovedKind::ExternalReference, number(&movie))
                .held_by(Some(holder))
                .of_subtype(Some("Movie".to_owned())),
        );
        changed = true;
    }
    // Named renditions (`/Names /Renditions`) only a script can start, and the scripts go.
    for key in [
        "OnInstantiate",
        "Scripts",
        "RichMediaContent",
        "RichMediaSettings",
        "Renditions",
    ] {
        if let Some(script) = dict.remove(key) {
            if let Some(n) = number(&script) {
                actions.doomed.insert(n, key.to_owned());
            }
            found.report.active_content.push(
                Removed::new(RemovedKind::Script, number(&script))
                    .held_by(Some(holder))
                    .of_subtype(Some(key.to_owned())),
            );
            changed = true;
        }
    }
    let Some(aa) = dict.remove("AA") else {
        return Ok(changed);
    };
    if let Some(aa) = tolerant(doc.cos().deref(&aa))?
        && let Some(aa) = aa.as_dict()
    {
        if (aa.contains_key("F") || aa.contains_key("K")) && fields.contains(&holder) {
            found.losing_format.insert(holder);
        }
        for (trigger, action) in aa.iter() {
            let chain = actions.walk(doc, action)?;
            found.trigger(
                &chain,
                Some(holder),
                &format!("AA/{}", String::from_utf8_lossy(trigger.as_bytes())),
            );
        }
    }
    Ok(true)
}

/// The objects of form fields and their widgets: whose `/AA` keystroke and format scripts are the
/// field's formatting.
fn field_objects(doc: &laminapdf_model::Document) -> Result<BTreeSet<u32>> {
    let mut out = BTreeSet::new();
    for field in doc.form()?.fields {
        let ids = std::iter::once(field.id.as_lamina_id())
            .chain(field.shared.iter().map(laminapdf_model::FieldId::as_lamina_id))
            .chain(field.widgets.iter().map(|w| w.id.as_lamina_id()));
        out.extend(ids.filter_map(|id| id.obj_ref().map(|r| r.num)));
    }
    Ok(out)
}

pub(super) fn strip(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport, budget: &Budget) -> Result<()> {
    let fields = field_objects(doc)?;
    let catalog_num = doc.trailer().get("Root").and_then(number);
    let mut actions = Actions {
        budget,
        cap: MAX_CHAIN,
        verdict: BTreeMap::new(),
        doomed: BTreeMap::new(),
        targets: TargetCheck::new(),
    };
    let mut found = Found {
        report,
        losing_format: BTreeSet::new(),
    };
    let scripts = match doc.name_tree("JavaScript")? {
        Some(tree) => Some(tree.entries()?),
        None => None,
    };
    if let Some(entries) = scripts {
        for (_, action) in entries {
            let chain = actions.walk(doc, &action)?;
            // A named script runs when the file opens, whatever its type.
            if let (Some(n), Some(kind)) = &chain.head {
                actions.doomed.insert(*n, kind.clone());
            }
            found.trigger(&chain, catalog_num, "JavaScript");
        }
        set_names_entry(&mut doc.cos_mut().edit(), "JavaScript", None)?;
    }
    strip_xfa(doc, found.report, budget)?;
    edit_every_dict(doc, budget, |doc, dict, holder| {
        strip_dict(doc, dict, holder, &fields, &mut actions, &mut found)
    })?;
    for (n, kind) in &actions.doomed {
        found
            .report
            .active_content
            .push(Removed::new(RemovedKind::Action, Some(*n)).of_subtype(Some(kind.clone())));
    }
    for n in actions.doomed.keys() {
        delete(doc, *n)?;
    }
    strip_external_data(doc, found.report, budget)?;
    if !found.losing_format.is_empty() {
        let fields = found.losing_format.into_iter().collect();
        found
            .report
            .warnings
            .push(SanitiseWarning::FieldFormattingRemoved { fields });
    }
    Ok(())
}

/// Takes out of every stream the keys that read its data from another file (`/F`, `/FFilter`,
/// `/FDecodeParms`, §7.3.8.2): a viewer would fetch it, from a share or the web. The stream keeps
/// the data it holds itself.
fn strip_external_data(
    doc: &mut laminapdf_model::Document,
    report: &mut SanitiseReport,
    budget: &Budget,
) -> Result<()> {
    for (num, object) in every_object(doc, budget)? {
        let Object::Stream(stream) = &*object else { continue };
        if !EXTERNAL_DATA.iter().any(|k| stream.dict.contains_key(k)) {
            continue;
        }
        let mut stream = stream.clone();
        for key in EXTERNAL_DATA {
            stream.dict.remove(key);
        }
        report
            .active_content
            .push(Removed::new(RemovedKind::ExternalReference, Some(num)).of_subtype(Some("F".to_owned())));
        let r = object_ref(doc, num);
        doc.cos_mut().edit().set(r, Object::Stream(stream))?;
    }
    Ok(())
}

/// Removes `/AcroForm /XFA` whole (a stream, or an array of names and packet streams) with its
/// packets, and the catalog's `/NeedsRendering`. The `AcroForm` fields stay as the static
/// fallback; a form with none was XFA only, which the report says.
fn strip_xfa(doc: &mut laminapdf_model::Document, report: &mut SanitiseReport, budget: &Budget) -> Result<()> {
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
    let mut packets: BTreeSet<u32> = BTreeSet::new();
    if let Some(value) = tolerant(doc.cos().deref(&xfa))? {
        match value.as_array() {
            Some(items) => {
                for item in items.iter().take(MAX_CHAIN) {
                    budget.charge()?;
                    packets.extend(number(item));
                }
            }
            None => packets.extend(number(&xfa)),
        }
    }
    // The array's own object, when it has one, is the `Xfa` item; its members are packets.
    if let Some(n) = number(&xfa) {
        packets.remove(&n);
    }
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

#[cfg(test)]
mod tests {

    use laminapdf_cos::Object;
    use laminapdf_test_fixtures::classic_with_root;

    use super::{Actions, BTreeMap, Budget};

    /// The chain of `named` internal actions, then a script when `script`, walked with `cap`
    /// and `budget`: whether it counts as outward.
    fn walk(named: u32, script: bool, cap: usize, budget: usize) -> crate::error::Result<bool> {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
        ];
        for i in 0..named {
            objects.push(format!("<< /S /Named /N /NextPage /Next {} 0 R >>", 4 + i));
        }
        objects.push(if script {
            "<< /S /JavaScript /JS (x) >>".to_owned()
        } else {
            "<< /S /GoTo /D [] >>".to_owned()
        });
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let doc = laminapdf_model::Document::open(classic_with_root(&refs, ""), laminapdf_cos::OpenOptions::default())
            .unwrap();
        let budget = Budget::of(budget);
        let mut actions = Actions {
            budget: &budget,
            cap,
            verdict: BTreeMap::new(),
            doomed: BTreeMap::new(),
            targets: laminapdf_model::TargetCheck::new(),
        };
        let start = Object::Ref(laminapdf_cos::ObjRef::new(3, 0));
        actions.walk(&doc, &start).map(|chain| chain.outward)
    }

    #[test]
    fn a_chain_within_the_cap_is_read_whole() {
        assert_eq!(
            (walk(1, true, 3, 100).unwrap(), walk(1, false, 3, 100).unwrap()),
            (true, false)
        );
    }

    #[test]
    fn a_chain_past_the_cap_counts_as_outward_even_when_its_tail_is_internal() {
        assert_eq!(
            (walk(5, false, 3, 100).unwrap(), walk(5, false, 100, 100).unwrap()),
            (true, false)
        );
    }

    /// Two triggers sharing a chain: the second walk takes the first's verdict instead of the
    /// chain, so both fit a budget the first walk's cost twice over wouldn't (each internal
    /// action costs its link and its target check).
    #[test]
    fn a_shared_chain_is_walked_once() {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
        ];
        for i in 0..5 {
            objects.push(format!("<< /S /Named /N /NextPage /Next {} 0 R >>", 4 + i));
        }
        objects.push("<< /S /JavaScript /JS (x) >>".to_owned());
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        let doc = laminapdf_model::Document::open(classic_with_root(&refs, ""), laminapdf_cos::OpenOptions::default())
            .unwrap();
        let budget = Budget::of(24);
        let mut actions = Actions {
            budget: &budget,
            cap: 100,
            verdict: BTreeMap::new(),
            doomed: BTreeMap::new(),
            targets: laminapdf_model::TargetCheck::new(),
        };
        let start = Object::Ref(laminapdf_cos::ObjRef::new(3, 0));
        assert!(actions.walk(&doc, &start).unwrap().outward);
        assert!(actions.walk(&doc, &start).unwrap().outward);
    }

    #[test]
    fn running_out_of_work_fails_the_walk() {
        assert_eq!(walk(5, false, 100, 3).unwrap_err().code(), "sanitise-limit");
    }
}
