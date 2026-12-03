//! [`SetEncryption`]: protect the document with passwords and permissions (E11 plan §2.1);
//! [`RemoveEncryption`]: take the protection off (§2.2). Both change it only for whoever may.
//!
//! The op holds the passwords as [`Secret`]s, which print as `<secret>` and serialise as
//! `null`, so no log, error or crash report carries one. Applying it records the request on the
//! document ([`Document::pending_encryption`](crate::Document::pending_encryption)); the save
//! planner writes the handler, with the entropy the host passes to the save.

use std::fmt;

use laminapdf_syntax::crypt::{Grant, PrintRight};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroize;

use crate::error::{Error, Result};
use crate::op::Effect;

/// A password or key: bytes that overwrite themselves when dropped, print as `<secret>` in
/// `Debug`, and serialise as JSON `null`. An op log that holds one can't replay an encrypted
/// save: reading the `null` back gives a missing secret, and applying an op with one fails with
/// `secret-missing`.
///
/// ```
/// use laminapdf_ops::Secret;
///
/// let secret = Secret::new("hunter2");
/// assert_eq!(format!("{secret:?}"), "<secret>");
/// assert_eq!(serde_json::to_string(&secret)?, "null");
/// assert!(serde_json::from_str::<Secret>("null")?.is_missing());
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// Added in 0.7.0.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret {
    text: String,
    missing: bool,
}

impl Secret {
    /// A secret of `text`'s UTF-8 bytes (an empty one is a password that is not set).
    ///
    /// The text is copied, so pass a reference and wipe the original yourself: a `String` moved
    /// in is dropped unwiped. `Secret::from(String)` takes over the buffer instead.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(text: impl AsRef<str>) -> Self {
        Self::from(text.as_ref().to_owned())
    }

    /// A secret that is not there: what an op log gives back for a password it never stored.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn missing() -> Self {
        Self {
            text: String::new(),
            missing: true,
        }
    }

    /// Whether the secret was left out ([`Secret::missing`]).
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn is_missing(&self) -> bool {
        self.missing
    }

    /// Whether it holds no bytes.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The bytes, for the code that hashes them. Never log what this returns.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn expose(&self) -> &[u8] {
        self.text.as_bytes()
    }

    /// The text, for the code that opens a file with it; `None` for a missing secret. Never log
    /// what this returns.
    ///
    /// Added in 0.9.0.
    #[must_use]
    pub const fn expose_text(&self) -> Option<&str> {
        if self.missing { None } else { Some(self.text.as_str()) }
    }
}

impl From<String> for Secret {
    /// A secret that takes `text`'s buffer instead of copying it, so the Rust-side buffer is the
    /// one overwritten when the secret is dropped. Copies made before (a JavaScript string,
    /// the bytes `wasm-bindgen` decoded it from) are out of its reach.
    fn from(text: String) -> Self {
        Self { text, missing: false }
    }
}

impl Default for Secret {
    /// A password that is not set.
    fn default() -> Self {
        Self::new("")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.text.zeroize();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<secret>")
    }
}

impl Serialize for Secret {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_none()
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        // `from` takes the deserialised string's buffer, so no unwiped copy of it is dropped here.
        Ok(Option::<String>::deserialize(deserializer)?.map_or_else(Self::missing, Self::from))
    }
}

/// How much printing a protected file allows.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum PrintPermission {
    /// No printing.
    None,
    /// Low-resolution printing only.
    LowResolution,
    /// Printing at full quality.
    #[default]
    HighResolution,
}

/// What a person without the permissions (owner) password may do: the controls of the Protect
/// dialog, mapped to the `/P` bits of ISO 32000-2 Table 22 (E11 plan §2.1). Screen readers are
/// always allowed (bit 10), so a protected file stays readable by assistive technology, and
/// editing the contents (bit 4) is allowed only when no permissions password is set.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[expect(clippy::struct_excessive_bools, reason = "one switch per control of the dialog")]
#[non_exhaustive]
pub struct EncryptionPermissions {
    /// Printing (bits 3 and 12).
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub print: PrintPermission,
    /// Copying text and images (bit 5).
    #[serde(default = "yes")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub copy: bool,
    /// Filling in forms and signing (bit 9).
    #[serde(default = "yes")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub fill_forms: bool,
    /// Adding comments (bit 6).
    #[serde(default = "yes")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub comment: bool,
    /// Inserting, rotating and deleting pages (bit 11).
    #[serde(default = "yes")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub assemble: bool,
}

const fn yes() -> bool {
    true
}

impl Default for EncryptionPermissions {
    /// Everything allowed.
    fn default() -> Self {
        Self {
            print: PrintPermission::HighResolution,
            copy: true,
            fill_forms: true,
            comment: true,
            assemble: true,
        }
    }
}

