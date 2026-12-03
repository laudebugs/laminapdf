//! Classifying what changed after each signature.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use laminapdf_cos::{ByteSource, Document as Cos, Object, ObjectLocation, Source, SourceError};
use laminapdf_save::{
    DocMdp, DocMdpPermission, FieldLock, SignatureInfo, SignaturePermission, signature_locks, signature_permissions,
};

use super::context::Ctx;
use super::dss::{self, Kept};
use super::judge::{Judge, Owner, covered, inherited, is_signature_field};
use super::walk::{Item, Limits, Rules, Walked, Work, walk};
use super::{ChangeClass, ChangeReason, RevisionChange};
use super::{metadata, structure};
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

#[cfg(test)]
impl Drop for Prefix {
    fn drop(&mut self) {
        super::live::closed();
    }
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

/// Where the sections of the prefixes already read put the objects whose headers the scans meet,
/// by the prefix's length (the revision's start is the end of the one before, so the length is
/// the key): each prefix is read once for all the signatures, and only that is kept, never the
/// documents; the first `MAX_CACHED` of them, the rest read again where they are needed.
type Cache = std::cell::RefCell<BTreeMap<usize, Option<Rc<structure::Section>>>>;
const MAX_CACHED: usize = 128;

fn open(bytes: &Arc<[u8]>, len: usize, options: laminapdf_cos::OpenOptions) -> Option<Cos> {
    #[cfg(test)]
    super::live::opened();
    let source = Source::from(Prefix {
        bytes: Arc::clone(bytes),
        len,
    });
    Cos::open(source, options).ok()
}

/// What the section of the first `end` bytes puts in `start..end`, from the cache when an
/// earlier signature read them.
fn cached(
    cache: &Cache,
    bytes: &Arc<[u8]>,
    (start, end): (usize, usize),
    options: &dyn Fn() -> laminapdf_cos::OpenOptions,
) -> Option<Rc<structure::Section>> {
    if let Some(known) = cache.borrow().get(&end) {
        return known.clone();
    }
    // The document is dropped here: what is kept of it is the section.
    let read = open(bytes, end, options()).map(|prefix| Rc::new(structure::Section::of(&prefix, bytes, start, end)));
    let mut held = cache.borrow_mut();
    // The first prefixes stay: a later signature reads them again for nothing, and the ones past
    // the cap again at their own cost (a scan over more would evict what the next one needs).
    if held.len() < MAX_CACHED {
        held.insert(end, read.clone());
    }
    read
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
    let (Ok(locks), Ok(permissions)) = (signature_locks(&new), signature_permissions(&new)) else {
        return infos.iter().map(|_| failed(ChangeReason::Unreadable)).collect();
    };
    let cache = Cache::default();
    let da = std::cell::RefCell::default();
    let mut state = State {
        cache: &cache,
        bytes: &bytes,
        options,
        new: &new,
        locks,
        permissions,
        work: Work::new(limits),
        da: &da,
    };
    // Reading the signatures' locks and permissions is work too.
    state.work.begin_signature();
    state
        .work
        .charge(u64::from(new.max_object_number().unwrap_or(0)) / 8 + 1);
    let mut out = Vec::with_capacity(infos.len());
    let mut previous: Option<(usize, Option<Rc<Cos>>)> = None;
    for info in infos {
        state.work.begin_signature();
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
        // Once the whole budget is spent no prefix is read; before one is read its size is paid
        // for, and then the cross-reference sections' (one unit for each 16 objects they list).
        let analysis = if state.work.spent() || !state.work.charge(u64::try_from(covers / 4096).unwrap_or(0) + 1) {
            failed(ChangeReason::LimitReached)
        } else {
            // The signed revision is the one document kept, for the next signature over it too.
            if previous.as_ref().is_none_or(|(end, _)| *end != covers) {
                drop(previous.take());
                previous = Some((covers, open(&bytes, covers, options()).map(Rc::new)));
            }
            match previous.as_ref().and_then(|(_, old)| old.clone()) {
                Some(old)
                    if !state
                        .work
                        .charge(u64::from(old.max_object_number().unwrap_or(0)) / 16 + 1) =>
                {
                    failed(ChangeReason::LimitReached)
                }
                Some(old) => state.one(&old, covers, info, doc_mdp),
                None => failed(ChangeReason::Unreadable),
            }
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
    cache: &'a Cache,
    bytes: &'a Arc<[u8]>,
    options: &'a dyn Fn() -> laminapdf_cos::OpenOptions,
    new: &'a Cos,
    locks: Vec<laminapdf_save::SignatureFieldLock>,
    permissions: Vec<SignaturePermission>,
    work: Work,
    /// The `/DA` names, read once for all the signatures.
    da: &'a std::cell::RefCell<super::defaults::DaCache>,
}

impl State<'_> {
    /// Charges what reading the `/DA` names cost since the last time; `false` past a limit.
    fn pay_da_names(&mut self) -> bool {
        let unpaid = self.da.borrow_mut().take_unpaid();
        self.work.charge(unpaid)
    }

    fn one(&mut self, old: &Cos, covers: usize, info: &SignatureInfo, doc_mdp: Option<&DocMdp>) -> Analysis {
        let mut found: BTreeSet<RevisionChange> = BTreeSet::new();
        let (cache, bytes, options) = (self.cache, self.bytes, self.options);
        let known = |end: usize| cache.borrow().contains_key(&end);
        let open = |end: usize, start: usize| cached(cache, bytes, (start, end), options);
        let opener = structure::Opener {
            known: &known,
            open: &open,
        };
        found.extend(structure::findings(
            old,
            self.new,
            self.bytes,
            covers,
            &mut self.work,
            &opener,
        ));
        if found.iter().any(|c| c.reason == ChangeReason::Repaired) {
            return finish(found, permission_of(info, covers, doc_mdp, &self.permissions));
        }
        let mine = own_locks(&self.locks, info);
        let none = Walked::default();
        // What the signed revision holds as structure, so that an object that was structure and
        // still is gets the structure's rules however else it is reached.
        let structure = walk(
            old,
            &mut self.work,
            &Rules {
                excuse: &none,
                own: None,
                absent: &|_| false,
                skip: &|_| false,
                structure_only: true,
                seeds: &[],
            },
        );
        let now = walk(
            self.new,
            &mut self.work,
            &Rules {
                excuse: &structure,
                own: None,
                absent: &|num| old.object_location(num).is_none(),
                skip: &|_| false,
                structure_only: false,
                seeds: &[],
            },
        );
        let length = self.bytes.len();
        let mut judge = Judge::new(
            old,
            self.new,
            (u64::try_from(covers).unwrap_or(0), length),
            !mine.is_empty(),
            (self.da, self.work.remaining().min(super::defaults::DA_UNITS)),
        );
        let mut owners: BTreeMap<u32, Owner> = BTreeMap::new();
        let mut judged: BTreeSet<Item> = BTreeSet::new();
        // What is reached through the metadata is judged last, once every walk has said what
        // else reaches it.
        let mut metadata: BTreeSet<Item> = BTreeSet::new();
        // The lists are judged after what names them: a parent's key that now names another list
        // says which one it replaced.
        let mut ordered: Vec<&Item> = now.items.iter().collect();
        ordered.sort_by_key(|i| matches!(i.ctx, Ctx::FieldList | Ctx::AnnotList | Ctx::PageKids));
        for item in ordered {
            judged.insert(*item);
            if item.ctx == Ctx::Meta {
                metadata.insert(*item);
                continue;
            }
            judge_item(&mut judge, old, self.new, item, &mine, &mut owners, &mut self.work);
            if !self.work.charge(1) {
                break;
            }
        }
        let before = walk_before((old, self.new), &mut self.work, &structure, &now);
        for item in before.items.iter().filter(|i| !judged.contains(i)) {
            if item.ctx == Ctx::Meta {
                metadata.insert(*item);
                continue;
            }
            judge_item(&mut judge, old, self.new, item, &mine, &mut owners, &mut self.work);
            if !self.work.charge(1) {
                break;
            }
        }
        let walks = [&structure, &now, &before];
        found.extend(judge_metadata(
            &mut judge,
            (old, self.new),
            &mut self.work,
            (&metadata, &walks),
            (&mine, &mut owners),
        ));
        found.extend(walk_findings(&walks, self.work.exhausted() || judge.overflow));
        if judge.dss_touched {
            found.insert(self.dss_finding(old));
        }
        // Reading the resource names the `/DA`s use is work too, charged before what was found is
        // built into the answer.
        if !self.pay_da_names() {
            found.insert(RevisionChange::new(None, ChangeReason::LimitReached));
        }
        found.extend(judge.into_changes());
        finish(found, permission_of(info, covers, doc_mdp, &self.permissions))
    }
}

/// Walks the signed revision `old` for what it reached that the file `new` does not, or reaches
/// another way: from its trailer and from what the walk of the file (`now`) found changed.
fn walk_before((old, new): (&Cos, &Cos), work: &mut Work, structure: &Walked, now: &Walked) -> Walked {
    let changed: Vec<Item> = now
        .items
        .iter()
        .filter(|item| !identical(old, new, item.num))
        .copied()
        .collect();
    walk(
        old,
        work,
        &Rules {
            excuse: now,
            own: Some(structure),
            absent: &|num| new.object_location(num).is_none(),
            skip: &|item| now.reached.contains(item) && identical(old, new, item.num),
            structure_only: false,
            seeds: &changed,
        },
    )
}

/// Judges `items`, what `walks` reached through the metadata, once every walk is done, and
/// returns what the metadata roots say ([`metadata::findings`]). Metadata is the document
/// information and the XMP stream themselves, and only where nothing else reaches them: an object
/// they name, or one reached another way too, is judged as anything else a viewer follows.
fn judge_metadata(
    judge: &mut Judge<'_>,
    (old, new): (&Cos, &Cos),
    work: &mut Work,
    (items, walks): (&BTreeSet<Item>, &[&Walked]),
    (locks, owners): (&[&FieldLock], &mut BTreeMap<u32, Owner>),
) -> Vec<RevisionChange> {
    let roots = metadata::roots(old, new);
    let shared = metadata::shared(walks, &roots, work);
    for item in items {
        let ctx = if roots.contains(&item.num) && !shared.contains(&item.num) {
            Ctx::Meta
        } else {
            Ctx::Free
        };
        judge_item(judge, old, new, &Item { ctx, ..*item }, locks, owners, work);
        if !work.charge(1) {
            break;
        }
    }
    metadata::findings(old, new, &shared, work)
}

/// What comparing the `/DSS` of the signed revision with the file's found: a change to report, or
/// none (`ChangeReason::DssData` is no finding of its own, so the placeholder says everything is
/// kept).
impl State<'_> {
    fn dss_finding(&mut self, old: &Cos) -> RevisionChange {
        match dss::preserved(old, self.new, &mut self.work) {
            Kept::Yes => RevisionChange::new(None, ChangeReason::DssData),
            Kept::No => RevisionChange::new(None, ChangeReason::DssOverwritten),
            Kept::Limit => RevisionChange::new(None, ChangeReason::LimitReached),
        }
    }
}

/// The locks the signature itself carries.
fn own_locks<'l>(locks: &'l [laminapdf_save::SignatureFieldLock], info: &SignatureInfo) -> Vec<&'l FieldLock> {
    locks
        .iter()
        .filter(|l| info.value.is_some() && l.signature.value == info.value)
        .map(|l| &l.lock)
        .collect()
}

