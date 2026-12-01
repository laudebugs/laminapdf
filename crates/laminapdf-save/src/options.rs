//! [`SaveOptions`] and [`SaveReport`] ([ADR 0007] §1, §3, §5): the mode, the explicit
//! overrides (invalidating signatures, removing encryption) and the writers' settings.
//!
//! [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md

use std::collections::BTreeMap;

use laminapdf_model::PdfDate;

use crate::constraint::SignatureInfo;

/// The 20-byte cross-reference entry ends with a two-byte EOL; both forms are legal (§7.5.4).
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum XrefEol {
    /// `\r\n`.
    #[default]
    CrLf,
    /// ` \n`.
    SpaceLf,
}

impl XrefEol {
    pub(crate) const fn bytes(self) -> &'static [u8] {
        match self {
            Self::CrLf => b"\r\n",
            Self::SpaceLf => b" \n",
        }
    }
}

/// How to save: the mode requested in [`SaveOptions`], and the one a plan resolves to
/// ([`SavePlan::mode`](crate::SavePlan::mode), [`SaveReport::mode`]: never `Auto`).
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SaveMode {
    /// The base bytes unchanged, then an appended revision (§7.5.6).
    Incremental,
    /// A new file holding only what is reachable from the trailer.
    FullRewrite,
    /// Let the planner choose ([ADR 0007] §3): incremental unless only a full rewrite is safe.
    ///
    /// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
    #[default]
    Auto,
}

/// What an incremental save writes to the sink.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum IncrementalOutput {
    /// The whole file: the base bytes, then the appended revision.
    #[default]
    Whole,
    /// Only the appended revision, for a shell that appends to the original file in place.
    /// Its offsets assume it follows the base bytes ([`SaveReport::append_offset`]).
    AppendedOnly,
}

/// Object numbering in a full rewrite.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Renumber {
    /// Keep every object's number and generation, so `LaminaPdfId`s stay valid (ADR 0005 §5).
    #[default]
    Keep,
    /// Number the written objects `1..=n` in their old order, generation 0; the report
    /// carries the old → new map ([`SaveReport::renumbered`]).
    Compact,
}

/// The cross-reference form of a full rewrite. An incremental save always appends the same
/// kind as the base's newest section.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum XrefKind {
    /// Object streams plus an xref stream (PDF 1.5+; ch. 01 §14).
    #[default]
    Stream,
    /// Every object top-level and a classic `xref` table.
    Classic,
}

/// The 32 random bytes a save that encrypts draws its salts, file key and IVs from. Never
/// printed.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct EntropySeed([u8; 32]);

impl std::fmt::Debug for EntropySeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EntropySeed(<redacted>)")
    }
}