impl EncryptionPermissions {
    /// The same permissions with printing set to `print`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_print(mut self, print: PrintPermission) -> Self {
        self.print = print;
        self
    }

    /// The same permissions with copying text and images allowed or not.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_copy(mut self, allowed: bool) -> Self {
        self.copy = allowed;
        self
    }

    /// The same permissions with filling in forms and signing allowed or not.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_fill_forms(mut self, allowed: bool) -> Self {
        self.fill_forms = allowed;
        self
    }

    /// The same permissions with adding comments allowed or not.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_comment(mut self, allowed: bool) -> Self {
        self.comment = allowed;
        self
    }

    /// The same permissions with inserting, rotating and deleting pages allowed or not.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_assemble(mut self, allowed: bool) -> Self {
        self.assemble = allowed;
        self
    }

    /// The `/P` grant: editing the contents (bit 4) only when `owner_set` is false.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn grant(&self, owner_set: bool) -> Grant {
        let mut grant = Grant::all();
        grant.print = match self.print {
            PrintPermission::None => PrintRight::None,
            PrintPermission::LowResolution => PrintRight::LowResolution,
            PrintPermission::HighResolution => PrintRight::HighResolution,
        };
        grant.extract = self.copy;
        grant.fill_forms = self.fill_forms;
        grant.annotate = self.comment;
        grant.assemble = self.assemble;
        grant.modify = !owner_set;
        grant
    }
}

/// Protects the document: encrypts it with AES-256 (the standard security handler, revision 6)
/// when it is next saved, with `user` as the password that opens it and `owner` as the
/// permissions password that lifts `permissions`.
///
/// The op needs a full rewrite and is a barrier ([ADR 0006] §5): a save that commits it clears
/// the undo history. The passwords never reach the file or a log. An empty `owner` is replaced
/// by a random password the save reports
/// ([`SaveReport::generated_owner_password`](https://docs.rs/laminapdf-save)), since the handler needs
/// one; both passwords empty is refused (`encryption-no-password`). A file that claims PDF/A is
/// refused too (`encryption-pdfa-conflict`), since PDF/A forbids encryption.
///
/// Applying it to an encrypted document changes its passwords or limits. The save needs
/// [`SaveOptions::with_entropy_seed`](https://docs.rs/laminapdf-save) (`encryption-no-entropy`).
///
/// ```
/// use laminapdf_ops::{EncryptionPermissions, Op, SetEncryption};
///
/// let op = Op::from(SetEncryption::new("open sesame", "owner secret"));
/// let json = serde_json::to_string(&op)?;
/// assert!(!json.contains("sesame") && json.contains(r#""user":null"#));
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
///
/// Added in 0.7.0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct SetEncryption {
    /// The password that opens the file; empty for none.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(type = "string | null", optional))]
    pub user: Secret,
    /// The permissions password; empty to have one made.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(type = "string | null", optional))]
    pub owner: Secret,
    /// What the file allows a person without the permissions password.
    #[serde(default)]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub permissions: EncryptionPermissions,
    /// Whether the XMP metadata is encrypted too (default true); with false, readers that
    /// index a file's metadata without a password still can.
    #[serde(default = "yes")]
    #[cfg_attr(feature = "tsify", tsify(optional))]
    pub encrypt_metadata: bool,
}

impl SetEncryption {
    /// An op with `user` and `owner` passwords (either may be empty, not both), everything
    /// allowed and the metadata encrypted. Both passwords are copied, as by [`Secret::new`].
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn new(user: impl AsRef<str>, owner: impl AsRef<str>) -> Self {
        Self {
            user: Secret::new(user),
            owner: Secret::new(owner),
            permissions: EncryptionPermissions::default(),
            encrypt_metadata: true,
        }
    }

    /// The same op with `permissions`.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_permissions(mut self, permissions: EncryptionPermissions) -> Self {
        self.permissions = permissions;
        self
    }

    /// The same op, leaving the XMP metadata unencrypted when `encrypt` is false.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn with_encrypt_metadata(mut self, encrypt: bool) -> Self {
        self.encrypt_metadata = encrypt;
        self
    }

    /// Checks the request and records it. Nothing in the overlay changes, so the document's own
    /// objects stay as they are until the save. Over an encrypted file it is a change of
    /// passwords or limits, which only whoever may change the protection can ask for.
    pub(crate) fn apply_to(&self, doc: &laminapdf_model::Document) -> Result<Effect> {
        if self.user.is_missing() || self.owner.is_missing() {
            return Err(Error::SecretMissing);
        }
        authorise(doc.cos())?;
        if self.user.is_empty() && self.owner.is_empty() {
            return Err(Error::EncryptionNoPassword);
        }
        if let laminapdf_model::xmp::PacketState::Parsed(packet) = doc.xmp()?
            && packet.pdfa_part().is_some()
        {
            return Err(Error::EncryptionPdfaConflict);
        }
        Ok(Effect {
            encryption: Some(SecurityChange::Set(Box::new(self.clone()))),
            ..Effect::default()
        })
    }
}

