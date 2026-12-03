//! A document's protection in the engine (Paper G06): the passwords it keeps while the document is
//! open, so the copies its edits are drawn from open in PDFium (the one it opened with, and those a
//! protect sets); the entropy every save is given; and how the document is protected, as the
//! webview's Protect and Remove protection dialogs read it. The passwords never leave this
//! process: they are wiped when the document closes.

use std::sync::Arc;

use laminapdf::{Cipher, OpenOptions, OpenedWith, SaveOptions};
use laminapdf_desktop_protocol::Password;
use laminapdf_render::{ByteSource, RenderBackend, RenderDocument, RenderError, RenderOpenOptions};
use serde::Deserialize;
use serde::de::{IgnoredAny, Visitor};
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
pub(crate) fn keep_keys(opened: &mut Opened, ops: &[OpHead]) {
    for op in ops.iter().filter(|op| op.op == "setEncryption") {
        for Given(key) in [&op.args.owner, &op.args.user].into_iter().flatten() {
            let Some(key) = key.as_ref().filter(|k| !k.expose().is_empty()) else {
                continue;
            };
            if !opened.keys.iter().any(|kept| kept.expose() == key.expose()) {
                opened.keys.push(key.clone());
            }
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

/// The most changes of protection the engine keeps for undo between two saves: past it, a
/// protect or a removal is refused (`limit-exceeded`) until the document is saved.
const MAX_PROTECTIONS: usize = 64;

/// A password in an op's args, read straight into a [`Password`] (wiped when dropped) and never
/// into a plain `String`; any other value there is skipped.
struct Given(Option<Password>);

impl Given {
    /// Whether a non-empty password was given.
    fn given(&self) -> bool {
        self.0.as_ref().is_some_and(|p| !p.expose().is_empty())
    }
}

impl<'de> Deserialize<'de> for Given {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> Visitor<'de> for Visit {
            type Value = Given;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a password")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Given, E> {
                Ok(Given(Some(Password::new(v.to_owned()))))
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Given, E> {
                Ok(Given(Some(Password::new(v))))
            }
            fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Given, E> {
                Ok(Given(None))
            }
            fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Given, E> {
                Ok(Given(None))
            }
            fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Given, E> {
                Ok(Given(None))
            }
            fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Given, E> {
                Ok(Given(None))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Given, E> {
                Ok(Given(None))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Given, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Given(None))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Given, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Given(None))
            }
        }
        deserializer.deserialize_any(Visit)
    }
}

/// What the engine reads of an op's args: what decides the bits it needs (a sign's target), and
/// what a protect sets. Everything else is skipped, so no password lands in a plain string.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArgsHead {
    target: Option<Value>,
    permissions: Option<Value>,
    encrypt_metadata: Option<Value>,
    user: Option<Given>,
    owner: Option<Given>,
}

/// An op of an op log, as the engine reads it: its name and [`ArgsHead`].
#[derive(Deserialize)]
pub(crate) struct OpHead {
    op: String,
    #[serde(default)]
    args: ArgsHead,
}

/// An op log, as the engine reads it.
#[derive(Deserialize)]
struct LogHead {
    #[serde(default)]
    ops: Vec<OpHead>,
}

/// The ops of op log `log` (`{ "v": 1, "ops": [ { "op": …, "args": … } ] }`); `None` for a log
/// that can't be read this way.
pub(crate) fn op_heads(log: &str) -> Option<Vec<OpHead>> {
    serde_json::from_str::<LogHead>(log).ok().map(|l| l.ops)
}

/// The ops of op log `log`, read once for every guard: a log the engine can't read this way (an
/// op's args as an array, which the core would take) is refused outright, so no guard reads it as
/// empty and lets a protect through.
///
/// # Errors
/// `invalid-op-log`; the message never repeats the log.
pub(crate) fn read_log(log: &str) -> Result<Vec<OpHead>, &'static str> {
    op_heads(log).ok_or("invalid-op-log")
}

/// The tools `op` needs the file to allow (ISO 32000-2 Table 22): none for a change of protection
/// (the core authorises it itself); every op not listed needs `edit` (bit 4). A sign into a new
/// field makes one, which needs `edit` and `comment` (bits 4 and 6); bit 9 fills existing fields
/// only. The web viewer's `needsFor` does the same; `fixtures/security/op-permissions.json` pins both.
fn needs_for(op: &OpHead) -> Vec<&'static str> {
    match op.op.as_str() {
        "setEncryption" | "removeEncryption" | "updateSaveMetadata" => vec![],
        "addAnnot" | "updateAnnot" | "deleteAnnot" | "addReply" | "setReviewState" | "markRedaction" | "addLink"
        | "updateLink" | "deleteLink" => vec!["comment"],
        "setFieldValue" => vec!["fill"],
        "sign" => {
            let kind = op
                .args
                .target
                .as_ref()
                .and_then(|t| t.get("kind"))
                .and_then(Value::as_str);
            if kind == Some("field") {
                vec!["fill"]
            } else {
                vec!["edit", "comment"]
            }
        }
        "rotatePage" | "rotatePages" | "insertBlankPages" | "deletePages" | "movePages" | "reversePages"
        | "duplicatePages" | "insertPagesFrom" | "replacePages" | "mergeDocuments" | "addOutlineItem"
        | "updateOutlineItem" | "moveOutlineItem" | "deleteOutlineItem" => vec!["organise"],
        _ => vec!["edit"],
    }
}

