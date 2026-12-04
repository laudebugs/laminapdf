---
title: "Open and protect password-protected files"
description: "Open PDFs that need a password, ask again when it is missing or wrong, save them with their protection, and protect a file with a password and limits."
version: "0.9.0"
url: "https://docs.laminapdf.com/guides/password-protected-files/"
---

# Open and protect password-protected files

Open PDFs that need a password, ask again when it is missing or wrong, save them with their protection, and protect a file with a password and limits.

You'll open a PDF that needs a password, and ask your user again when the password is missing or wrong. You need this for bank statements, contracts and other files that people protect before they share them.

This example opens an upload with an optional password and returns the outcome as a value instead of throwing. Its test opens a file encrypted with AES-256 three times: with the right password, with none and with a wrong one:

`packages/sdk/examples/open-untrusted.ts`:

```ts
// Open bytes from someone else: an optional password, tighter limits than the defaults, and the
// outcome as a value rather than an exception. The example writes nothing: it returns what it found.
import { Document, isLaminaPdfError } from "@laminapdf/sdk";

const MiB = 1024 * 1024;
/** Limits for an upload endpoint: each decoded stream, and all of them together. */
const LIMITS = { maxStreamDecoded: 16 * MiB, maxDecodedTotal: 64 * MiB } as const;

/** What opening a file gave: its page count and warning codes, or why it didn't open. */
export type Opened =
  | { readonly ok: true; readonly pages: number; readonly warnings: readonly string[] }
  | { readonly ok: false; readonly code: string; readonly hint: string | undefined };

/** Opens `bytes`, with `password` if the file needs one, under {@link LIMITS}. Needs `init()`. */
export function openUntrusted(bytes: Uint8Array, password?: string): Opened {
  try {
    using doc = Document.open(bytes, { ...(password === undefined ? {} : { password }), limits: LIMITS });
    // Repairs and dropped values are warnings: the file opened, but not exactly as written.
    return { ok: true, pages: doc.pageCount, warnings: doc.warnings.map((w) => w.code) };
  } catch (e) {
    // `password-required`, `wrong-password`, `not-pdf`, `limit-exceeded`, …: a coded error whose
    // message and hint never contain text from the file. Anything else is a bug: let it throw.
    if (isLaminaPdfError(e)) return { ok: false, code: e.code, hint: e.hint };
    throw e;
  }
}
```

## Pass the password

Pass the password when you open the file: `Document.open(bytes, { password })`. The password goes only to the WebAssembly module. Lamina PDF never saves or logs it, and never puts it in an error.

A PDF can have two passwords. The user password opens the file, and the owner password also lifts its restrictions, such as on printing or copying. Lamina PDF checks your password against both:

- **Older files** (RC4 and AES-128) check the user password first.
- **AES-256 files** check the owner password first, as PDF 2.0 requires. So a password that matches both counts as the owner's.

## When the password is missing or wrong

Opening fails with `password-required` when you pass no password, and with `wrong-password` when it matches neither. Nothing else has changed, so ask your user and open the file again.

## Passwords with accents and other symbols

A character such as "é" can be written in more than one way in Unicode, so the same password can arrive as different bytes. In TypeScript, Lamina PDF tries the password as you give it and, after `wrong-password`, again in its NFKC form, the Unicode form that makes such spellings match. Older files also accept a password's Latin-1 bytes. AES-256 files accept the password as given or in the normalised form that PDF 2.0 asks for (SASLprep).

## Save an encrypted file

