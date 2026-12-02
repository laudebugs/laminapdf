//! A document's protection in the engine (Paper G06): the passwords it keeps while the document is
//! open, so the copies its edits are drawn from open in PDFium (the one it opened with, and those a
//! protect sets); the entropy every save is given; and how the document is protected, as the
//! webview's Protect and Remove protection dialogs read it. The passwords never leave this
//! process: they are wiped when the document closes.

use std::sync::Arc;

use laminapdf::{Cipher, OpenOptions, OpenedWith, SaveOptions};
use laminapdf_desktop_protocol::Password;
use laminapdf_render::{ByteSource, RenderBackend, RenderDocument, RenderError, RenderOpenOptions};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::worker::Opened;

/// `options` with 32 bytes from the OS's random source, which a save that encrypts needs
/// (`encryption-no-entropy` without): salts, the file key and every IV come from them.
pub(crate) fn seeded(options: SaveOptions) -> SaveOptions {
    let mut seed = [0_u8; 32];
    // Without the OS's randomness the save goes on unseeded: one that encrypts then refuses with
    // `encryption-no-entropy`, and every other save needs none.
    match getrandom::fill(&mut seed) {
        Ok(()) => options.with_entropy_seed(seed),
        Err(_) => options,
    }
}

/// Keeps the passwords a protect in op log `log` sets, so the copies drawn from now on open:
/// the permissions password first, which opens them as the person who set it may.
pub(crate) fn keep_keys(opened: &mut Opened, log: &str) {
    let Ok(parsed) = serde_json::from_str::<Value>(log) else {
        return;
    };
    let Some(ops) = parsed.get("ops").and_then(Value::as_array) else {
        return;
    };
    for op in ops
        .iter()
        .filter(|op| op.get("op").and_then(Value::as_str) == Some("setEncryption"))
    {
        for key in ["owner", "user"] {
            let Some(text) = op.pointer(&format!("/args/{key}")).and_then(Value::as_str) else {
                continue;
            };
            if text.is_empty() || opened.keys.iter().any(|kept| kept.expose() == text) {
                continue;
            }
            opened.keys.push(Password::new(text.to_owned()));
        }
    }
}

/// PDFium's document of `source`: opened without a password, else with each kept key in turn
/// (a copy drawn after a protect is encrypted under the passwords it set; after a removal, none).
///
/// # Errors
/// The first open's error when no key opens it; any other error at once.
pub(crate) fn open_render(
    backend: &dyn RenderBackend,
    source: &Arc<dyn ByteSource>,
    options: &RenderOpenOptions,
    keys: &[Password],
) -> Result<Box<dyn RenderDocument>, RenderError> {
    match backend.open(Arc::clone(source), options) {
        Ok(doc) => Ok(doc),
        Err(first) if matches!(first.code(), "password-required" | "wrong-password") => {
            for key in keys {
                let with = options.clone().with_password(key.expose());
                match backend.open(Arc::clone(source), &with) {
                    Ok(doc) => return Ok(doc),
                    Err(error) if error.code() == "wrong-password" => {}
                    Err(error) => return Err(error),
                }
            }
            Err(first)
        }
        Err(error) => Err(error),
    }
}

/// The cipher's name as the SDK's `EncryptionInfo` gives it.
fn cipher(cipher: Cipher) -> &'static str {
    match cipher {
        Cipher::Rc4 => "rc4",
        Cipher::Aes128 => "aes-128",
        Cipher::Aes256 => "aes-256",
        Cipher::Identity => "identity",
        // A cipher a later version adds still encrypts: it is never reported as Identity.
        _ => "other",
    }
}

/// Whether the file as opened or last saved asks for a password: whether it opens without one,
/// tried once per file (a save forgets the answer).
fn needs_password(opened: &Opened) -> bool {
    if let Some(known) = opened.asks_password.get() {
        return known;
    }
    let asks = match laminapdf::Document::open_source(Arc::clone(&opened.source), OpenOptions::new()) {
        Ok(_) => false,
        Err(error) => error.code() == "password-required",
    };
    opened.asks_password.set(Some(asks));
    asks
}

