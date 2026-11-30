# `sign-placeholder-too-small`

- Type: error
- Kind: `limit` (a size or resource bound was hit)

## What happened

The signature built from the signer's answer is longer than the space reserved for it in the file, so `finish_signature` wrote nothing.

## Why

A signature's `/Contents` is a fixed-length string, and the `/ByteRange` that the signature covers includes everything around it, so the string can't grow once the digest is taken. `prepare_signature` reserves room for the certificates it was given and a signature of the key's size, rounded up to 1 KiB. A signer whose answer carries more than that (a long chain, or a certificate the estimate didn't see) doesn't fit, and lamina refuses to truncate it.

## How to fix

Prepare the signature again with `SignParams::with_reserve` set to the `needed` the error reports. Prepare costs one more digest over the file, not a second save, because nothing has been written yet.

## Example

A signer that sends back a ten-certificate chain after `prepare_signature` reserved room for two.

## Data fields

- `needed`: the bytes to reserve, rounded up to 1 KiB.
- `held`: the bytes the file reserved.

## For contributors

The decisions and todos behind this code:

- [E10d](../todos/ongoing/E10d-pades-signing-core.md): PAdES B-B signing with the two-phase API
- [ADR 0020 §4](../decisions/0020-signatures-and-crypto-backends.md#4-placeholder-sizing): placeholder sizing
