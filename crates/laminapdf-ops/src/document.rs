//! [`Document`]: a model document that can only be changed through transactions.

use std::collections::{BTreeMap, BTreeSet};
use std::ops;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use laminapdf_cos::{OpenOptions, Reserved, Source};

use crate::annot::{Appearances, Generator};
use crate::blob::{BlobStore, SourceId};
use crate::error::{Error, Result};
use crate::history::{Entry, History, Reverted, UndoOutcome};
use crate::op::Op;
use crate::pending::PendingChanges;
use crate::record::{UndoRecord, revert};
use crate::tx::{Applied, Origin, Tx, TxState};

/// The source documents a session has opened with [`Document::add_source`], by ID.
pub(crate) type Sources = BTreeMap<SourceId, laminapdf_model::Document>;

/// An editable PDF ([ADR 0006]): a [`laminapdf_model::Document`] (it dereferences to one, for
/// reading) whose only write path is a transaction.
///
/// * [`Document::transact`] runs a closure as one atomic transaction; the handle form
///   ([`begin`](Document::begin) / [`apply`](Document::apply) /
///   [`commit`](Document::commit) / [`rollback`](Document::rollback)) is the same thing
///   across calls, for bindings where a closure can't cross the boundary.
/// * [`Document::undo`] / [`redo`](Document::redo) revert local transactions, computing the
///   inverse from the current state.
/// * Two dirty levels (ADR 0006 §7): [`has_unsaved_changes`](Document::has_unsaved_changes)
///   (local transactions since the last save) and the COS level,
///   [`laminapdf_cos::Document::is_dirty`] (the overlay is non-empty).
///
/// There is no `&mut` access to the model or COS document, so nothing changes it outside a
/// transaction:
///
/// ```compile_fail
/// fn sneak(doc: &mut laminapdf_ops::Document) {
///     doc.cos_mut().edit(); // no DerefMut: the model document is read-only from here
/// }
/// ```
///
/// Like the documents below it, it is `Send` but `!Sync`.
///
/// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
///
/// Added in 0.2.0.
#[derive(Debug)]
pub struct Document {
    model: laminapdf_model::Document,
    history: History,
    open: Option<TxState>,
    /// Set by a save whose output the document has not been rebased onto yet.
    unrebased: Option<PendingRebase>,
    /// The op classes of the changes since the last rebase (for the save planner).
    pending: PendingChanges,
    /// The bytes ops name by `BlobId`: source documents for now.
    blobs: BlobStore,
    /// The source documents added in this session, opened (and decrypted).
    sources: Sources,
    /// What draws new annotations' appearances (E4 plan §2.2).
    appearances: Option<Generator>,
    /// What writes replacement images (E7 plan §2.3).
    images: Option<crate::images::ImageWriter>,
    /// Which fields signatures lock, which calculations skip (E8 plan §2.3).
    locks: Option<crate::forms::Locks>,
    /// The protection the next save writes ([`SetEncryption`](crate::SetEncryption)) or drops
    /// ([`RemoveEncryption`](crate::RemoveEncryption)): held outside the overlay, since it
    /// changes no object, and never undone, as a barrier.
    encryption: Option<crate::security::SecurityChange>,
    /// The signature the next signing save makes ([`Sign`](crate::Sign)): held outside the
    /// overlay, since it changes no object, and never undone, as a barrier.
    signing: Option<Box<crate::Sign>>,
    /// A sanitising op found nothing to remove, yet asks the next save for a full rewrite so
    /// earlier revisions and orphaned objects go: held outside the overlay, since it changes no
    /// object, and never undone, as a barrier ([`Document::cancel_rewrite`] drops it).
    rewrite: Option<BTreeSet<crate::SanitiseCategory>>,
    /// How many applied transactions removed each category (commits and redos add, undos take
    /// away), so an undone sanitise stops counting in the pending changes while another that
    /// stays applied still does.
    sanitised: BTreeMap<crate::SanitiseCategory, usize>,
    /// The key the last save encrypted its output under, which [`Document::rebase`] opens the
    /// output with (the new handler's key is not in the old file).
    output_key: Option<laminapdf_cos::Encryptor>,
    /// Which document this is, and how many times its content has changed (a commit, an undo,
    /// a redo or a rebase): [`Document::state_token`].
    identity: u64,
    generation: u64,
}

/// What a save that wrote its bytes means for the rebase onto them
/// ([`Document::saved_not_rebased`]).
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PendingRebase {
    /// The output is the old base plus an appended revision that freed nothing: every object
    /// the undo history names still exists under its number and generation, so the history
    /// and the numbers reserved in the session are kept.
    KeepHistory,
    /// The output dropped or freed objects (a full rewrite, or an incremental save that
    /// deleted objects): undo could restore references to objects that no longer exist, so
    /// the history is cleared and reserved numbers are released.
    ClearHistory,
}

/// Where a document stands relative to its last save ([ADR 0005] §3).
///
/// [ADR 0005]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0005-document-model.md
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SaveState {
    /// The overlay is empty: the base is the last opened or saved bytes.
    Clean,
    /// The overlay holds changes.
    Dirty,
    /// Saved to a sink the core can't read back and not rebased yet: reads work; ops,
    /// undo, redo and saves are refused until [`Document::rebase`].
    SavedNotRebased,
}

// ADR 0005 §7: a document can move between threads.
const _: () = {
    const fn assert_send<T: Send>() {}
    assert_send::<Document>();
};