An encrypted file keeps its protection when you save it. An [incremental save](../../pages/reference/glossary.md#incremental-save) encrypts what it appends under the key the file opened with, and a [full rewrite](../../pages/reference/glossary.md#full-rewrite) encrypts every string and stream again. You don't pass the password a second time. `doc.save()` draws the random bytes it needs from `crypto.getRandomValues`, so the call is the same as for any file.

## Protect a file with a password

`doc.setEncryption({ user, owner, permissions })` protects a file when you next save it, with AES-256 (the standard security handler at revision 6). The `user` password opens the file. The `owner` password, the permissions password, lifts the limits in `permissions`: `print` (`"none"`, `"lowResolution"` or `"highResolution"`), `copy`, `fillForms`, `comment` and `assemble`, each allowed unless you set it to `false`. Give at least one password, or the edit fails with `encryption-no-password`.

```ts
using doc = Document.open(bytes);
doc.setEncryption({ user: "open sesame", owner: "owner secret", permissions: { copy: false } });
const protectedBytes = doc.save();
```

With no `user` password the file opens for anyone and carries only the limits. With no `owner` password the save makes one and returns it in `report.generatedOwnerPassword` (use `doc.saveWithReport()`). Show it once and ask your user to keep it: nothing else can lift the limits.

The save writes the whole file again, so it drops the earlier revisions and breaks any signature. On a signed file it refuses with `would-invalidate-signatures` until you allow that. A file that claims PDF/A can't be encrypted, since PDF/A forbids it: the edit fails with `encryption-pdfa-conflict`, and `removeConformanceClaims` takes the claim off first.

`doc.encryptionInfo()` says how a file is protected: the handler, revision, ciphers, key length, what the file permits and which password opened it. It never returns a key.

## Remove or change the protection

`doc.removeEncryption()` takes the protection off when you next save. The save is a full rewrite with every string and stream in plain text, no encryption dictionary and none of the file's earlier revisions, so anyone who gets the file can read it.

Only the file's owner may lift its protection, and Lamina PDF checks that itself. A file opened with its permissions password may be changed. So may one opened with an open password that allows everything, which is the case when it was protected only to be opened. A file opened with an open password that restricts anything, the empty one included, fails with `owner-password-required`. Ask your user for the permissions password and pass it to `doc.authenticateOwner()` first:

```ts
using doc = Document.open(bytes, { password: openPassword });
doc.authenticateOwner(permissionsPassword); // throws wrong-password if it doesn't match
doc.removeEncryption();
const plainBytes = doc.save();
```

The same check holds when you change the passwords or limits with `doc.setEncryption(…)` on a file that is already encrypted, and when you save with `removeEncryption: true`. The password you pass to `authenticateOwner` is checked against the file and not kept. On a signed file the rewrite breaks the signatures, so the save refuses with `would-invalidate-signatures` until you allow that.

## What stays in memory

Lamina PDF's engine overwrites the passwords it keeps, but JavaScript can't overwrite a string. So treat every password your code touches as readable in memory for an unknown time.

The engine, in WebAssembly, keeps the password a document opened with, those of the sources you added or merged into it, and those of a `setEncryption` waiting for the save. It overwrites these when it drops them, so free a document with `using` or `doc.free()` to choose when. `doc.authenticateOwner()` keeps no password.

Lamina PDF doesn't overwrite these other copies:

- **Your strings.** The password you pass, its NFKC form and `report.generatedOwnerPassword` are JavaScript strings, which stay until the garbage collector takes them and aren't cleared even then.
- **Messages to a Web Worker.** A password you send through the SDK's client for a Web Worker is copied there, as another string.
- **Buffers on the way in and out.** Open options and edits such as `setEncryption` cross into WebAssembly as JSON text, and a generated owner password crosses back through buffers too.
- **The renderers.** The rendering packages don't overwrite their copies, and `@laminapdf/render-hayro` keeps an encrypted file's password until you close its document.
- **The viewer.** `@laminapdf/viewer` keeps an open file's passwords as strings in its Web Worker until the document closes.

In Rust, `OpenOptions`, `Secret` and `MergeInput::password` (a `Secret`) overwrite their buffers when dropped. `OpenOptions::with_password`, `MergeInput::with_password` and `Secret::from(String)` take over a `String`'s buffer. Any call given a `&str` copies it. So do `Secret::new` and `SetEncryption::new`: pass them a reference and wipe your original, because a `String` moved into one is dropped unwiped.

To keep the copies few, pass a password straight from its input field to the call, and leave it out of application state, browser storage and logs.

> **Permissions ask readers, they don't lock the file:** Anyone who can open an encrypted file can read it, copy it and print it, whatever its permissions say. The limits ask readers to behave: Lamina PDF's editor honours them in its tools, and the owner password lifts them. To keep information from someone, don't give them the file, or [remove it first](../../pages/guides/check-what-a-file-hides.md). A password never reaches an op log, an error message or the file.

> **Details:** Lamina PDF reads files encrypted with the standard security handler: RC4 (revisions 2–4), AES-128 (revision 4) and AES-256 (revisions 5 and 6), including crypt filters and unencrypted metadata. It decrypts strings and streams as the file loads.

Next: [open files you don't trust](../../pages/guides/untrusted-files.md).