/// Whether `op` changes the protection (a protect or a removal).
fn protects(op: &OpHead) -> bool {
    op.op == "setEncryption" || op.op == "removeEncryption"
}

/// Whether op log `log` changes the protection (a protect or a removal).
pub(crate) fn changes_protection(ops: &[OpHead]) -> bool {
    ops.iter().any(protects)
}

/// `invalid-op` when op log `log` mixes a change of protection with other ops: the webview
/// records a change of protection as a step of its own, which undo takes back alone, so the two
/// sides would disagree about what the step holds.
///
/// # Errors
/// `invalid-op`.
pub(crate) fn alone(ops: &[OpHead]) -> Result<(), &'static str> {
    if ops.iter().any(protects) && ops.len() > 1 {
        Err("invalid-op")
    } else {
        Ok(())
    }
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
pub(crate) fn permitted(doc: &laminapdf::Document, ops: &[OpHead]) -> Result<(), &'static str> {
    let forbidden = forbidden_now(doc);
    let refused = ops.iter().flat_map(needs_for).any(|tool| forbidden.contains(&tool));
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
    /// `limit-exceeded` when op log `log` changes the protection and the engine already keeps
    /// [`MAX_PROTECTIONS`] changes for undo: a save empties them.
    ///
    /// # Errors
    /// `limit-exceeded`.
    pub(crate) fn admits(&self, ops: &[OpHead]) -> Result<(), &'static str> {
        if self.done.len() >= MAX_PROTECTIONS && changes_protection(ops) {
            Err("limit-exceeded")
        } else {
            Ok(())
        }
    }

    /// After op log `log` applied: a change of protection is kept, and any edit drops those undone
    /// (the webview's history cleared its redo steps).
    pub(crate) fn applied(&mut self, log: &str, ops: &[OpHead]) {
        self.undone.clear();
        if changes_protection(ops) {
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
        let ops = op_heads(self.done.last()?)?;
        let args = &ops.iter().find(|op| op.op == "setEncryption")?.args;
        let permissions = args.permissions.as_ref();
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
            "requireOpen": args.user.as_ref().is_some_and(Given::given),
            "limit": args.owner.as_ref().is_some_and(Given::given),
            "permissions": {
                "print": print,
                "copy": allowed("copy"),
                "fillForms": allowed("fillForms"),
                "comment": allowed("comment"),
                "assemble": allowed("assemble"),
            },
            "encryptMetadata": args.encrypt_metadata.as_ref().and_then(Value::as_bool) != Some(false),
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
    let protect = if pending == "set" {
        opened.protections.pending()
    } else {
        None
    };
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
    fn each_op_should_need_the_bits_the_shared_table_gives_it() {
        let table: Value =
            serde_json::from_slice(&laminapdf_test_fixtures::fixture("security/op-permissions.json")).unwrap();
        let named = |op: &Value| op_heads(&json!({ "v": 1, "ops": [op] }).to_string()).unwrap();
        for tool in ["comment", "fill", "organise"] {
            for op in table[tool].as_array().unwrap() {
                let heads = named(&json!({ "op": op, "args": {} }));
                assert_eq!(needs_for(&heads[0]), vec![tool], "{op}");
            }
        }
        for op in table["none"].as_array().unwrap() {
            assert!(
                needs_for(&named(&json!({ "op": op, "args": {} }))[0]).is_empty(),
                "{op}"
            );
        }
        for case in table["cases"].as_array().unwrap() {
            let needs: Vec<&str> = case["needs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
                .collect();
            assert_eq!(needs_for(&named(&case["op"])[0]), needs, "{case}");
        }
    }

    #[test]
    fn an_op_log_with_array_args_should_not_be_read() {
        let arrays = [
            r#"{"v":1,"ops":[{"op":"setEncryption","args":["open-pw"]}]}"#,
            r#"{"v":1,"ops":[{"op":"setMetadata","args":[{"title":"T"}]},{"op":"setEncryption","args":{"user":"pw"}}]}"#,
        ];
        assert!(arrays.iter().all(|log| op_heads(log).is_none()));
    }

    #[test]
    fn a_protect_should_be_told_apart_by_its_ops_not_its_text() {
        let protect = r#"{"v":1,"ops":[{"op":"setEncryption","args":{"user":"open-pw"}}]}"#;
        let named = r#"{"v":1,"ops":[{"op":"setMetadata","args":{"patch":{"title":"setEncryption"}}}]}"#;
        assert!(changes_protection(&op_heads(protect).unwrap()) && !changes_protection(&op_heads(named).unwrap()));
    }

    #[test]
    fn every_save_is_given_a_seed() {
        assert!(seeded(SaveOptions::new()).has_entropy_seed());
    }
}