/// What a file's permission bits forbid whoever opened it, as the editors gate it (ISO 32000-2
/// Table 22): comment (bit 6), edit (bit 4), organise (bit 11) and fill (bit 9); nothing for the
/// owner password. The web viewer's `forbiddenOf` does the same; `fixtures/security/forbidden.json`
/// pins both.
fn forbidden_of(gated: Gated, owner: bool) -> Vec<&'static str> {
    if owner {
        return Vec::new();
    }
    [
        ("comment", gated.annotate),
        ("edit", gated.modify),
        ("organise", gated.assemble),
        ("fill", gated.fill_forms),
    ]
    .into_iter()
    .filter_map(|(tool, allowed)| (!allowed).then_some(tool))
    .collect()
}

/// The tool op `op` needs the file to allow (ISO 32000-2 Table 22), `None` for one its
/// permissions don't limit (a change of protection, which the core authorises itself); every op
/// not listed needs `edit` (bit 4). The web viewer's `needsFor` does the same;
/// `fixtures/security/op-permissions.json` pins both.
fn needs_for(op: &str) -> Option<&'static str> {
    match op {
        "setEncryption" | "removeEncryption" | "updateSaveMetadata" => None,
        "addAnnot" | "updateAnnot" | "deleteAnnot" | "addReply" | "setReviewState" | "addLink" | "updateLink"
        | "deleteLink" => Some("comment"),
        "setFieldValue" | "sign" | "removeXfa" => Some("fill"),
        "rotatePage" | "rotatePages" | "insertBlankPages" | "deletePages" | "movePages" | "reversePages"
        | "duplicatePages" | "insertPagesFrom" | "replacePages" | "mergeDocuments" | "addOutlineItem"
        | "updateOutlineItem" | "moveOutlineItem" | "deleteOutlineItem" => Some("organise"),
        _ => Some("edit"),
    }
}