/// How to save. Every field has a default; set them with the `with_*` builders.
///
/// The two overrides are off by default and never set implicitly: invalidating signatures
/// ([`SaveOptions::with_invalidate_signatures`]) and removing encryption
/// ([`SaveOptions::with_remove_encryption`]) each need the caller (usually the user, asked by
/// the UI) to opt in.
///
/// ```
/// use laminapdf_save::{Renumber, SaveMode, SaveOptions, XrefKind};
///
/// let options = SaveOptions::new().with_renumber(Renumber::Compact).with_xref(XrefKind::Classic);
/// assert_eq!((options.renumber(), options.xref()), (Renumber::Compact, XrefKind::Classic));
/// assert_eq!((options.mode(), options.invalidate_signatures()), (SaveMode::Auto, false));
/// ```
///
/// Added in 0.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SaveOptions {
    mode: SaveMode,
    invalidate_signatures: bool,
    remove_encryption: bool,
    output: IncrementalOutput,
    renumber: Renumber,
    xref: XrefKind,
    eol: XrefEol,
    metadata_date: Option<PdfDate>,
    instance_id: Option<[u8; 16]>,
    entropy_seed: Option<EntropySeed>,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl SaveOptions {
    /// The defaults: `Auto`, no overrides, whole output, numbers kept, xref stream, `\r\n`
    /// entry EOLs.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            mode: SaveMode::Auto,
            invalidate_signatures: false,
            remove_encryption: false,
            output: IncrementalOutput::Whole,
            renumber: Renumber::Keep,
            xref: XrefKind::Stream,
            eol: XrefEol::CrLf,
            metadata_date: None,
            instance_id: None,
            entropy_seed: None,
        }
    }

    /// The mode to save in ([ADR 0007] §3; default [`SaveMode::Auto`]).
    ///
    /// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_mode(mut self, mode: SaveMode) -> Self {
        self.mode = mode;
        self
    }

    /// The explicit override ([ADR 0007] §3): save even though signatures break. The values
    /// (`/V`) of the signatures the save invalidates and their `/Perms` entries are removed, so
    /// the output carries no signature a viewer would show as broken; the fields stay,
    /// unsigned, and [`SaveReport::invalidated`] lists them. Ask the user first, naming
    /// [`SavePlan::would_invalidate`](crate::SavePlan::would_invalidate).
    ///
    /// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_invalidate_signatures(mut self, invalidate: bool) -> Self {
        self.invalidate_signatures = invalidate;
        self
    }

    /// Save an encrypted document as a plaintext full rewrite: every string and stream
    /// decrypted, no `/Encrypt` (`/ID` kept). Without it a save keeps the document's
    /// protection (an incremental save encrypts what it appends under the key the file was
    /// opened with, a rewrite encrypts everything under it again). A pending
    /// [`RemoveEncryption`](laminapdf_ops::RemoveEncryption) does the same. No effect on an
    /// unencrypted document.
    ///
    /// Only whoever may change the protection can drop it (E11 plan §2.2): a document opened
    /// with its owner password, or with a user password that grants every permission (for
    /// R5/R6, with a `/Perms` that agrees). The planner and every writer check it, so a caller
    /// can't skip it. Pages copied out into a new document (`extract_pages`, `split`, a merge)
    /// are held to the same check, eased by the permission that covers the operation
    /// ([`laminapdf_cos::Document::may_copy_out`]; Proposed, pending owner decision, #900).
    ///
    /// # Errors
    /// The plan and the save fail with `owner-password-required` for a document opened with a
    /// user password that restricts anything; give the owner password first with
    /// [`Document::authenticate_owner`](laminapdf_ops::Document::authenticate_owner).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_remove_encryption(mut self, remove: bool) -> Self {
        self.remove_encryption = remove;
        self
    }

    /// The random bytes a save that writes encryption draws from (E11 plan §2.1): the salts,
    /// the file key and an IV for every string and stream. Core has no ambient randomness, so
    /// the host passes 32 bytes from `crypto.getRandomValues` or `getrandom`; a fixed seed
    /// writes the same file every time (for tests, and a file written with one has predictable
    /// keys). A save of an encrypted document or of a pending
    /// [`SetEncryption`](laminapdf_ops::SetEncryption) without a seed fails with
    /// `encryption-no-entropy`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_entropy_seed(mut self, seed: [u8; 32]) -> Self {
        self.entropy_seed = Some(EntropySeed(seed));
        self
    }

    /// What an incremental save writes.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_output(mut self, output: IncrementalOutput) -> Self {
        self.output = output;
        self
    }

    /// Numbering of a full rewrite.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_renumber(mut self, renumber: Renumber) -> Self {
        self.renumber = renumber;
        self
    }

    /// Xref form of a full rewrite.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_xref(mut self, xref: XrefKind) -> Self {
        self.xref = xref;
        self
    }

    /// The two-byte EOL of classic xref entries (§7.5.4).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_eol(mut self, eol: XrefEol) -> Self {
        self.eol = eol;
        self
    }

    /// When the save happens, as the shell's clock reads it: a save that writes changes stamps
    /// it as `xmp:MetadataDate`, `xmp:ModifyDate` and Info's `/ModDate`, and gives the XMP
    /// packet a new `xmpMM:InstanceID` (E1 plan §2). The core never reads a clock, so without
    /// this (or [`SaveOptions::with_instance_id`]) a save stamps nothing.
    ///
    /// The stamp is an op of class `Metadata` like any other: when it would break a signature's
    /// restriction the pending changes don't already break, the save leaves it out and says so
    /// ([`SaveReport::metadata_not_updated`]). It is never on the undo history.
    ///
    /// ```
    /// use laminapdf_save::SaveOptions;
    ///
    /// let options = SaveOptions::new().with_metadata_date("D:20261110093000Z".parse()?);
    /// assert!(options.metadata_date().is_some());
    /// # Ok::<(), laminapdf_model::InvalidDate>(())
    /// ```
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_metadata_date(mut self, date: PdfDate) -> Self {
        self.metadata_date = Some(date);
        self
    }

    /// The `xmpMM:InstanceID` the save writes, as the 16 bytes of a UUID (written
    /// `uuid:xxxxxxxx-xxxx-…`). Without it, a save that stamps derives one from the content it
    /// writes, so the same edits give the same bytes.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn with_instance_id(mut self, id: [u8; 16]) -> Self {
        self.instance_id = Some(id);
        self
    }

    /// See [`SaveOptions::with_metadata_date`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn metadata_date(&self) -> Option<PdfDate> {
        self.metadata_date
    }

    /// See [`SaveOptions::with_instance_id`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn instance_id(&self) -> Option<[u8; 16]> {
        self.instance_id
    }

    /// Whether a save that writes changes stamps the save-time metadata.
    pub(crate) const fn stamps_metadata(&self) -> bool {
        self.metadata_date.is_some() || self.instance_id.is_some()
    }

    /// See [`SaveOptions::with_mode`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn mode(&self) -> SaveMode {
        self.mode
    }

    /// See [`SaveOptions::with_invalidate_signatures`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn invalidate_signatures(&self) -> bool {
        self.invalidate_signatures
    }

    /// See [`SaveOptions::with_remove_encryption`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn remove_encryption(&self) -> bool {
        self.remove_encryption
    }

    /// See [`SaveOptions::with_entropy_seed`]. The seed itself is not given back.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn has_entropy_seed(&self) -> bool {
        self.entropy_seed.is_some()
    }

    pub(crate) const fn entropy_seed(&self) -> Option<[u8; 32]> {
        match self.entropy_seed {
            Some(EntropySeed(seed)) => Some(seed),
            None => None,
        }
    }

    /// See [`SaveOptions::with_output`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn output(&self) -> IncrementalOutput {
        self.output
    }

    /// See [`SaveOptions::with_renumber`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn renumber(&self) -> Renumber {
        self.renumber
    }

    /// See [`SaveOptions::with_xref`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn xref(&self) -> XrefKind {
        self.xref
    }

    /// See [`SaveOptions::with_eol`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn eol(&self) -> XrefEol {
        self.eol
    }
}

