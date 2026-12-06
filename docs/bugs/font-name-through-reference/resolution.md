# Resolution: a font whose name is written as a reference read as a font with no name

[Diagnosis](detail.md).

## The fix

`Reader::name` (`crates/laminapdf-text/src/extract/font/reader.rs`) reads a name through a reference, and every read of a font's `/BaseFont` and `/Subtype` there goes through it. The editing encoder has its own `name` that resolves through the document (`extract/encode.rs`), used for the subset, Type 0 and Type 3 tests, and, like the font loader, reads a reference to a malformed object as no name. A name that isn't one, or is missing, still reads as no name.

## How it was checked

- **Two regression tests** (`laminapdf-text/tests/extract_fonts.rs`). The advances test gave six zeros before the fix and the direct name's six widths after. The encoder test gave `(true, true)` before, a subset treated as a whole font, and `(true, false)` after, as for a direct subset name.
- **The corpus.** `gen1.pdf` and `gen1-no-dangling.pdf` fail the edit corpus before the fix, in both renderers, and pass after it.
- All of `laminapdf-text`'s tests pass.

## Left for later

- **Other readers.** The inspector in `laminapdf-model` already resolves these names (`FontReader::name`). Other crates read dictionaries of their own writing, whose names are direct.
- **Other values.** This fixes names only. A `/Widths` or `/FirstChar` written as a reference is already read through `Reader::get`.
