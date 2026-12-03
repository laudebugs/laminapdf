//! Walking a document from its trailer, every object in the context it is reached in.
//!
//! The walk follows every reference a viewer could follow (any value of any dictionary or array,
//! a stream's dictionary), once per object and context, so a cycle in `/Kids` or `/Parent` ends
//! and a hostile file reaches at most [`MAX_ITEMS`] of them. Its work is charged to a counter as
//! it goes.

use std::collections::BTreeSet;

use laminapdf_cos::{Dict, Document as Cos, ObjRef, Object};

use super::context::{Ctx, is_widget};

/// The deepest nesting of direct values followed.
const MAX_DEPTH: usize = 64;

/// What one analysis may read: fixed numbers, never time or memory measured.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// The most (object, context) pairs one walk reads.
    pub(crate) items: usize,
    /// The work all of the analysis may do, in units: one per object read, entry followed and
    /// pair judged, and one per 64 bytes scanned.
    pub(crate) work: u64,
    /// The work one signature's analysis may do, so that one file cannot spend all of it.
    pub(crate) per_signature: u64,
}

impl Limits {
    /// What validation reads.
    pub(crate) const STANDARD: Self = Self {
        items: 250_000,
        work: 6_000_000,
        per_signature: 1_500_000,
    };
}

/// The work done so far, counted as it is done.
#[derive(Debug)]
pub(super) struct Work {
    used: u64,
    slice: u64,
    limits: Limits,
}

impl Work {
    pub(super) const fn new(limits: Limits) -> Self {
        Self {
            used: 0,
            slice: 0,
            limits,
        }
    }

    /// What has been charged so far.
    #[cfg(test)]
    pub(super) const fn used(&self) -> u64 {
        self.used
    }

    /// What may still be charged before a limit is passed: the least of the whole analysis's and
    /// this signature's.
    pub(super) const fn remaining(&self) -> u64 {
        let whole = self.limits.work.saturating_sub(self.used);
        let slice = self.limits.per_signature.saturating_sub(self.slice);
        if whole < slice { whole } else { slice }
    }

    /// Starts the account of one signature's analysis.
    pub(super) const fn begin_signature(&mut self) {
        self.slice = 0;
    }

    /// Charges `units`; `false` once either limit is passed.
    pub(super) fn charge(&mut self, units: u64) -> bool {
        self.used = self.used.saturating_add(units);
        self.slice = self.slice.saturating_add(units);
        !self.exhausted()
    }

    /// Whether the limit of the whole analysis, or of this signature's, is passed.
    pub(super) const fn exhausted(&self) -> bool {
        self.used > self.limits.work || self.slice > self.limits.per_signature
    }

    /// Whether the limit of the whole analysis is passed: no more signatures are read.
    pub(super) const fn spent(&self) -> bool {
        self.used > self.limits.work
    }

    const fn items(&self) -> usize {
        self.limits.items
    }
}

/// An object reached in a context, on behalf of the form field that owns it (the field whose
/// value or appearance it is), when it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Item {
    pub(super) num: u32,
    pub(super) ctx: Ctx,
    pub(super) owner: Option<u32>,
}

/// What a walk found.
#[derive(Debug, Default)]
pub(super) struct Walked {
    /// The items to judge, in the order reached.
    pub(super) items: Vec<Item>,
    /// Every pair reached, whether kept or pruned.
    pub(super) reached: BTreeSet<Item>,
    /// The objects reached as structure (the catalog, the form, the page tree, annotations).
    pub(super) owning: BTreeSet<u32>,
    /// The objects reached as page tree nodes, and as form fields.
    pub(super) pages: BTreeSet<u32>,
    pub(super) fields: BTreeSet<u32>,
    pub(super) annots: BTreeSet<u32>,
    /// An object could not be read.
    pub(super) unreadable: bool,
    /// The walk stopped at a limit: not everything was reached.
    pub(super) limited: bool,
    /// The objects named through an edge the walk does not follow (the form's `/CO`, a structure
    /// element's `/Obj`, a reference's `/Data`): reached where they belong, but named here too, so
    /// none of them is metadata.
    pub(super) unfollowed: BTreeSet<u32>,
}