/// What a save wrote.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReport {
    pub(crate) bytes_written: u64,
    pub(crate) mode: SaveMode,
    pub(crate) renumbered: Option<BTreeMap<u32, u32>>,
    pub(crate) append_offset: Option<u64>,
    pub(crate) invalidated: Vec<SignatureInfo>,
    pub(crate) encryption_removed: bool,
    pub(crate) encrypted: bool,
    pub(crate) generated_owner: Option<laminapdf_ops::Secret>,
    pub(crate) metadata: MetadataFlags,
    pub(crate) history_cleared: bool,
}

/// What a save did with the document's metadata ([`SaveReport::metadata_updated`] and the
/// two after it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct MetadataFlags {
    pub(crate) updated: bool,
    pub(crate) not_updated: bool,
    pub(crate) packet_rewritten: bool,
}

impl SaveReport {
    /// Bytes written to the sink.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn bytes_written(&self) -> u64 {
        self.bytes_written
    }

    /// The writer that ran ([`SaveMode::Incremental`] or [`SaveMode::FullRewrite`]).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn mode(&self) -> SaveMode {
        self.mode
    }

    /// For [`Renumber::Compact`]: every written object's old number → new number.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn renumbered(&self) -> Option<&BTreeMap<u32, u32>> {
        self.renumbered.as_ref()
    }

    /// For an incremental save: the offset in the complete file where the appended revision
    /// starts (the base's length).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn append_offset(&self) -> Option<u64> {
        self.append_offset
    }

    /// The signatures the save invalidated under the explicit override (their values and
    /// `/Perms` entries removed); empty otherwise.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn invalidated(&self) -> &[SignatureInfo] {
        &self.invalidated
    }

    /// Whether the save removed the document's encryption
    /// ([`SaveOptions::with_remove_encryption`]).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn encryption_removed(&self) -> bool {
        self.encryption_removed
    }

    /// Whether the output is encrypted: a pending [`SetEncryption`](laminapdf_ops::SetEncryption)
    /// was written, or the document's own encryption kept.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn encrypted(&self) -> bool {
        self.encrypted
    }

    /// The permissions password the save made because the op's was empty, as text: show it
    /// once and tell the person to keep it, since nothing else can lift the file's limits.
    /// `None` when the caller gave one, or the save wrote no new handler.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn generated_owner_password(&self) -> Option<&laminapdf_ops::Secret> {
        self.generated_owner.as_ref()
    }

    /// Whether the save stamped the save-time metadata ([`SaveOptions::with_metadata_date`]).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn metadata_updated(&self) -> bool {
        self.metadata.updated
    }

    /// Whether the options asked for the save-time metadata and the save left it out, because
    /// writing it would have broken a signature's restriction that the saved changes keep (a
    /// form fill on a certified file, which allows form filling but not metadata changes). The
    /// file's Info and `/Metadata` are as the changes left them.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn metadata_not_updated(&self) -> bool {
        self.metadata.not_updated
    }

    /// Whether the save emptied the document's undo history: a full rewrite does, and so does
    /// an incremental save that freed objects (their numbers may be reused). For a copy
    /// ([`Save::save_copy`](crate::Save::save_copy)), whether adopting it as the save would.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn history_cleared(&self) -> bool {
        self.history_cleared
    }

    /// Whether an edit saved here rewrote the XMP packet whole, because it was UTF-16 or marked
    /// read-only (`end="r"`): every property is kept, the packet's layout and comments are not.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn packet_rewritten(&self) -> bool {
        self.metadata.packet_rewritten
    }
}
