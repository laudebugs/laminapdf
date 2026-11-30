# `sign-signer-failed`

- Type: error
- Kind: `io` (the host failed to supply or take bytes)

## What happened

The signer didn't give a signature, or what it gave isn't one its key's algorithm makes. Nothing was written.

## Why

lamina never holds the private key: a card, a key store, WebCrypto or a service signs the bytes `prepare_signature` returns. That step can fail on its own, such as a PIN that was cancelled or a card that refused. It can also answer with the wrong thing. An ECDSA value must be strict DER or the raw `r` and `s`, each between 1 and the group order. An RSA value must be as long as the key's modulus. lamina checks both before it builds the signature, so a bad answer never reaches the file.

## How to fix

Try again, or check the signer. A cancelled PIN is not a certificate problem. If the signer answers, give ECDSA values as DER or as the raw `r` followed by `s`, and RSA values as the full signature the key made of the bytes to sign.

## Example

A smart card whose PIN prompt is cancelled, or a WebCrypto call that signed the wrong bytes.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E10d](../todos/done/E10d-pades-signing-core.md): PAdES B-B signing with the two-phase API
- [ADR 0020 §3](../decisions/0020-signatures-and-crypto-backends.md#3-signing-is-two-phase-signer-wraps-it-for-local-keys): the two phases