/// How a walk differs from the plain one.
pub(super) struct Rules<'a> {
    /// What the other document reaches as pages and fields: a page that is a page here too is
    /// judged as one, wherever else it is reached (destinations and outlines name pages); a
    /// parent that is a page or a field is judged as that. Nothing else is: a content object
    /// that is shaped like structure is judged as content as well.
    pub(super) excuse: &'a Walked,
    /// This document's own pages and fields, when this walk does not reach them all (it starts
    /// from what changed): the structure walk of the same document.
    pub(super) own: Option<&'a Walked>,
    /// Whether an object does not exist in the other document: an ancestor that is new is judged
    /// as the page, field or annotation it is there.
    pub(super) absent: &'a dyn Fn(u32) -> bool,
    /// An item that needs neither judging nor following (the same object in the same place in
    /// the file the other walk read).
    pub(super) skip: &'a dyn Fn(&Item) -> bool,
    /// Only the structure is followed.
    pub(super) structure_only: bool,
    /// Items to start from besides the trailer's: the objects the other walk found changed, whose
    /// references here may lead where the other document's no longer do.
    pub(super) seeds: &'a [Item],
}

type Pending = (ObjRef, Ctx, Option<u32>);

/// Walks `cos` from its trailer. The structure is walked first, so that by the time anything else
/// is reached, what is structure is known.
pub(super) fn walk(cos: &Cos, work: &mut Work, rules: &Rules<'_>) -> Walked {
    let mut out = Walked::default();
    let mut structure: Vec<Pending> = Vec::new();
    let mut rest: Vec<Pending> = Vec::new();
    for (key, value) in cos.trailer().iter() {
        let ctx = match key.as_bytes() {
            b"Root" => Ctx::Catalog,
            b"Info" => Ctx::Meta,
            _ => Ctx::Free,
        };
        if let Object::Ref(r) = value {
            let pending = (*r, ctx, None);
            if ctx.owning() {
                structure.push(pending);
            } else if !rules.structure_only {
                rest.push(pending);
            }
        }
    }
    // The trailer's own direct values hold no references a viewer follows except the ones above.
    for seed in rules.seeds.iter().filter(|s| cos.object_location(s.num).is_some()) {
        let r = ObjRef::new(seed.num, cos.base_generation(seed.num).unwrap_or(0));
        if seed.ctx.owning() {
            structure.push((r, seed.ctx, seed.owner));
        } else if !rules.structure_only {
            rest.push((r, seed.ctx, seed.owner));
        }
    }
    while let Some((r, ctx, inherited)) = structure.pop().or_else(|| rest.pop()) {
        if !work.charge(1) || out.reached.len() >= work.items() {
            out.limited = true;
            break;
        }
        let resolved = cos.resolve(r);
        // Reached as structure, but not shaped for it: anything else a viewer follows.
        let ctx = match &resolved {
            Ok(object) if ctx.owning() && !matches!(**object, Object::Null) && !ctx.fits(object) => Ctx::Free,
            _ => ctx,
        };
        let own = rules.own.unwrap_or(&out);
        let excused = match ctx {
            Ctx::Free | Ctx::AnnotData => own.pages.contains(&r.num) && rules.excuse.pages.contains(&r.num),
            // What a page, a field or an annotation names as its parent is judged as that where
            // the child's role says it is that here and was that, or was not there, in the other
            // revision.
            Ctx::FieldParent => parent_excused(|w| &w.fields, r.num, own, rules),
            Ctx::PageParent => parent_excused(|w| &w.pages, r.num, own, rules),
            Ctx::AnnotParent => parent_excused(|w| &w.annots, r.num, own, rules),
            _ => false,
        };
        if excused {
            continue;
        }
        let (owner, object) = match &resolved {
            Ok(object) => (owner_of(ctx, object, r.num, inherited), Some(object)),
            Err(_) => (inherited, None),
        };
        let item = Item { num: r.num, ctx, owner };
        if !out.reached.insert(item) {
            continue;
        }
        if ctx.owning() {
            out.owning.insert(r.num);
        }
        match ctx {
            Ctx::PageNode => out.pages.insert(r.num),
            Ctx::Field => out.fields.insert(r.num),
            Ctx::Annot => out.annots.insert(r.num),
            _ => false,
        };
        let Some(object) = object else {
            out.unreadable = true;
            out.items.push(item);
            continue;
        };
        if (rules.skip)(&item) {
            continue;
        }
        if !rules.structure_only || ctx.owning() {
            out.items.push(item);
        }
        let mut cost = 1u64;
        let (mut owning_next, mut rest_next, mut unfollowed) = (Vec::new(), Vec::new(), Vec::new());
        follow(
            (ctx, owner, object),
            &mut owning_next,
            &mut rest_next,
            &mut unfollowed,
            &mut cost,
        );
        out.unfollowed.extend(unfollowed);
        structure.append(&mut owning_next);
        if !rules.structure_only {
            rest.append(&mut rest_next);
        }
        if !work.charge(cost) {
            out.limited = true;
            break;
        }
    }
    out
}

