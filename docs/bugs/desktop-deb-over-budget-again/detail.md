# The nightly desktop release failed again: the Linux x86_64 .deb grew past 16 MB

[Resolution](resolution.md). The first time: [the .deb was over 16 MB](../desktop-deb-over-budget/detail.md).

## What we saw

The scheduled Desktop release failed three nights in a row at `cargo xtask desktop-release sizes`, on the Linux x86_64 job (runs 46148613290 near the budget, 46268027221 and 46453633909 over it). The fat-LTO engine from the first fix held for a week.

| Nightly | x86_64 `.deb` | |
| --- | ---: | --- |
| 2026-11-27 | 15,777,972 | near the budget |
| 2026-11-28 | 15,997,564 | 2,436 bytes of headroom |
| 2026-11-29 | 16,137,208 | over |
| 2026-11-30 | 16,703,530 | over by 703,530 |

## What grew

The engine again. The merges of these days (form fields and their ops, certification and PAdES signing in the model and the ops, comments, page marks and added text with fonts) each added a little to `laminapdf-ops` and `laminapdf-model`. The desktop engine doesn't link `laminapdf-sign`.

The stripped macOS Arm64 engine, built as the nightly builds it (fat LTO, one codegen unit), is 7,948,936 bytes (gzip 3,700,895), against the 6,195,968 (gzip 2,914,255) the first fix measured on 2026-11-20. Where the bytes are, by the crate whose code a symbol belongs to:

| Crate | Bytes |
| --- | ---: |
| `laminapdf-ops` | 2,183,736 |
| `zmij` (float formatting, for JSON) | 667,816 |
| `laminapdf-model` | 635,140 |
| `laminapdf-text` | 458,071 |
| `serde_core` | 419,176 |
| `pdfium-render` | 393,116 |
| `encoding_rs` | 350,212 |
| `laminapdf-syntax` | 263,928 |
| `laminapdf-save` | 205,920 |

Most of it is code no page waits on: each operation's serde reading and writing, the model, text layout, and JSON.

## The cause

The engine's code grows with every feature the ops and the model gain, and the link settings of the first fix are spent. The budget had 128 KB of headroom after the first fix and has had none since.

## Measurements

The same engine with other settings, on macOS Arm64 (stripped, `gzip -9`):

| Settings | Bytes | gzip |
| --- | ---: | ---: |
| fat LTO, one codegen unit (the nightly) | 7,948,936 | 3,700,895 |
| the 16 crates in `COLD_CRATES` at `opt-level = "s"` | 7,058,496 | 3,243,385 |
| the same at `"z"` | 6,079,248 | 3,101,170 |
| everything at `"s"`, the hot crates at 3 | 6,810,576 | 3,143,831 |
| everything at `"s"` | 6,579,104 | 3,037,160 |

No setting is enough alone: even everything at `"s"` saves 664 KB gzipped, and the Linux `.deb` is 703 KB over. The second row is the one to ship, because it slows nothing a page waits on: the parser, the content interpreter, the writer and the codecs keep the release profile's speed.
