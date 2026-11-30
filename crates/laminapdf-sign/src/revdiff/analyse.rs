//! Classifying what changed after each signature.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use laminapdf_cos::{ByteSource, Document as Cos, Object, ObjectLocation, Source, SourceError};
use laminapdf_save::{DocMdp, FieldLock, SignatureInfo, signature_locks};

use super::judge::{Judge, covered};
use super::structure;
use super::walk::{Item, Limits, Rules, Work, walk};
use super::{ChangeClass, ChangeReason, RevisionChange};
use crate::report::ModificationLevel;

/// The most changes a level lists: the rest are counted by one `LimitReached`.
const MAX_LISTED: usize = 64;

/// What changed after one signature.
#[derive(Debug, Clone)]
pub(crate) struct Analysis {
    /// Every change found, allowed or not, in a fixed order.
    pub(crate) changes: Vec<RevisionChange>,
    /// The verdict: the worst class of change, or the findings that failed it.
    pub(crate) level: ModificationLevel,
}

/// The first `len` bytes of a shared buffer: the signed revision, and the file, without a copy
/// each.
struct Prefix {
    bytes: Arc<[u8]>,
    len: usize,
}

impl ByteSource for Prefix {
    fn len(&self) -> u64 {
        u64::try_from(self.len).unwrap_or(u64::MAX)
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, SourceError> {
        let Ok(start) = usize::try_from(offset) else {
            return Ok(0);
        };
        let Some(from) = self.as_slice().and_then(|s| s.get(start..)) else {
            return Ok(0);
        };
        let n = from.len().min(buf.len());
        if let (Some(dst), Some(src)) = (buf.get_mut(..n), from.get(..n)) {
            dst.copy_from_slice(src);
        }
        Ok(n)
    }

    fn as_slice(&self) -> Option<&[u8]> {
        self.bytes.get(..self.len)
    }
}

fn open(bytes: &Arc<[u8]>, len: usize, options: laminapdf_cos::OpenOptions) -> Option<Cos> {
    let source = Source::from(Prefix {
        bytes: Arc::clone(bytes),
        len,
    });
    Cos::open(source, options).ok()
}

/// What each of `infos` (ordered by where the bytes it covers end) was changed by afterwards:
/// `file` is the whole file, `options` open it, and `doc_mdp` is the certification, whose level
/// every later change is held to.
pub(crate) fn analyse(
    file: &[u8],
    options: &dyn Fn() -> laminapdf_cos::OpenOptions,
    infos: &[&SignatureInfo],
    doc_mdp: Option<&DocMdp>,
) -> Vec<Analysis> {
    analyse_with(file, options, infos, doc_mdp, Limits::STANDARD)
}

/// [`analyse`] within `limits`.
pub(crate) fn analyse_with(
    file: &[u8],
    options: &dyn Fn() -> laminapdf_cos::OpenOptions,
    infos: &[&SignatureInfo],
    doc_mdp: Option<&DocMdp>,
    limits: Limits,
) -> Vec<Analysis> {
    let bytes: Arc<[u8]> = Arc::from(file);
    let len = <[u8]>::len(&bytes);
    let Some(new) = open(&bytes, len, options()) else {
        return infos.iter().map(|_| failed(ChangeReason::Unreadable)).collect();
    };
    let Ok(locks) = signature_locks(&new) else {
        return infos.iter().map(|_| failed(ChangeReason::Unreadable)).collect();
    };
    let mut state = State {
        bytes: &bytes,
        new: &new,
        locks,
        work: Work::new(limits),
    };
    let mut out = Vec::with_capacity(infos.len());
    for info in infos {
        let Some(covers) = info.covers.and_then(|c| usize::try_from(c).ok()) else {
            out.push(failed(ChangeReason::Unreadable));
            continue;
        };
        if covers >= len {
            // Nothing follows the signed bytes.
            out.push(Analysis {
                changes: Vec::new(),
                level: ModificationLevel::None,
            });
            continue;
        }
        let analysis = match open(&bytes, covers, options()) {
            // Reading a revision's cross-reference sections is work too: one unit for each 16
            // objects they list.
            Some(old)
                if !state
                    .work
                    .charge(u64::from(old.max_object_number().unwrap_or(0)) / 16 + 1) =>
            {
                failed(ChangeReason::LimitReached)
            }
            Some(old) => state.one(&old, covers, info, doc_mdp),
            None => failed(ChangeReason::Unreadable),
        };
        out.push(analysis);
    }
    out
}

fn failed(reason: ChangeReason) -> Analysis {
    let change = RevisionChange::new(None, reason);
    Analysis {
        changes: vec![change],
        level: ModificationLevel::Other(vec![change]),
    }
}

/// What the analysis of one file shares between signatures.
struct State<'a> {
    bytes: &'a [u8],
    new: &'a Cos,
    locks: Vec<laminapdf_save::SignatureFieldLock>,
    work: Work,
}

