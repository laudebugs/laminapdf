# Reading a dictionary with many keys took time that grew with the square of its size

[Resolution](resolution.md). Reported in [#961](https://github.com/laudebugs/laminapdf/issues/961).

## What we saw

E10l's bounded-work tests (#960) wrote a document information dictionary of 100,000 short keys and read it back. The test timed out at 120 s in a debug build; 10,000 keys took about 2 s. A file of a few megabytes with one such dictionary could make any read of that object slow, in every module that reads it.

## How to reproduce

Parse one dictionary of n keys with `laminapdf_syntax::parse_object`, nothing else:

| Keys | Size | Debug build | Release build |
| --- | --- | --- | --- |
| 1,000 | 9 KB | 3.3 ms | 0.7 ms |
| 10,000 | 115 KB | 275 ms | 58 ms |
| 40,000 | 525 KB | 4.8 s | 1.9 s |
| 100,000 | 1.3 MB | 32.7 s | 17.6 s |

Ten times the keys took about a hundred times as long. The test that found the bug built its dictionary with the same `insert`, so its 120 s covered building as well as reading. These numbers measure reading alone.

## Cause

`laminapdf_syntax::Dict` kept its entries in a `Vec` and searched it from the start for every lookup. The parser adds each key it reads with `Dict::insert`, which first looks for the key among those already read, so that a repeated key replaces the earlier value (the last one wins). Reading n keys therefore made about n²/2 key comparisons. Building a dictionary in code costs the same, since `FromIterator` and every builder use `insert` too. No limit in `Limits` (ADR 0003) caps a dictionary's entries, so a file's dictionary can be as large as the file.