impl From<laminapdf_model::Document> for Document {
    /// Wraps `model`. An overlay that already holds changes was made without ops, so what
    /// kind of change it holds is unknown: [`PendingChanges::unknown`] (every class, and a
    /// full rewrite needed), never empty.
    fn from(model: laminapdf_model::Document) -> Self {
        let pending = if model.is_dirty() {
            PendingChanges::unknown()
        } else {
            PendingChanges::default()
        };
        Self {
            model,
            history: History::default(),
            open: None,
            unrebased: None,
            pending,
            blobs: BlobStore::default(),
            sources: BTreeMap::new(),
            appearances: None,
            images: None,
            locks: None,
            encryption: None,
            signing: None,
            rewrite: None,
            sanitised: BTreeMap::new(),
            output_key: None,
            identity: NEXT_IDENTITY.fetch_add(1, Ordering::Relaxed),
            generation: 0,
        }
    }
}

/// What tells one document from another in [`Document::state_token`]: a count of the documents
/// made in this process, never written anywhere.
static NEXT_IDENTITY: AtomicU64 = AtomicU64::new(1);

impl ops::Deref for Document {
    type Target = laminapdf_model::Document;

    fn deref(&self) -> &laminapdf_model::Document {
        &self.model
    }
}

impl Document {
    /// The same document, drawing the appearances of the annotations its ops make with
    /// `appearances` (`laminapdf-build`'s `AnnotationAppearances`). Without one, an op that
    /// draws an annotation fails with [`Error::AppearanceUnavailable`]; the `laminapdf` façade
    /// always sets it.
    ///
    /// Added in 0.3.0.
    #[must_use]
    pub fn with_appearances(mut self, appearances: impl Appearances + Send + 'static) -> Self {
        self.appearances = Some(Generator(Box::new(appearances)));
        self
    }

    /// The same document, skipping the calculated fields `locks` reports locked when a value
    /// changes (`laminapdf-save`'s `SignatureLocks`). Without one, a calculation changes every
    /// total, and the save planner reports a locked one as a conflict; the `laminapdf` façade
    /// always sets it.
    ///
    /// Added in 0.6.0.
    #[must_use]
    pub fn with_field_locks(mut self, locks: impl crate::FieldLocks + Send + 'static) -> Self {
        self.locks = Some(crate::forms::Locks(Box::new(locks)));
        self
    }

    /// The fields [`FlattenForm`](crate::FlattenForm) may take: every terminal field but
    /// signature fields and those a lock reported by [`Document::with_field_locks`] covers, in
    /// the form's order. Without a lock reader, every field but signature fields.
    ///
    /// # Errors
    /// Reading errors.
    ///
    /// Added in 0.7.0.
    pub fn flattenable_fields(&self) -> Result<Vec<laminapdf_model::FieldId>> {
        let form = self.form()?;
        let unsigned: Vec<&laminapdf_model::TerminalField> = form
            .fields
            .iter()
            .filter(|f| f.kind != laminapdf_model::FieldKind::Signature)
            .collect();
        let locked = match &self.locks {
            Some(locks) => locks.0.locked(self, &unsigned)?,
            None => BTreeSet::new(),
        };
        Ok(unsigned
            .into_iter()
            .filter(|f| !locked.contains(&f.id))
            .map(|f| f.id.clone())
            .collect())
    }

    /// Opens a PDF for editing ([`laminapdf_cos::Document::open`]).
    ///
    /// # Errors
    /// As [`laminapdf_cos::Document::open`].
    ///
    /// Added in 0.2.0.
    pub fn open(source: impl Into<Source>, options: OpenOptions) -> Result<Self> {
        Ok(laminapdf_model::Document::open(source, options)?.into())
    }