/// What the walks say: an object that could not be read, a limit that was reached.
fn walk_findings(walks: &[&Walked], limited: bool) -> Vec<RevisionChange> {
    let mut out = Vec::new();
    if walks.iter().any(|w| w.unreadable) {
        out.push(RevisionChange::new(None, ChangeReason::Unreadable));
    }
    if limited || walks.iter().any(|w| w.limited) {
        out.push(RevisionChange::new(None, ChangeReason::LimitReached));
    }
    out
}

/// Judges one item of a walk against its counterpart in the other document.
fn judge_item(
    judge: &mut Judge<'_>,
    old: &Cos,
    new: &Cos,
    item: &Item,
    locks: &[&FieldLock],
    owners: &mut BTreeMap<u32, Owner>,
    work: &mut Work,
) {
    if identical(old, new, item.num) {
        return;
    }
    // Reading both objects is paid for first, their streams' bytes after.
    if !work.charge(4) {
        return;
    }
    let (Some(before), Some(now)) = (fetch(old, item.num), fetch(new, item.num)) else {
        judge.note(Some(item.num), ChangeReason::Unreadable);
        return;
    };
    let owner = item.owner.map_or_else(Owner::default, |owner| {
        *owners.entry(owner).or_insert_with(|| {
            let was = fetch(old, owner);
            let field = fetch(new, owner).or_else(|| was.clone());
            Owner {
                locked: !locks.is_empty()
                    && field
                        .as_deref()
                        .and_then(Object::as_dict)
                        .is_none_or(|dict| covered(new, locks, dict)),
                // A signature field that held a signature already: what it shows was signed.
                sealed: was.as_deref().and_then(Object::as_dict).is_some_and(|dict| {
                    is_signature_field(old, dict)
                        && inherited(old, dict, "V").is_some_and(|v| !matches!(v, Object::Null))
                }),
            }
        })
    });
    // Comparing is charged by the bytes it may read; `false` once the limit is passed.
    if work.charge(weight(&before).saturating_add(weight(&now))) {
        judge.object(item.ctx, owner, item.num, &before, &now);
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
pub(super) fn identical(old: &Cos, new: &Cos, num: u32) -> bool {
    let (before, after) = (old.object_location(num), new.object_location(num));
    // An object inside an object stream is read, not trusted by place: the stream's own length or
    // filter may be an object that changed.
    before == after && !matches!(before, Some(ObjectLocation::ObjectStream { .. }))
}

/// What holds the changes after `info`: the strictest of the certification (when it came first)
/// and the signature's own permission (the `/P` of its field's `/Lock`).
fn permission_of(
    info: &SignatureInfo,
    covers: usize,
    doc_mdp: Option<&DocMdp>,
    own: &[SignaturePermission],
) -> Option<DocMdpPermission> {
    let certified = doc_mdp
        .filter(|d| {
            d.signature
                .covers
                .and_then(|c| usize::try_from(c).ok())
                .is_some_and(|c| c <= covers)
        })
        .map(|d| d.permission);
    let own = own
        .iter()
        .filter(|p| info.value.is_some() && p.signature.value == info.value)
        .map(|p| p.permission);
    certified.into_iter().chain(own).min()
}

/// The verdict of one signature: the permission check, then the worst class.
fn finish(found: BTreeSet<RevisionChange>, permission: Option<DocMdpPermission>) -> Analysis {
    let mut changes: Vec<RevisionChange> = found.into_iter().collect();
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
        // Validation data and timestamps are allowed at every level: the table says so.
        if !permission.allows_ltv() && changes.iter().any(|c| c.class() == ChangeClass::PermittedLtv) {
            changes.push(RevisionChange::new(None, ChangeReason::CatalogChanged));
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
