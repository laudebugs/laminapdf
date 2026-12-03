# A saved copy of an encrypted file without `/ID` didn't open

[Resolution](resolution.md). Reported as [#901](https://github.com/laudebugs/laminapdf/issues/901), from the review of [#898](https://github.com/laudebugs/laminapdf/pull/898).

## What we saw

A file encrypted at revision 2, 3 or 4 with no `/ID` in its trailer opened with its password. After an edit, both an incremental save and a full rewrite succeeded and kept the encryption, but neither output opened again: the password that had opened the input gave `wrong password`. The owner password failed too, so the saved content was lost.

## How to reproduce

Open `fixtures/encrypted/r4-aes-128-no-id.pdf` with `user-pw`, set a title, save, and open the output with `user-pw`. The report built the same kind of file with pypdf: encrypt with an empty `/ID[0]`, then overwrite the `/ID` entry with spaces.

## Cause

Revisions 2 to 4 hash the first element of `/ID` into the file key (ISO 32000-1 Algorithm 2, step e). A file without `/ID` breaks Table 15, which requires one beside `/Encrypt`, but readers hash an empty string for it and open the file.

A save that keeps the protection reuses the key, so the strings and streams it writes are encrypted under the key of the empty `/ID[0]`. The writer chose `/ID` without looking at the handler: finding no `/ID[0]` to keep, it derived one from a hash of the content (`id_array` in `laminapdf-save`). A reader of the output hashed those 16 bytes, got another key and rejected both passwords.

An `/ID` that is an empty array, isn't an array or starts with something other than a string broke the same way, since the reader hashes an empty string for each. The writer also replaced an `/ID` of two empty strings, because it treated an empty `/ID[0]` as missing.