/// Whether a parent of the role `role` selects is judged where it is that role: it is one here and
/// it was one, or was not there, in the other revision.
fn parent_excused(role: fn(&Walked) -> &BTreeSet<u32>, num: u32, own: &Walked, rules: &Rules<'_>) -> bool {
    role(own).contains(&num) && (role(rules.excuse).contains(&num) || (rules.absent)(num))
}

/// The form field an object is on behalf of: itself when it is a field or a widget.
fn owner_of(ctx: Ctx, object: &Object, num: u32, inherited: Option<u32>) -> Option<u32> {
    let dict = as_dict(object);
    match ctx {
        Ctx::Field => Some(num),
        Ctx::Annot if dict.is_some_and(is_widget) => Some(num),
        Ctx::Value
        | Ctx::SigValue
        | Ctx::ApForm
        | Ctx::FormDr
        | Ctx::FormDrCategory
        | Ctx::FormDrResource
        | Ctx::FieldList => inherited,
        _ => None,
    }
}

fn as_dict(object: &Object) -> Option<&Dict> {
    match object {
        Object::Dict(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

/// The references `object` holds, each in the context it is reached in from `ctx`: structure
/// to `owning`, anything else to `rest`.
struct Out<'a> {
    owning: &'a mut Vec<Pending>,
    rest: &'a mut Vec<Pending>,
    /// The objects an edge that is not followed names.
    unfollowed: &'a mut Vec<u32>,
    cost: &'a mut u64,
}

fn follow(
    (ctx, owner, object): (Ctx, Option<u32>, &Object),
    owning: &mut Vec<Pending>,
    rest: &mut Vec<Pending>,
    unfollowed: &mut Vec<u32>,
    cost: &mut u64,
) {
    let mut out = Out {
        owning,
        rest,
        unfollowed,
        cost,
    };
    match object {
        Object::Dict(d) => dict(ctx, owner, d, &mut out, 0),
        Object::Stream(s) => dict(ctx, owner, &s.dict, &mut out, 0),
        Object::Array(items) => array(ctx, owner, items, &Dict::new(), &mut out, 0),
        _ => {}
    }
}

fn dict(ctx: Ctx, owner: Option<u32>, d: &Dict, out: &mut Out<'_>, depth: usize) {
    for (key, value) in d.iter() {
        *out.cost += 1;
        let Some(child) = ctx.descend(Some(key.as_bytes()), d) else {
            named(value, out, depth + 1);
            continue;
        };
        value_in(child, owner, value, d, out, depth + 1);
    }
}

fn array(ctx: Ctx, owner: Option<u32>, items: &[Object], parent: &Dict, out: &mut Out<'_>, depth: usize) {
    let Some(child) = ctx.descend(None, parent) else {
        return;
    };
    for item in items {
        *out.cost += 1;
        value_in(child, owner, item, parent, out, depth + 1);
    }
}

/// The references `value` holds, directly or in its direct arrays and dictionaries, noted as
/// named by an edge that is not followed.
fn named(value: &Object, out: &mut Out<'_>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    *out.cost += 1;
    match value {
        Object::Ref(r) => out.unfollowed.push(r.num),
        Object::Array(items) => items.iter().for_each(|item| named(item, out, depth + 1)),
        Object::Dict(d) => d.iter().for_each(|(_, item)| named(item, out, depth + 1)),
        _ => {}
    }
}

fn value_in(ctx: Ctx, owner: Option<u32>, value: &Object, parent: &Dict, out: &mut Out<'_>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    match value {
        Object::Ref(r) => {
            if ctx.owning() {
                out.owning.push((*r, ctx, owner));
            } else {
                out.rest.push((*r, ctx, owner));
            }
        }
        Object::Dict(d) => dict(ctx, owner, d, out, depth),
        Object::Array(items) => array(ctx, owner, items, parent, out, depth),
        _ => {}
    }
}
