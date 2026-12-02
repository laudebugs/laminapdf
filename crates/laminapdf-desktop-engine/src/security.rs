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

/// Whether the file as opened or last saved asks for a password: whether it opens without one.
fn needs_password(opened: &Opened) -> bool {
    match laminapdf::Document::open_source(Arc::clone(&opened.source), OpenOptions::new()) {
        Ok(_) => false,
        Err(error) => error.code() == "password-required",
    }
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
    let Some(info) = doc.encryption_info() else {
        return json!({ "info": null, "forbidden": [], "pending": pending, "needsPassword": false }).to_string();
    };
    let p = info.permissions;
    let owner = matches!(info.opened_with, OpenedWith::Owner);
    let gated = Gated {
        annotate: p.annotate,
        modify: p.modify,
        assemble: p.assemble,
        fill_forms: p.fill_forms,
    };
    let forbidden = forbidden_of(gated, owner);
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
    fn every_save_is_given_a_seed() {
        assert!(seeded(SaveOptions::new()).has_entropy_seed());
    }
}