/// Removes the document's encryption when it is next saved: the save writes the whole file
/// again in plaintext, with no `/Encrypt` dictionary and none of its earlier revisions (E11 plan
/// §2.2). It has no payload: who may remove the protection is read from the open document.
///
/// Only whoever may change the protection can apply it: a file opened with the owner
/// (permissions) password, or with a user password that grants every permission. A file opened
/// with a user password that restricts anything, the empty one included, is refused with
/// `owner-password-required` until the owner password is given with
/// [`Document::authenticate_owner`](crate::Document::authenticate_owner). A file that isn't
/// encrypted is refused with `not-encrypted`.
///
/// The op needs a full rewrite and is a barrier ([ADR 0006] §5): it changes no object, undo
/// does not reach it, [`Document::cancel_encryption`](crate::Document::cancel_encryption) drops
/// it, and the save that writes it clears the undo history. On a signed file the rewrite
/// invalidates every signature, so the save refuses unless signatures may be removed.
///
/// ```
/// use laminapdf_ops::{Op, RemoveEncryption};
///
/// let op = Op::from(RemoveEncryption::new());
/// assert_eq!(serde_json::to_string(&op)?, r#"{"op":"removeEncryption","args":{}}"#);
/// assert!(op.requires_rewrite());
/// # Ok::<(), serde_json::Error>(())
/// ```
///
/// [ADR 0006]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0006-op-log-and-undo.md
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub struct RemoveEncryption {}

impl RemoveEncryption {
    /// The op that removes the document's encryption.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn new() -> Self {
        Self {}
    }

    /// Checks who opened the file and records the request; nothing in the overlay changes.
    pub(crate) fn apply_to(doc: &laminapdf_model::Document) -> Result<Effect> {
        if !doc.cos().is_encrypted() {
            return Err(Error::NotEncrypted);
        }
        authorise(doc.cos())?;
        Ok(Effect {
            encryption: Some(SecurityChange::Remove),
            ..Effect::default()
        })
    }
}

/// What the next save does to the document's protection: the last op that asked wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SecurityChange {
    /// Write a new handler ([`SetEncryption`]).
    Set(Box<SetEncryption>),
    /// Write the file in plaintext ([`RemoveEncryption`]).
    Remove,
}

/// The core's check before the protection of an encrypted file changes (E11 plan §2.2), never
/// the interface's.
///
/// # Errors
/// [`Error::OwnerPasswordRequired`] unless whoever opened `cos` may change its protection.
pub(crate) fn authorise(cos: &laminapdf_cos::Document) -> Result<()> {
    if cos.may_change_security() {
        Ok(())
    } else {
        Err(Error::OwnerPasswordRequired)
    }
}

/// The core's check before an encrypted file's pages are copied into any other document
/// (extracted, exported, split, merged, inserted, replaced or placed as a form): whoever may
/// change the protection may, and so may a user whose `/P` grants copying (bit 5, fixed in
/// [`laminapdf_cos::Document::may_copy_out`]), with a matching `/Perms` at R5/R6 (decided by the
/// owner, #900).
///
/// # Errors
/// [`Error::OwnerPasswordRequired`] otherwise.
pub(crate) fn authorise_copy_out(cos: &laminapdf_cos::Document) -> Result<()> {
    if cos.may_copy_out() {
        Ok(())
    } else {
        Err(Error::OwnerPasswordRequired)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_never_prints_or_serialises_its_bytes() {
        let secret = Secret::new("hunter2");
        assert_eq!(format!("{secret:?} {secret:#?}"), "<secret> <secret>");
        assert_eq!(serde_json::to_string(&secret).unwrap(), "null");
    }

    #[test]
    fn a_secret_read_back_from_a_log_is_missing() {
        let secret: Secret = serde_json::from_str("null").unwrap();
        assert!(secret.is_missing() && secret.is_empty());
    }

    #[test]
    fn a_password_sent_by_the_caller_is_kept() {
        let secret: Secret = serde_json::from_str("\"hunter2\"").unwrap();
        assert_eq!((secret.expose(), secret.is_missing()), (&b"hunter2"[..], false));
    }

    #[test]
    fn a_secret_gives_its_text_back_unless_it_is_missing() {
        let texts = [Secret::new("pässwörd"), Secret::default(), Secret::missing()];
        assert_eq!(
            texts.each_ref().map(Secret::expose_text),
            [Some("pässwörd"), Some(""), None]
        );
    }

    #[test]
    fn the_default_secret_is_an_empty_password_that_is_set() {
        assert_eq!(
            (Secret::default().is_empty(), Secret::default().is_missing()),
            (true, false)
        );
    }

    #[test]
    fn the_permissions_password_turns_off_editing_the_contents() {
        let p = EncryptionPermissions::default();
        let (with, without) = (p.grant(true), p.grant(false));
        assert_eq!((with.modify, without.modify), (false, true));
    }

    #[test]
    fn each_dialog_control_reaches_its_grant_field() {
        let p = EncryptionPermissions::default()
            .with_print(PrintPermission::LowResolution)
            .with_copy(false)
            .with_fill_forms(false)
            .with_comment(false)
            .with_assemble(false);
        let grant = p.grant(false);
        assert_eq!(
            (
                grant.print,
                grant.extract,
                grant.fill_forms,
                grant.annotate,
                grant.assemble
            ),
            (PrintRight::LowResolution, false, false, false, false)
        );
    }
}
