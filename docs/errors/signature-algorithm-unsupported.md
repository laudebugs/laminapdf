# `signature-algorithm-unsupported`

- Type: error (`laminapdf_sign::SignError::SignatureAlgorithmUnsupported`), and the code of a signature report whose integrity or cryptography is not decided
- Kind: `unsupported` (valid input that lamina doesn't implement)

## What happened

A signature uses an algorithm, a curve, a key size or a sub-filter that lamina's validator does not accept. It cannot say whether the signature holds, so the report says that and never calls the signature valid.

## Why

lamina accepts SHA-1 (reported as weak), SHA-256, SHA-384 and SHA-512 digests, with RSA PKCS#1 v1.5 and RSA-PSS keys of 1024 to 8192 bits, ECDSA over P-256 and P-384, and Ed25519. A signature outside that set, or one whose algorithm does not belong to its signer's key, is reported as unsupported. So are the deprecated sub-filters `adbe.pkcs7.sha1` and `adbe.x509.rsa_sha1`. Guessing would turn a signature lamina cannot check into a green tick.

## How to fix

Check the file with a tool that supports the algorithm, or ask the signer for a signature with one of the algorithms above. The file itself is not damaged.

## Example

A signature whose digest algorithm identifier names MD5, or whose signer's key is on the P-521 curve.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E10g](../todos/ongoing/E10g-signature-validation.md): signature validation
- [ADR 0020 §2](../decisions/0020-signatures-and-crypto-backends.md#2-formats-and-levels): the algorithms the validator accepts
