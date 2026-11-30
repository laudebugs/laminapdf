# laminapdf-sign

Sign PDFs in Rust: PAdES B-B signatures built in two phases, so the private key never enters the library. Most programs use it through [`laminapdf`](../laminapdf/README.md).

`prepare_signature` plans the save, assembles the signing revision in memory with a fixed-size `/Contents` placeholder and a `/ByteRange` over everything else, hashes the byte ranges and returns the signed attributes (CMS, ETSI EN 319 142-1) for a signer to sign. `finish_signature` builds the `SignedData` from the signer's value and injects it. A smart card, WebCrypto or a remote service can sit in between; `Signer` and `sign_document` are the one-call form for keys that answer at once. See [ADR 0020](../../docs/decisions/0020-signatures-and-crypto-backends.md).