impl State<'_> {
    fn one(&mut self, old: &Cos, covers: usize, info: &SignatureInfo, doc_mdp: Option<&DocMdp>) -> Analysis {
        let mut found: BTreeSet<RevisionChange> = BTreeSet::new();
        found.extend(structure::findings(old, self.new, self.bytes, covers, &mut self.work));
        if found.iter().any(|c| c.reason == ChangeReason::Repaired) {
            return finish(found, covers, doc_mdp);
        }
        let mine: Vec<&FieldLock> = self
            .locks
            .iter()
            .filter(|l| info.value.is_some() && l.signature.value == info.value)
            .map(|l| &l.lock)
            .collect();
        let none = BTreeSet::new();
        // What the signed revision holds as structure, so that an object that was structure and
        // still is gets the structure's rules however else it is reached.
        let structure = walk(
            old,
            &mut self.work,
            &Rules {
                excuse: &none,
                skip: &|_| false,
                structure_only: true,
                seeds: &[],
            },
        );
        let now = walk(
            self.new,
            &mut self.work,
            &Rules {
                excuse: &structure.owning,
                skip: &|_| false,
                structure_only: false,
                seeds: &[],
            },
        );
        let mut judge = Judge::new(old, self.new);
        let mut owners: BTreeMap<u32, bool> = BTreeMap::new();
        let mut judged: BTreeSet<Item> = BTreeSet::new();
        for item in &now.items {
            judge_item(&mut judge, old, self.new, item, &mine, &mut owners, &mut self.work);
            judged.insert(*item);
            if !self.work.charge(1) {
                break;
            }
        }
        // What the signed revision reached that the file does not, or reaches another way.
        let changed: Vec<Item> = now
            .items
            .iter()
            .filter(|item| !identical(old, self.new, item.num))
            .copied()
            .collect();
        let before = walk(
            old,
            &mut self.work,
            &Rules {
                excuse: &now.owning,
                skip: &|item| now.reached.contains(item) && identical(old, self.new, item.num),
                structure_only: false,
                seeds: &changed,
            },
        );
        for item in before.items.iter().filter(|i| !judged.contains(i)) {
            judge_item(&mut judge, old, self.new, item, &mine, &mut owners, &mut self.work);
            if !self.work.charge(1) {
                break;
            }
        }
        if now.unreadable || before.unreadable {
            found.insert(RevisionChange::new(None, ChangeReason::Unreadable));
        }
        if now.limited || before.limited || structure.limited || self.work.exhausted() || judge.overflow {
            found.insert(RevisionChange::new(None, ChangeReason::LimitReached));
        }
        found.extend(judge.into_changes());
        finish(found, covers, doc_mdp)
    }
}

/// Judges one item of a walk against its counterpart in the other document.
fn judge_item(
    judge: &mut Judge<'_>,
    old: &Cos,
    new: &Cos,
    item: &Item,
    locks: &[&FieldLock],
    owners: &mut BTreeMap<u32, bool>,
    work: &mut Work,
) {
    if identical(old, new, item.num) {
        return;
    }
    let (Some(before), Some(now)) = (fetch(old, item.num), fetch(new, item.num)) else {
        judge.note(Some(item.num), ChangeReason::Unreadable);
        return;
    };
    let locked = !locks.is_empty()
        && item.owner.is_some_and(|owner| {
            *owners.entry(owner).or_insert_with(|| {
                let field = fetch(new, owner).or_else(|| fetch(old, owner));
                field
                    .as_deref()
                    .and_then(Object::as_dict)
                    .is_none_or(|dict| covered(new, locks, dict))
            })
        });
    // Comparing is charged by the bytes it may read; `false` once the limit is passed.
    if work.charge(weight(&before).saturating_add(weight(&now))) {
        judge.object(item.ctx, locked, item.num, &before, &now);
    }
}