/// The names of the ops in op log `log` (`{ "v": 1, "ops": [ { "op": … } ] }`); none for a log
/// that can't be read, which applying it refuses anyway.
pub(crate) fn op_names(log: &str) -> Vec<String> {
    let Ok(parsed) = serde_json::from_str::<Value>(log) else {
        return Vec::new();
    };
    parsed
        .get("ops")
        .and_then(Value::as_array)
        .map(|ops| {
            ops.iter()
                .filter_map(|op| op.get("op").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether op log `log` changes the protection (a protect or a removal).
pub(crate) fn changes_protection(log: &str) -> bool {
    op_names(log)
        .iter()
        .any(|op| op == "setEncryption" || op == "removeEncryption")
}

/// What `doc`'s permissions forbid whoever opened it now (nothing once the permissions password
/// was given, which makes it count as opened with it).
fn forbidden_now(doc: &laminapdf::Document) -> Vec<&'static str> {
    let Some(info) = doc.encryption_info() else {
        return Vec::new();
    };
    let p = info.permissions;
    let gated = Gated {
        annotate: p.annotate,
        modify: p.modify,
        assemble: p.assemble,
        fill_forms: p.fill_forms,
    };
    forbidden_of(gated, matches!(info.opened_with, OpenedWith::Owner))
}

/// `edit-forbidden` when the file's permissions don't allow an op of `log` for the password that
/// opened it. The library doesn't enforce the limits (E11 plan §10.2); the editor does, here, so
/// no call from the webview gets round the tools it disables.
///
/// # Errors
/// The refusal's code, `edit-forbidden`.
pub(crate) fn permitted(doc: &laminapdf::Document, log: &str) -> Result<(), &'static str> {
    let forbidden = forbidden_now(doc);
    if forbidden.is_empty() {
        return Ok(());
    }
    let refused = op_names(log)
        .iter()
        .filter_map(|op| needs_for(op))
        .any(|tool| forbidden.contains(&tool));
    if refused { Err("edit-forbidden") } else { Ok(()) }
}

/// The protects and removals of protection a document's edit session has made since its last
/// full save: their op logs (with a protect's passwords), wiped when dropped.
#[derive(Default)]
pub(crate) struct Protections {
    done: Vec<Zeroizing<String>>,
    undone: Vec<Zeroizing<String>>,
}

impl Protections {
    /// After op log `log` applied: a change of protection is kept, and any edit drops those undone
    /// (the webview's history cleared its redo steps).
    pub(crate) fn applied(&mut self, log: &str) {
        self.undone.clear();
        if changes_protection(log) {
            self.done.push(Zeroizing::new(log.to_owned()));
        }
    }

    /// Undoes the newest change of protection: dropped from `doc`, and the one before it made again.
    ///
    /// # Errors
    /// The model's code.
    pub(crate) fn undo(&mut self, doc: &mut laminapdf::Document) -> Result<(), &'static str> {
        doc.cancel_encryption().map_err(|e| e.code())?;
        if let Some(newest) = self.done.pop() {
            self.undone.push(newest);
        }
        if let Some(before) = self.done.last() {
            doc.apply_log(before).map_err(|e| e.code())?;
        }
        Ok(())
    }

    /// Redoes the change of protection the last undo took back.
    ///
    /// # Errors
    /// `nothing-to-redo` when none waits; the model's code.
    pub(crate) fn redo(&mut self, doc: &mut laminapdf::Document) -> Result<(), &'static str> {
        let log = self.undone.pop().ok_or("nothing-to-redo")?;
        doc.apply_log(&log).map_err(|e| e.code())?;
        self.done.push(log);
        Ok(())
    }

    /// Undoes (`undo`) or redoes a change of protection.
    ///
    /// # Errors
    /// As [`Protections::undo`] and [`Protections::redo`].
    pub(crate) fn moved(&mut self, doc: &mut laminapdf::Document, undo: bool) -> Result<(), &'static str> {
        if undo { self.undo(doc) } else { self.redo(doc) }
    }

    /// A full save wrote the protection: nothing waits any more.
    pub(crate) fn saved(&mut self) {
        self.done.clear();
        self.undone.clear();
    }

    /// The protect the next save writes, without its passwords (whether each was given), as the
    /// web viewer's `PendingProtection`; `None` when the newest change is a removal or none waits.
    fn pending(&self) -> Option<Value> {
        let log: Value = serde_json::from_str(self.done.last()?).ok()?;
        let args = log
            .get("ops")?
            .as_array()?
            .iter()
            .find(|op| op.get("op").and_then(Value::as_str) == Some("setEncryption"))?
            .get("args")?;
        let given = |key: &str| args.get(key).and_then(Value::as_str).is_some_and(|p| !p.is_empty());
        let permissions = args.get("permissions");
        let allowed = |key: &str| {
            permissions
                .and_then(|p| p.get(key))
                .and_then(Value::as_bool)
                .unwrap_or(true)
        };
        let print = permissions
            .and_then(|p| p.get("print"))
            .and_then(Value::as_str)
            .unwrap_or("highResolution");
        Some(json!({
            "requireOpen": given("user"),
            "limit": given("owner"),
            "permissions": {
                "print": print,
                "copy": allowed("copy"),
                "fillForms": allowed("fillForms"),
                "comment": allowed("comment"),
                "assemble": allowed("assemble"),
            },
            "encryptMetadata": args.get("encryptMetadata").and_then(Value::as_bool) != Some(false),
        }))
    }
}

/// The permission bits the editors gate on.
#[derive(Clone, Copy)]
#[expect(clippy::struct_excessive_bools, reason = "one flag per permission bit")]
struct Gated {
    annotate: bool,
    modify: bool,
    assemble: bool,
    fill_forms: bool,
}