    /// Adds another PDF as a source document for the ops that copy pages from one (E2 plan
    /// §2.1), and returns its ID: the [`BlobId`](crate::BlobId) of `bytes`, so adding the same
    /// bytes again, here or on another device, gives the same ID (and opens nothing twice).
    ///
    /// The file opens with this document's [`Limits`](laminapdf_cos::Limits); an encrypted
    /// one with `password` (or the empty user password), and its objects are read decrypted,
    /// so what is copied from it is written as plain objects. The password is used here only:
    /// it never enters an op or the log. The bytes stay in the session's [`BlobStore`] until
    /// the document is dropped, so undo, redo and a replayed log find them.
    ///
    /// ```
    /// use laminapdf_ops::{BlobId, Document};
    /// # use laminapdf_cos::{Dict, Object};
    /// # use laminapdf_save::test_support::Writer;
    /// # let file = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    /// #     let mut w = Writer::new(1, 7);
    /// #     let pages = w.add([("Type", Object::name("Pages")), ("Kids", Vec::new().into()), ("Count", 0.into())].into_iter().collect::<Dict>());
    /// #     let root = w.add([("Type", Object::name("Catalog")), ("Pages", pages.into())].into_iter().collect::<Dict>());
    /// #     Ok(w.finish(&[("Root", root)].into_iter().collect())?)
    /// # };
    /// # let (target_bytes, other_bytes) = (file()?, file()?);
    /// let mut doc = Document::open(target_bytes, Default::default())?;
    /// let id = doc.add_source(other_bytes.clone(), None)?;
    /// assert_eq!(id, BlobId::of(&other_bytes));
    /// assert_eq!(doc.add_source(other_bytes, None)?, id);
    /// assert_eq!(doc.source_document(&id)?.page_count()?, 0);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// Bytes already held return the same ID. Given again with the permissions (owner)
    /// password, they lift the limits of a source first added with its open password, so ops
    /// that copy from it ([`InsertPagesFrom`](crate::InsertPagesFrom) and the others, which ask
    /// for [`laminapdf_cos::Document::may_copy_out`]) may. Any other password is checked as a
    /// fresh add would check it and changes nothing.
    ///
    /// The ID is also the [`BlobId`](crate::BlobId) of the bytes, and a page placed as a form
    /// ([`ContentObjectSpec::Form`](crate::ContentObjectSpec::Form)) under it is read from this
    /// source, with the password given here.
    ///
    /// # Errors
    /// As [`laminapdf_cos::Document::open`]: `wrong-password` and `password-required` for an
    /// encrypted file, `not-pdf` and the others for one that doesn't open, whether or not the
    /// bytes are already held; `invalid-structure` when the permissions password given for held
    /// bytes unlocks a different file key (a crafted file). The session is unchanged then.
    ///
    /// Added in 0.2.0.
    pub fn add_source(&mut self, bytes: impl Into<Arc<[u8]>>, password: Option<&str>) -> Result<SourceId> {
        let bytes: Arc<[u8]> = bytes.into();
        let id = SourceId::of(&bytes);
        let mut options = OpenOptions::default().with_limits(*self.model.limits());
        if let Some(password) = password {
            options = options.with_password(password);
        }
        if let Some(held) = self.sources.get_mut(&id) {
            let Some(password) = password else {
                return Ok(id);
            };
            // The same bytes with a password: the permissions password lifts the limits of a
            // source first added with its open password.
            if !held.cos().may_change_security() {
                match held.cos_mut().authenticate_owner(password.as_bytes()) {
                    Ok(()) => return Ok(id),
                    Err(laminapdf_cos::Error::WrongPassword) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            // Any other password must open the file, as it would for a source not held yet;
            // the source stays as it is.
            laminapdf_model::Document::open(Arc::clone(&bytes), options)?;
            return Ok(id);
        }
        let source = laminapdf_model::Document::open(Arc::clone(&bytes), options)?;
        self.blobs.insert(bytes);
        self.sources.insert(id, source);
        Ok(id)
    }

    /// The same document, writing the replacement images of its content edits with `images`
    /// (`laminapdf-build`'s `ImageXObjectWriter`). Without one, an edit that replaces an image
    /// fails with [`Error::ImagesUnavailable`]; the `laminapdf` façade always sets it.
    ///
    /// Added in 0.5.0.
    #[must_use]
    pub fn with_images(mut self, images: impl crate::ImageXObjects + Send + 'static) -> Self {
        self.images = Some(crate::images::ImageWriter(Box::new(images)));
        self
    }

    /// Keeps `bytes` for the session, for ops that name them by [`BlobId`](crate::BlobId) (a
    /// replacement image), and returns their ID. Bytes already held are kept once.
    ///
    /// Added in 0.5.0.
    pub fn add_blob(&mut self, bytes: impl Into<Arc<[u8]>>) -> crate::BlobId {
        self.blobs.insert(bytes)
    }

    /// The source document added with this ID ([`Document::add_source`]).
    ///
    /// # Errors
    /// [`Error::UnknownSource`] when no source with this ID was added in this session.
    ///
    /// Added in 0.2.0.
    pub fn source_document(&self, id: &SourceId) -> Result<&laminapdf_model::Document> {
        self.sources.get(id).ok_or(Error::UnknownSource(*id))
    }

    /// The bytes ops name by [`BlobId`](crate::BlobId) in this session: every source
    /// document's.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    /// The undo and redo stacks.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn history(&self) -> &History {
        &self.history
    }

    /// Keeps at most `depth` undo entries (default [`History::DEFAULT_DEPTH`]).
    ///
    /// Added in 0.2.0.
    pub fn set_undo_depth(&mut self, depth: usize) {
        self.history.set_depth(depth);
    }

    /// Whether local transactions were committed (or undone) since the document was opened
    /// or last [`marked saved`](Document::mark_saved): the UI's "unsaved" dot (ADR 0006 §7).
    /// Remote and system transactions don't count.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.history.is_modified() || self.encryption.is_some() || self.signing.is_some() || self.rewrite.is_some()
    }

