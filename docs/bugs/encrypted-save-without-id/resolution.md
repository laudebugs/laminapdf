# Resolution: a saved copy of an encrypted file without `/ID` didn't open

[Diagnosis](detail.md).

## The fix

A save that keeps an R2–R4 handler now writes, as `/ID[0]`, the bytes the handler was unlocked with. For a file without a usable `/ID[0]` the output has an empty one, `/ID [<> <…>]`, and `/ID[1]` is the content hash as in every save.

The bytes have one home: the reader already kept them with the handler, and `Encryptor::key_id0` in `laminapdf-cos` now returns them for revisions 2 to 4. Both writers ask `id::kept_id0` in `laminapdf-save`, which keeps the document's own `/ID[0]`, as written, when it matches those bytes and writes the handler's bytes when it doesn't.

An import of XFDF or FDF comments now ignores an empty permanent identifier, on either side, and compares file names instead (`laminapdf-interchange`). Otherwise any two files saved this way would count as the same document.

Other saves are unchanged. R5 and R6 keys don't depend on `/ID`, so a file without one gets a derived `/ID`, and so does a save that removes the protection or replaces it with a new handler.

## Why an empty `/ID[0]`

The issue named two other fixes. Refusing the save would leave the person unable to keep an edit to a file that opens. Re-encrypting under a new handler would change the protection, which takes the owner password and passwords the save doesn't have. An empty string keeps the passwords, the permissions and the cipher. The cost is an output whose permanent identifier is empty, as the input's effectively was; qpdf and pypdf open it.

## How it was checked

- `crates/laminapdf-save/tests/encrypted_without_id.rs` sweeps three fixtures (R2, R3 and R4) and four trailer variants of the R4 one across an incremental save and two full rewrites (an xref stream and a classic table), then across every pair of those with a rebase between. Each output opens with the user and the owner password. Under the old rule, all 21 outputs of the first sweep and all 63 of the second failed to open. Three more tests check that removing or replacing the protection, or keeping an R6 handler, still derives an `/ID`.
- `crates/laminapdf-interchange/tests/formats.rs`' `an_empty_permanent_id_names_no_document` failed before the import ignored an empty identifier.
- The issue's pypdf script, run for RC4-40, RC4-128 and AES-128, then saved incrementally and as a full rewrite: pypdf and qpdf 12.4.2 open all six outputs with both passwords.
- The three new fixtures are in `fixtures/encrypted/`, so the sweeps over that folder cover them. `encrypted_base.rs`' removal test compared `/ID[0]` before and after for every fixture; a file without `/ID` has nothing to compare, so it now skips that line for one.

## Left for later

- Nothing warns that an encrypted file lacks the `/ID` Table 15 requires.
- The clauses above were checked against ISO 32000-1, Adobe's public copy. ISO 32000-2's text was not at hand.