/// An object's value, `null` where it does not exist; `None` where it cannot be read.
fn fetch(cos: &Cos, num: u32) -> Option<Arc<Object>> {
    cos.object(num).ok()
}

/// The work comparing an object costs beyond its entries: its stream's bytes, 64 to the unit.
fn weight(object: &Object) -> u64 {
    match object {
        Object::Stream(s) => u64::try_from(s.data.len() / 64).unwrap_or(u64::MAX),
        _ => 0,
    }
}

/// Whether object `num` is the same bytes in the same place in both files: then nothing about
/// it needs reading. An object in an object stream is the same when the stream is.
fn identical(old: &Cos, new: &Cos, num: u32) -> bool {
    let (before, after) = (old.object_location(num), new.object_location(num));
    if before != after {
        return false;
    }
    match before {
        Some(ObjectLocation::ObjectStream { stream, .. }) => {
            let place = |cos: &Cos| matches!(cos.object_location(stream), Some(ObjectLocation::Offset { .. }));
            old.object_location(stream) == new.object_location(stream) && place(old)
        }
        _ => true,
    }
}

/// The verdict of one signature: the permission check, then the worst class.
fn finish(found: BTreeSet<RevisionChange>, covers: usize, doc_mdp: Option<&DocMdp>) -> Analysis {
    let mut changes: Vec<RevisionChange> = found.into_iter().collect();
    // The certification held when the signature was made: its level holds every later change.
    let permission = doc_mdp
        .filter(|d| {
            d.signature
                .covers
                .and_then(|c| usize::try_from(c).ok())
                .is_some_and(|c| c <= covers)
        })
        .map(|d| d.permission);
    if let Some(permission) = permission {
        let denied = [
            (ChangeClass::FormFill, ChangeReason::FormFillNotPermitted),
            (ChangeClass::Signature, ChangeReason::SignatureNotPermitted),
            (ChangeClass::Annotation, ChangeReason::AnnotationNotPermitted),
        ];
        for (class, reason) in denied {
            let first = changes.iter().find(|c| c.class() == class).map(|c| c.object);
            let allowed = class.planner_class().is_none_or(|c| permission.allows(c));
            if let Some(object) = first
                && !allowed
            {
                changes.push(RevisionChange::new(object, reason));
            }
        }
        if changes.iter().any(|c| c.class() == ChangeClass::PermittedLtv) && !permission.allows_ltv() {
            changes.push(RevisionChange::new(None, ChangeReason::DssOverwritten));
        }
    }
    changes.sort_unstable();
    changes.dedup();
    let level = level_of(&changes);
    Analysis { changes, level }
}

fn level_of(changes: &[RevisionChange]) -> ModificationLevel {
    let worst = changes.iter().map(RevisionChange::class).max();
    match worst {
        None => ModificationLevel::None,
        Some(ChangeClass::PermittedLtv) => ModificationLevel::PermittedLtv,
        Some(ChangeClass::FormFill | ChangeClass::Signature) => ModificationLevel::FormFill,
        Some(ChangeClass::Annotation) => ModificationLevel::Annotations,
        Some(ChangeClass::Other) => {
            let mut findings: Vec<RevisionChange> = changes
                .iter()
                .filter(|c| c.class() == ChangeClass::Other)
                .copied()
                .collect();
            if findings.len() > MAX_LISTED {
                findings.truncate(MAX_LISTED);
                findings.push(RevisionChange::new(None, ChangeReason::LimitReached));
            }
            ModificationLevel::Other(findings)
        }
    }
}
