# `signature-malformed`

- Type: error (`laminapdf_sign::SignError::SignatureMalformed`), and the reason of a `Malformed` integrity in a signature report
- Kind: `security` (signatures look tampered with)

## What happened

A signature in the file breaks a structural rule, so validation reports it as malformed and never as valid. The report names the rule that failed.

## Why

A signature covers the file except for its own `/Contents` string. A validator that checks only the cryptography can be fooled by a file that arranges the pieces differently: a `/ByteRange` that leaves out more than the string, a `/Contents` that is empty, not hex, or not the string the range leaves out, or a range that ends in the middle of a revision. lamina checks that `/Contents` is non-empty hex, that `/ByteRange` is `[0 b c d]` with `b` at the `<` of this signature's `/Contents`, that the gap is exactly that hex string, and that `c + d` ends a revision. Any other shape fails, however good the CMS inside it is.

## How to fix

Treat the signature as invalid. If the file should be signed, ask the signer for the original, or sign it again. Do not repair the dictionary by hand: a repaired signature is a different signature.

## Example

A `/ByteRange` of `[0 100 250 400]` whose first gap is 150 bytes wide, while the `/Contents` hex string takes 130.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E10g](../todos/ongoing/E10g-signature-validation.md): signature validation
- [ADR 0020 §8](../decisions/0020-signatures-and-crypto-backends.md#8-validation-result-model): the validation result model and the structural checklist
