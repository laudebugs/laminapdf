# The `extract` fuzz target ran out of memory on a page with a huge `/UserUnit`

[Resolution](resolution.md) · [#986](https://github.com/laudebugs/laminapdf/issues/986)

## What was seen

The `extract` leg of the Full lane's fuzz smoke failed on `main` at b837cbe3 (run 47155198565): `libFuzzer: out-of-memory`, 2,080 MB against a 2,048 MB limit, after 4,601 units. No unit was slow, and the report's largest live groups were millions of small allocations. The issue guessed that memory was kept across runs; it wasn't.

## How to reproduce it

The run saved its input, `oom-ba45e85c49c1e2e498b7810995ea3e45f5387dc0` (5,334 bytes), now `fixtures/regressions/extract/oom-ba45e85c49c1e2e498b7810995ea3e45f5387dc0`. Replayed alone through the target's entry point (`crates/laminapdf-extract/tests/regressions.rs`, release build), one call climbed past 13.9 GB before the kernel killed it. One input is enough; nothing builds up across runs.

## What the input is

A two-page file mutated from a `laminapdf-build` golden. Page 2's dictionary reads `/UserUnit 275591`, so one unit of its user space is 275,591 points. Its content fills a 200 × 120 rectangle, which becomes a cover about 55 million by 33 million points in page space. `/UserUnit` must be positive (ISO 32000-2 §14.11.2, Table 31) and has no upper limit, so the page is legal.

## Where the memory went

Under a 3 GB address-space limit, `gdb` stopped at `rust_oom`. The allocation came from `laminapdf_extract::segments::Covers::new`, inserting into its `BTreeMap<(i64, i64), Vec<usize>>`.

`Covers` indexes each paint that can hide text (a cover) by a grid of 64 pt cells, so a glyph tests only the covers in its own cell. `Covers::new` filed each cover under every cell its rectangle spans, with no limit. Page 2's cover spans about 860,000 × 515,000 cells, some 4.4 × 10¹¹ map entries, each a `Vec` of one index: the millions of small allocations the fuzzer reported.

## The cause

The grid assumes a page is a few thousand points across. Nothing bounds the cells one cover may fill, and a page's size has no bound: `/UserUnit`, or a matrix that stretches a path, can make a rectangle any size. `Covers` is the only grid index of this kind in the extractor and the text crate.
