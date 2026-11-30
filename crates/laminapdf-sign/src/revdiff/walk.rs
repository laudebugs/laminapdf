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
}

impl Limits {
    /// What validation reads.
    pub(crate) const STANDARD: Self = Self {
        items: 250_000,
        work: 6_000_000,
    };
}

/// The work done so far, counted as it is done.
#[derive(Debug)]
pub(super) struct Work {
    used: u64,
    limits: Limits,
}

impl Work {
    pub(super) const fn new(limits: Limits) -> Self {
        Self { used: 0, limits }
    }

    /// Charges `units`; `false` once the limit is passed.
    pub(super) fn charge(&mut self, units: u64) -> bool {
        self.used = self.used.saturating_add(units);
        self.used <= self.limits.work
    }

    pub(super) const fn exhausted(&self) -> bool {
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
    /// An object could not be read.
    pub(super) unreadable: bool,
    /// The walk stopped at a limit: not everything was reached.
    pub(super) limited: bool,
}

/// How a walk differs from the plain one.
pub(super) struct Rules<'a> {
    /// The objects the other document reaches as structure: one that is structure here too is
    /// judged as structure, wherever else it is reached.
    pub(super) excuse: &'a BTreeSet<u32>,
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
        if ctx.excusable() && out.owning.contains(&r.num) && rules.excuse.contains(&r.num) {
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
        let (mut owning_next, mut rest_next) = (Vec::new(), Vec::new());
        follow(ctx, owner, object, &mut owning_next, &mut rest_next, &mut cost);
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

/// The form field an object is on behalf of: itself when it is a field or a widget.
fn owner_of(ctx: Ctx, object: &Object, num: u32, inherited: Option<u32>) -> Option<u32> {
    let dict = as_dict(object);
    match ctx {
        Ctx::Field => Some(num),
        Ctx::Annot if dict.is_some_and(is_widget) => Some(num),
        Ctx::Value | Ctx::SigValue | Ctx::ApForm | Ctx::FormDr | Ctx::FieldList => inherited,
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
    cost: &'a mut u64,
}

fn follow(
    ctx: Ctx,
    owner: Option<u32>,
    object: &Object,
    owning: &mut Vec<Pending>,
    rest: &mut Vec<Pending>,
    cost: &mut u64,
) {
    let mut out = Out { owning, rest, cost };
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
