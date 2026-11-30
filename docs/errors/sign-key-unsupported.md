# `sign-key-unsupported`

- Type: error
- Kind: `unsupported` (valid input that lamina doesn't implement)

## What happened

The signer's certificate holds a key that lamina doesn't sign with, or the signature value the signer returned isn't of a shape its algorithm makes, so nothing was signed.

## Why

lamina builds the signature for ECDSA keys on P-256 and P-384, and for RSA keys with PKCS#1 v1.5 (ADR 0020 §2). Any other key, a certificate that doesn't read as X.509, a signer that holds no certificate, and an ECDSA value that is neither DER nor the raw `r` and `s` WebCrypto returns, are refused before they reach the file: lamina never writes a signature it can't describe.

## How to fix

Use a certificate with an ECDSA P-256, ECDSA P-384 or RSA key, give the signer's own certificate first, and return ECDSA signatures as DER or as the raw `r` followed by `s`. The software signer reads ECDSA PKCS#8 keys; an RSA key signs through the two-phase API, with the key in the operating system, a card or WebCrypto.

## Example

Signing with an Ed25519 certificate fails with `sign-key-unsupported`.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E10d](../todos/ongoing/E10d-pades-signing-core.md): PAdES B-B signing with the two-phase API
- [ADR 0020 §2](../decisions/0020-signatures-and-crypto-backends.md#2-formats-and-levels): the algorithms