    /// The protection the next save writes, when a [`SetEncryption`](crate::SetEncryption)
    /// was applied since the last save: the passwords and limits it asks for. `laminapdf-save`
    /// reads it; a host shows "Encrypting…" from it.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn pending_encryption(&self) -> Option<&crate::SetEncryption> {
        match &self.encryption {
            Some(crate::security::SecurityChange::Set(set)) => Some(set),
            _ => None,
        }
    }

    /// Whether the next save writes the file without its encryption: a
    /// [`RemoveEncryption`](crate::RemoveEncryption) was applied since the last save (and no
    /// [`SetEncryption`](crate::SetEncryption) after it). `laminapdf-save` reads it.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn removes_encryption(&self) -> bool {
        matches!(self.encryption, Some(crate::security::SecurityChange::Remove))
    }

    /// Gives the owner (permissions) password of a file opened with its user password, so the
    /// file's protection may be changed or removed ([`RemoveEncryption`](crate::RemoveEncryption),
    /// [`SetEncryption`](crate::SetEncryption)): the remove-protection dialog's
    /// **Permissions password**. It is checked against the file's `/O` entry and not kept.
    /// Nothing changes when it fails.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open; [`Error::NotEncrypted`] for a
    /// file that isn't encrypted; [`Error::SecretMissing`] for a password an op log left out;
    /// `wrong-password` ([`Error::Cos`]) when it is not the owner password (a user password
    /// that isn't also the owner's included); `invalid-structure` when the owner entry unwraps
    /// a different file key (a crafted file).
    ///
    /// Added in 0.7.0.
    pub fn authenticate_owner(&mut self, password: &crate::Secret) -> Result<()> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        if !self.model.cos().is_encrypted() {
            return Err(Error::NotEncrypted);
        }
        if password.is_missing() {
            return Err(Error::SecretMissing);
        }
        Ok(self.model.cos_mut().authenticate_owner(password.expose())?)
    }

    /// Which document this is and how many times its content has changed since it was opened (a
    /// commit, an undo, a redo, a rebase): two equal tokens mean the same document in the same
    /// state. `laminapdf-sign` ties a prepared signature to it. Meaningless outside the process.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn state_token(&self) -> (u64, u64) {
        (self.identity, self.generation)
    }

    /// The signature the next signing save makes, when a [`Sign`](crate::Sign) was applied: its
    /// target is the field to sign into. `laminapdf-sign` reads it; a host shows "Signing…"
    /// from it. A plain save leaves it pending.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn pending_signing(&self) -> Option<&crate::Sign> {
        self.signing.as_deref()
    }

    /// Drops a pending [`Sign`](crate::Sign) (the person cancelled before signing). Signing is a
    /// barrier, so undo does not reach it.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open.
    ///
    /// Added in 0.7.0.
    pub fn cancel_signing(&mut self) -> Result<()> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.signing = None;
        self.forget_pending_when_clean();
        Ok(())
    }

    /// Writes the signature dictionary of the pending [`Sign`](crate::Sign) into the open
    /// transaction's overlay: `/ByteRange` and a zeroed `/Contents` of `contents_len` bytes as
    /// placeholders, the field's `/V` and `/SigFlags`. `laminapdf-sign` writes the revision
    /// from it, then rolls it back with [`Document::rollback`].
    ///
    /// # Errors
    /// [`Error::InvalidOp`] when no signing is pending; [`Error::NoTransaction`] without an open
    /// transaction; [`Error::UnknownField`] when the field is gone.
    ///
    /// Added in 0.7.0.
    pub fn stage_signature(&mut self, contents_len: usize) -> Result<crate::StagedSignature> {
        if self.open.is_none() {
            return Err(Error::NoTransaction);
        }
        let sign = self
            .signing
            .as_deref()
            .ok_or(Error::InvalidOp("no signature is pending"))?;
        crate::sign::stage(&mut self.model, sign, contents_len)
    }

    /// Records the key the next [`Document::rebase`] opens the saved bytes with: the encryptor
    /// a save wrote them under (`laminapdf-save` calls this; `None` for plaintext output).
    ///
    /// Added in 0.7.0.
    pub fn set_output_key(&mut self, key: Option<laminapdf_cos::Encryptor>) {
        self.output_key = key;
    }

    /// The categories of a sanitising op ([`Sanitise`](crate::Sanitise) or a strip op) that
    /// changed no object and asks the next save for a full rewrite anyway, so the file's earlier
    /// revisions and orphaned objects go; `None` when none asks. The save planner reads it (a
    /// save after a metadata sanitise writes no metadata stamp); a save clears it.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn rewrite_requested(&self) -> Option<&BTreeSet<crate::SanitiseCategory>> {
        self.rewrite.as_ref()
    }

    /// Drops the full rewrite a sanitising op that changed nothing asked for (the person
    /// cancelled before saving). It is a barrier, so undo does not reach it.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open.
    ///
    /// Added in 0.7.0.
    pub fn cancel_rewrite(&mut self) -> Result<()> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.rewrite = None;
        self.forget_pending_when_clean();
        Ok(())
    }

    /// What a [`Sanitise`](crate::Sanitise) of `categories` would remove, with nothing removed:
    /// the op runs in a transaction that is then rolled back, so the report is the one applying
    /// it now gives, and the document keeps no change, no undo step and no request for a
    /// rewrite.
    ///
    /// # Errors
    /// The op's errors (`sanitise-incomplete`, `sanitise-limit`, reading errors);
    /// [`Error::NestedTransaction`] while a transaction is open; [`Error::SavedNotRebased`].
    ///
    /// Added in 0.9.0.
    pub fn preview_sanitise(&mut self, categories: &[crate::SanitiseCategory]) -> Result<crate::SanitiseReport> {
        let applied = self.rolled_back(|tx| tx.apply(crate::Sanitise::new(categories.to_vec())))?;
        Ok(applied
            .sanitised
            .unwrap_or_else(|| crate::SanitiseReport::new(categories)))
    }

    /// Runs `f` in a transaction that is then rolled back, whether `f` worked, failed or
    /// panicked: what it returns, with the document as it was. The object numbers the rollback
    /// frees stay reserved, as after any rolled-back transaction, so later objects may skip them.
    fn rolled_back<T>(&mut self, f: impl FnOnce(&mut Tx<'_>) -> Result<T>) -> Result<T> {
        self.begin(Origin::Local)?;
        // If `f` panics (and the host catches it), the guard rolls the transaction back, as in
        // `run`.
        let mut guard = OpenGuard {
            doc: self,
            settled: false,
        };
        let result = f(&mut guard.doc.tx()?);
        guard.settled = true;
        guard.doc.rollback()?;
        result
    }

    /// Drops a pending [`SetEncryption`](crate::SetEncryption) or
    /// [`RemoveEncryption`](crate::RemoveEncryption) (the person cancelled before saving); the
    /// passwords are zeroised. Both are barriers, so undo does not reach them.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open.
    ///
    /// Added in 0.7.0.
    pub fn cancel_encryption(&mut self) -> Result<()> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.encryption = None;
        self.forget_pending_when_clean();
        Ok(())
    }

    /// Records that the current state was saved (called by `laminapdf-save`).
    ///
    /// Added in 0.2.0.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
        // The save wrote the protection it asked for, and the rewrite a sanitising op asked for.
        self.encryption = None;
        self.rewrite = None;
    }

    /// The kinds of change not yet saved (ADR 0007 §2): what the save planner checks against
    /// the document's signatures. Empty when the overlay is.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn pending_changes(&self) -> &PendingChanges {
        &self.pending
    }

    /// Where the document stands relative to its last save.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn save_state(&self) -> SaveState {
        if self.unrebased.is_some() {
            SaveState::SavedNotRebased
        } else if self.model.is_dirty() {
            SaveState::Dirty
        } else {
            SaveState::Clean
        }
    }

    /// Records that the current state was written by a save that the document has not been
    /// rebased onto yet (called by `laminapdf-save` once the bytes are written): marks it saved
    /// and enters [`SaveState::SavedNotRebased`]; `pending` says what [`Document::rebase`]
    /// keeps.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open (its changes would be lost by
    /// the rebase); [`Error::SavedNotRebased`] when a save is already waiting for its rebase.
    ///
    /// Added in 0.2.0.
    pub fn saved_not_rebased(&mut self, pending: PendingRebase) -> Result<()> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.writable()?;
        self.mark_saved();
        self.unrebased = Some(pending);
        Ok(())
    }

    /// Makes `source`, the bytes the pending save wrote, the new base ([ADR 0005] §3): its
    /// newest xref is loaded, the overlay and its journal are dropped, and the state becomes
    /// [`SaveState::Clean`]. Object numbers, and so `LaminaPdfId`s, are the output's. The undo
    /// history and the reserved numbers are kept or dropped as the save said
    /// ([`PendingRebase`]).
    ///
    /// The shell calls it after a full rewrite to a sink the core couldn't read back
    /// ([`SaveState::SavedNotRebased`]); `laminapdf-save` calls it itself otherwise.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open; [`Error::NoPendingSave`]
    /// unless a save is waiting for its rebase (any other bytes would not match the history,
    /// and the overlay's changes would be lost); COS errors opening `source` (the document is
    /// then unchanged and still waiting).
    ///
    /// [ADR 0005]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0005-document-model.md
    ///
    /// Added in 0.2.0.
    pub fn rebase(&mut self, source: impl Into<Source>) -> Result<()> {
        self.generation = self.generation.wrapping_add(1);
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        let pending = self.unrebased.ok_or(Error::NoPendingSave)?;
        let reserved = match pending {
            PendingRebase::KeepHistory => Reserved::Keep,
            PendingRebase::ClearHistory => Reserved::Release,
        };
        let key = self.output_key.clone().or_else(|| self.model.cos().encryptor());
        self.model.cos_mut().rebase_encrypted(source, reserved, key.as_ref())?;
        self.output_key = None;
        self.unrebased = None;
        self.pending.clear();
        self.sanitised.clear();
        if pending == PendingRebase::ClearHistory {
            self.history = History::new(self.history.depth());
            self.history.mark_saved();
        }
        Ok(())
    }

    /// An empty overlay has nothing left to save: no pending class applies any more.
    fn forget_pending_when_clean(&mut self) {
        if !self.model.is_dirty() && self.encryption.is_none() && self.signing.is_none() && self.rewrite.is_none() {
            self.pending.clear();
            self.sanitised.clear();
        }
    }

    /// Refuses ops, undo and redo while a save waits for its rebase.
    const fn writable(&self) -> Result<()> {
        if self.unrebased.is_some() {
            Err(Error::SavedNotRebased)
        } else {
            Ok(())
        }
    }

    /// Whether a transaction is open (handle form).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn in_transaction(&self) -> bool {
        self.open.is_some()
    }

    /// Runs `f` as one transaction from `origin` ([ADR 0006] §2) and commits it when `f`
    /// returns `Ok`. On `Err` every change is unwound in reverse and nothing is recorded.
    /// Local transactions go on the undo stack.
    ///
    /// ```
    /// use laminapdf_ops::{Document, MetadataPatch, Origin, SetMetadata};
    /// # use laminapdf_cos::{Dict, Object};
    /// # use laminapdf_save::test_support::Writer;
    /// # let mut w = Writer::new(1, 7);
    /// # let pages = w.add([("Type", Object::name("Pages")), ("Kids", Vec::new().into()), ("Count", 0.into())].into_iter().collect::<Dict>());
    /// # let root = w.add([("Type", Object::name("Catalog")), ("Pages", pages.into())].into_iter().collect::<Dict>());
    /// # let bytes = w.finish(&[("Root", root)].into_iter().collect())?;
    ///
    /// let mut doc = Document::open(bytes, Default::default())?;
    /// doc.transact(Origin::Local, |tx| {
    ///     tx.apply(SetMetadata::new(MetadataPatch::new().title(Some("Report")), None))?;
    ///     Ok(())
    /// })?;
    /// assert_eq!(doc.info()?.map(|i| i.title()).transpose()?.flatten().as_deref(), Some("Report"));
    ///
    /// doc.undo()?;
    /// assert!(!doc.is_dirty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] when a transaction is already open;
    /// [`Error::SavedNotRebased`]; what `f` returns.
    ///
    /// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
    ///
    /// Added in 0.2.0.
    pub fn transact<T>(&mut self, origin: Origin, f: impl FnOnce(&mut Tx<'_>) -> Result<T>) -> Result<(T, Applied)> {
        self.run(origin, None, f)
    }

    /// A local [`Document::transact`] that merges into the previous undo entry when that one
    /// has the same `key` and nothing was undone since (typing into a field, ADR 0006 §4).
    ///
    /// # Errors
    /// As [`Document::transact`].
    ///
    /// Added in 0.2.0.
    pub fn transact_coalescing<T>(
        &mut self,
        key: &str,
        f: impl FnOnce(&mut Tx<'_>) -> Result<T>,
    ) -> Result<(T, Applied)> {
        self.run(Origin::Local, Some(key.to_owned()), f)
    }

    /// Applies `ops` in order as one transaction from `origin`.
    ///
    /// # Errors
    /// As [`Document::transact`]; the first op that fails rolls back the whole list.
    ///
    /// Added in 0.2.0.
    pub fn apply_all(&mut self, origin: Origin, ops: impl IntoIterator<Item = Op>) -> Result<Applied> {
        self.transact(origin, |tx| {
            let mut filled = false;
            for op in ops {
                filled |= op.sets_field_value();
                tx.apply_quietly(&op)?;
            }
            // The form's calculations run once, after the last value the batch sets.
            if filled { tx.calculate() } else { Ok(()) }
        })
        .map(|((), applied)| applied)
    }

    /// Runs the form's calculations once, in `/CO` order, as a transaction of their own: each
    /// total whose value changes gets a [`SetFieldValue`](crate::SetFieldValue), and each a
    /// lock covers is skipped and listed in [`Applied::skipped_calculations`]. A change to a
    /// value already does this; call it for a form whose stored totals are stale.
    ///
    /// # Errors
    /// The ops' errors, and COS errors reading the form.
    ///
    /// Added in 0.6.0.
    #[expect(
        clippy::redundant_closure_for_method_calls,
        reason = "`Tx::calculate` names one transaction lifetime; `transact` needs a closure for any"
    )]
    pub fn calculate(&mut self) -> Result<Applied> {
        self.transact(Origin::Local, |tx| tx.calculate())
            .map(|((), applied)| applied)
    }

    fn run<T>(
        &mut self,
        origin: Origin,
        coalesce: Option<String>,
        f: impl FnOnce(&mut Tx<'_>) -> Result<T>,
    ) -> Result<(T, Applied)> {
        self.begin_with(origin, coalesce)?;
        // If `f` panics (and the host catches it), the guard rolls the transaction back, so
        // the document is never left open with half its changes.
        let mut guard = OpenGuard {
            doc: self,
            settled: false,
        };
        let result = f(&mut guard.doc.tx()?);
        guard.settled = true;
        match result {
            Ok(value) => Ok((value, guard.doc.commit()?)),
            Err(e) => {
                guard.doc.rollback()?;
                Err(e)
            }
        }
    }

    /// Opens a transaction from `origin` (handle form, ADR 0006 §2).
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] when one is already open; [`Error::SavedNotRebased`].
    ///
    /// Added in 0.2.0.
    pub fn begin(&mut self, origin: Origin) -> Result<()> {
        self.begin_with(origin, None)
    }

    fn begin_with(&mut self, origin: Origin, coalesce: Option<String>) -> Result<()> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.writable()?;
        self.open = Some(TxState {
            origin,
            mark: self.model.journal_mark(),
            touched: BTreeSet::new(),
            pending: PendingChanges::default(),
            coalesce,
            packet_rewritten: false,
            removed: false,
            outline_repaired: false,
            created_outline_items: Vec::new(),
            created_annotations: Vec::new(),
            destination_uses: Vec::new(),
            declared: Vec::new(),
            page_order: None,
            references: Vec::new(),
            also_deleted: Vec::new(),
            fields: Vec::new(),
            tags_incomplete: Vec::new(),
            links_removed: Vec::new(),
            tags_dropped: Vec::new(),
            renamed_destinations: Vec::new(),
            structure_renamed: Vec::new(),
            cropped_content_remains: Vec::new(),
            bookmarks_dropped: 0,
            rich_text_simplified: Vec::new(),
            not_flattened: Vec::new(),
            xfa_removed: false,
            created_attachments: Vec::new(),
            created_fields: Vec::new(),
            names_still_used: Vec::new(),
            scripts_replaced: Vec::new(),
            attachments_held: Vec::new(),
            skipped_calculations: Vec::new(),
            text_edits: Vec::new(),
            encryption: None,
            signing: None,
            sanitised: None,
        });
        Ok(())
    }

    fn tx(&mut self) -> Result<Tx<'_>> {
        let state = self.open.as_mut().ok_or(Error::NoTransaction)?;
        Ok(Tx {
            doc: &mut self.model,
            sources: &self.sources,
            state,
            appearances: self.appearances.as_ref().map(|g| &*g.0 as &dyn Appearances),
            blobs: &self.blobs,
            images: self.images.as_ref().map(|w| &*w.0 as &dyn crate::ImageXObjects),
            locks: self.locks.as_ref().map(|l| &*l.0 as &dyn crate::FieldLocks),
        })
    }

    /// Applies `op` in the open transaction (handle form). On error the op's own changes are
    /// rolled back and the transaction stays open.
    ///
    /// # Errors
    /// [`Error::NoTransaction`]; as [`Tx::apply`].
    ///
    /// Added in 0.2.0.
    pub fn apply(&mut self, op: impl Into<Op>) -> Result<Applied> {
        self.tx()?.apply(op)
    }

    /// Commits the open transaction (handle form); a local one goes on the undo stack.
    ///
    /// # Errors
    /// [`Error::NoTransaction`].
    ///
    /// Added in 0.2.0.
    pub fn commit(&mut self) -> Result<Applied> {
        let mark = self.open.as_ref().ok_or(Error::NoTransaction)?.mark;
        // Close the transaction only once its changes are taken, so a failure leaves it
        // open (and still rollback-able) instead of applied but on no stack.
        let changes = self.model.cos_mut().take_changes(mark)?;
        let state = self.open.take().ok_or(Error::NoTransaction)?;
        let undo = UndoRecord::from_changes(&changes);
        // The content changed only when something was written or a request recorded: a commit
        // of nothing leaves `state_token` alone.
        if !undo.is_empty() || state.signing.is_some() || state.encryption.is_some() || state.sanitised.is_some() {
            self.generation = self.generation.wrapping_add(1);
        }
        let widgets = state.pending.widgets().iter().cloned().collect();
        if let Some(signing) = state.signing {
            // A barrier too: the signature is made by the signing save, which clears it.
            self.signing = Some(signing);
            self.pending.merge(&state.pending);
        }
        if let Some(encryption) = state.encryption {
            // A barrier: it changes no object, so it has no undo entry of its own; the save
            // writes it and clears it.
            self.encryption = Some(encryption);
            self.pending.merge(&state.pending);
        }
        if undo.is_empty() && state.sanitised.is_some() {
            // Nothing to remove but the history, which only the rewrite takes away.
            // Held apart from the pending changes, which it doesn't join, so cancelling it leaves
            // them as they were; the planner reads both.
            if let Some(report) = &state.sanitised {
                self.rewrite
                    .get_or_insert_default()
                    .extend(report.categories.iter().copied());
            }
        }
        if !undo.is_empty() {
            // A transaction coalesced into the entry before is one undo step with it: a category
            // that entry already counts isn't counted again.
            let counted: BTreeSet<crate::SanitiseCategory> = match state.origin {
                Origin::Local => self
                    .history
                    .coalesces_into(state.coalesce.as_ref())
                    .map(|top| top.pending.sanitised().clone())
                    .unwrap_or_default(),
                _ => BTreeSet::new(),
            };
            let new: BTreeSet<crate::SanitiseCategory> =
                state.pending.sanitised().difference(&counted).copied().collect();
            self.count_categories(&new, true);
            self.pending.merge(&state.pending);
            if state.origin == Origin::Local {
                let dropped = self
                    .history
                    .push(undo.clone(), state.touched.clone(), state.pending, state.coalesce);
                // Transactions that cancel out leave no undo step: what they sanitised no longer
                // counts as undoable, but the rewrite it asked for stays held, as for a sanitise
                // that changed nothing, so the file's earlier revisions still go.
                if let Some(dropped) = dropped {
                    self.count_sanitised(&dropped, false);
                    if !dropped.sanitised().is_empty() {
                        self.rewrite
                            .get_or_insert_default()
                            .extend(dropped.sanitised().iter().copied());
                    }
                }
            } else {
                // A remote or system change ends coalescing: merging across it would let
                // undo overwrite it (ADR 0006 §4).
                self.history.break_chain();
            }
        }
        self.forget_pending_when_clean();
        Ok(Applied {
            undo,
            touched_pages: state.touched,
            packet_rewritten: state.packet_rewritten,
            still_in_earlier_revisions: state.removed,
            declared: state.declared,
            also_deleted: state.also_deleted,
            widgets,
            created_outline_items: state.created_outline_items,
            created_annotations: state.created_annotations,
            outline_repaired: state.outline_repaired,
            destination_uses: state.destination_uses,
            page_order: state.page_order,
            references: state.references,
            fields: state.fields,
            tags_incomplete: state.tags_incomplete,
            links_removed: state.links_removed,
            tags_dropped: state.tags_dropped,
            renamed_destinations: state.renamed_destinations,
            structure_renamed: state.structure_renamed,
            cropped_content_remains: state.cropped_content_remains,
            bookmarks_dropped: state.bookmarks_dropped,
            rich_text_simplified: state.rich_text_simplified,
            not_flattened: state.not_flattened,
            xfa_removed: state.xfa_removed,
            created_attachments: state.created_attachments,
            created_fields: state.created_fields,
            names_still_used: state.names_still_used,
            scripts_replaced: state.scripts_replaced,
            attachments_held: state.attachments_held,
            skipped_calculations: state.skipped_calculations,
            text_edits: state.text_edits,
            sanitised: state.sanitised,
        })
    }

    /// Discards the open transaction (handle form): every change since
    /// [`begin`](Document::begin) is unwound.
    ///
    /// # Errors
    /// [`Error::NoTransaction`].
    ///
    /// Added in 0.2.0.
    pub fn rollback(&mut self) -> Result<()> {
        let state = self.open.take().ok_or(Error::NoTransaction)?;
        self.model.cos_mut().rollback_to(state.mark)?;
        Ok(())
    }

    /// Undoes the newest local transaction ([ADR 0006] §4). Each property it changed is
    /// read as it is now: one that still holds the value the transaction set is restored,
    /// one that another change (a remote one) replaced since is left alone, as is one whose
    /// target is gone. The restoring changes become the redo entry. `Ok(None)` when there is
    /// nothing to undo.
    ///
    /// # Errors
    /// [`Error::NestedTransaction`] while a transaction is open; [`Error::SavedNotRebased`];
    /// COS errors reading the document (the entry stays on the stack).
    ///
    /// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
    ///
    /// Added in 0.2.0.
    pub fn undo(&mut self) -> Result<Option<Reverted>> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.writable()?;
        let Some(entry) = self.history.undo.pop_back() else {
            return Ok(None);
        };
        match self.revert(&entry) {
            Ok((inverse, reverted)) => {
                self.generation = self.generation.wrapping_add(1);
                if let Some(inverse) = inverse {
                    self.history.redo.push(inverse);
                }
                self.count_sanitised(&entry.pending, false);
                self.drop_orphaned_signing();
                Ok(Some(reverted))
            }
            Err(e) => {
                self.history.undo.push_back(entry);
                Err(e)
            }
        }
    }

    /// Counts the categories `pending` sanitised as applied (`applied`) or taken back, and keeps
    /// the pending changes' sanitised categories and rewrite need to what stays applied: undoing
    /// a sanitise forgets it, unless another still holds the category.
    fn count_sanitised(&mut self, pending: &PendingChanges, applied: bool) {
        self.count_categories(pending.sanitised(), applied);
    }

    /// [`Document::count_sanitised`] for the categories themselves.
    fn count_categories(&mut self, categories: &BTreeSet<crate::SanitiseCategory>, applied: bool) {
        if categories.is_empty() {
            return;
        }
        for category in categories {
            let n = self.sanitised.entry(*category).or_default();
            *n = if applied {
                n.saturating_add(1)
            } else {
                n.saturating_sub(1)
            };
        }
        self.sanitised.retain(|_, n| *n > 0);
        let still: BTreeSet<crate::SanitiseCategory> = self.sanitised.keys().copied().collect();
        let rewrite = !still.is_empty() || self.encryption.is_some();
        self.pending.keep_sanitised(&still, rewrite);
    }

    /// Drops a pending signing whose field an undo took away: the request for a new field goes
    /// with the field it created.
    fn drop_orphaned_signing(&mut self) {
        let orphaned = self.signing.as_deref().is_some_and(|sign| match &sign.target {
            crate::SignTarget::Field { field } => self.model.form().is_ok_and(|form| form.field(field).is_none()),
            crate::SignTarget::NewField { .. } => false,
        });
        if orphaned {
            self.signing = None;
            self.forget_pending_when_clean();
        }
    }

    /// Redoes the newest undone transaction, the mirror of [`Document::undo`]. `Ok(None)`
    /// when there is nothing to redo.
    ///
    /// # Errors
    /// As [`Document::undo`].
    ///
    /// Added in 0.2.0.
    pub fn redo(&mut self) -> Result<Option<Reverted>> {
        if self.open.is_some() {
            return Err(Error::NestedTransaction);
        }
        self.writable()?;
        let Some(entry) = self.history.redo.pop() else {
            return Ok(None);
        };
        match self.revert(&entry) {
            Ok((inverse, reverted)) => {
                self.generation = self.generation.wrapping_add(1);
                if let Some(inverse) = inverse {
                    self.history.undo.push_back(inverse);
                }
                self.count_sanitised(&entry.pending, true);
                Ok(Some(reverted))
            }
            Err(e) => {
                self.history.redo.push(entry);
                Err(e)
            }
        }
    }

    /// Reverts `entry` as one transaction; returns the entry that reverts the reversion
    /// (`None` when nothing changed) and what happened.
    fn revert(&mut self, entry: &Entry) -> Result<(Option<Entry>, Reverted)> {
        let cos = self.model.cos_mut();
        let mark = cos.journal_mark();
        let result = revert(&mut cos.edit(), &entry.record);
        let (restored, skipped) = match result {
            Ok(r) => r,
            Err(e) => {
                cos.rollback_to(mark)?;
                return Err(e);
            }
        };
        // `mark` was taken above under this `&mut self` with nothing in between that drains
        // the journal, so it cannot be stale and this cannot fail after `revert` applied.
        let record = UndoRecord::from_changes(&cos.take_changes(mark)?);
        // Even an undo or redo that restored nothing ends coalescing.
        self.history.break_chain();
        // Reverting undoes the entry's changes: an added annotation is deleted, a deleted one
        // comes back, so the usage rights it needs are the entry's turned round.
        let reverted = entry.pending.reverted();
        if !record.is_empty() {
            self.pending.merge(&reverted);
        }
        self.forget_pending_when_clean();
        let outcome = match (restored, skipped.is_empty()) {
            (_, true) => UndoOutcome::Applied,
            (0, false) => UndoOutcome::Skipped { skipped },
            (_, false) => UndoOutcome::Partial { skipped },
        };
        let inverse = (!record.is_empty()).then(|| Entry {
            record,
            touched: entry.touched.clone(),
            key: None,
            serial: entry.serial,
            pending: reverted,
        });
        Ok((
            inverse,
            Reverted {
                outcome,
                touched_pages: entry.touched.clone(),
            },
        ))
    }
}

/// Rolls back the open transaction when dropped before it was committed or rolled back
/// (a panic in the closure of [`Document::transact`]).
struct OpenGuard<'d> {
    doc: &'d mut Document,
    settled: bool,
}

impl Drop for OpenGuard<'_> {
    fn drop(&mut self) {
        if !self.settled {
            // Nothing to report from a drop; a failed rollback leaves the transaction
            // closed and the journal as it was.
            let _ = self.doc.rollback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rolled_back_transaction_closes_even_when_its_closure_panics() {
        let bytes = laminapdf_test_fixtures::classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [] /Count 0 >>",
            ],
            "",
        );
        let mut doc = Document::open(bytes, OpenOptions::default()).unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = doc.rolled_back(|_| -> Result<()> { panic!("an op panicked") });
        }));
        assert_eq!((result.is_err(), doc.in_transaction()), (true, false));
    }
}