/// How `opened` is protected, as the SDK's `EncryptionInfo`, the tools its limits forbid, the
/// change waiting for the save and whether it asks for a password, as JSON. Never a key.
pub(crate) fn security_json(opened: &Opened) -> String {
    let doc = &opened.lamina;
    let pending = if doc.has_pending_encryption() {
        Value::from("set")
    } else if doc.removes_encryption() {
        Value::from("remove")
    } else {
        Value::Null
    };
    let protect = if pending == "set" { opened.protections.pending() } else { None };
    let Some(info) = doc.encryption_info() else {
        return json!({
            "info": null,
            "forbidden": [],
            "pending": pending,
            "needsPassword": false,
            "pendingProtection": protect,
        })
        .to_string();
    };
    let p = info.permissions;
    let owner = matches!(info.opened_with, OpenedWith::Owner);
    let forbidden = forbidden_now(doc);
    json!({
        "info": {
            "handler": info.handler,
            "version": info.version,
            "revision": info.revision,
            "keyBits": info.key_bits,
            "stringCipher": cipher(info.string_cipher),
            "streamCipher": cipher(info.stream_cipher),
            "encryptMetadata": info.encrypt_metadata,
            "permissions": {
                "print": p.print,
                "printHighQuality": p.print_high_quality,
                "modify": p.modify,
                "copy": p.copy,
                "annotate": p.annotate,
                "fillForms": p.fill_forms,
                "accessibility": p.accessibility,
                "assemble": p.assemble,
            },
            "permissionBits": info.permission_bits,
            "openedWith": if owner { "owner" } else { "user" },
        },
        "forbidden": forbidden,
        "pending": pending,
        "needsPassword": needs_password(opened),
        "pendingProtection": protect,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_permissions_forbid_should_match_the_shared_cases() {
        let cases: Value =
            serde_json::from_slice(&laminapdf_test_fixtures::fixture("security/forbidden.json")).unwrap();
        for case in cases["cases"].as_array().unwrap() {
            let p = &case["permissions"];
            let flag = |name: &str| p[name].as_bool().unwrap();
            let gated = Gated {
                annotate: flag("annotate"),
                modify: flag("modify"),
                assemble: flag("assemble"),
                fill_forms: flag("fillForms"),
            };
            let got = forbidden_of(gated, case["openedWith"] == "owner");
            let want: Vec<&str> = case["forbidden"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert_eq!(got, want, "{case}");
        }
    }

    #[test]
    fn each_op_should_need_the_bit_the_shared_table_gives_it() {
        let table: Value =
            serde_json::from_slice(&laminapdf_test_fixtures::fixture("security/op-permissions.json")).unwrap();
        for tool in ["comment", "fill", "organise"] {
            for op in table[tool].as_array().unwrap() {
                assert_eq!(needs_for(op.as_str().unwrap()), Some(tool), "{op}");
            }
        }
        for op in table["none"].as_array().unwrap() {
            assert_eq!(needs_for(op.as_str().unwrap()), None, "{op}");
        }
        for case in table["cases"].as_array().unwrap() {
            assert_eq!(
                needs_for(case["op"].as_str().unwrap()),
                case["needs"].as_str(),
                "{case}"
            );
        }
    }

    #[test]
    fn a_protect_should_be_told_apart_by_its_ops_not_its_text() {
        let protect = r#"{"v":1,"ops":[{"op":"setEncryption","args":{}}]}"#;
        let named = r#"{"v":1,"ops":[{"op":"setMetadata","args":{"patch":{"title":"setEncryption"}}}]}"#;
        assert!(changes_protection(protect) && !changes_protection(named));
    }

    #[test]
    fn every_save_is_given_a_seed() {
        assert!(seeded(SaveOptions::new()).has_entropy_seed());
    }
}
