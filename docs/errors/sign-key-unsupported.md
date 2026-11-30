# `sign-key-unsupported`

- Type: error
- Kind: `unsupported` (valid input that lamina doesn't implement)

## What happened

The signer's certificate holds a key that lamina doesn't sign with, or isn't an X.509 certificate lamina can read, so nothing was signed.

## Why

lamina builds the signature for ECDSA keys on P-256 and P-384, and for RSA keys with PKCS#1 v1.5. It refuses everything else before anything is written. That means any other key, a certificate that doesn't read as X.509, a signer that holds no certificate and a digest it doesn't know. lamina never writes a signature it can't describe.

## How to fix

Use a certificate with an ECDSA P-256, ECDSA P-384 or RSA key, and give the signer's own certificate first. The software signer reads ECDSA PKCS#8 keys. An RSA key signs through the two-phase API, with the key in the operating system, a card or WebCrypto. A signer that fails or answers wrongly is a different error, `sign-signer-failed`.

## Example

Signing with an Ed25519 certificate fails with `sign-key-unsupported`.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E10d](../todos/done/E10d-pades-signing-core.md): PAdES B-B signing with the two-phase API
- [ADR 0020 §2](../decisions/0020-signatures-and-crypto-backends.md#2-formats-and-levels): the algorithms
