# Resolution: the `extract` fuzz target ran out of memory on a page with a huge `/UserUnit`

[Diagnosis](detail.md) · [#986](https://github.com/laudebugs/laminapdf/issues/986)

## The fix

`Covers::new` now files a cover under its grid cells only when it spans at most `MAX_CELLS` (4,096) of them, which is a square 4,096 pt across. It keeps a larger cover in a separate `wide` list, and `covers_box` tests that list for every glyph beside the covers in the glyph's own cell. Memory is now linear in the number of covers, whatever the page's size. Lookups don't change for ordinary pages: a Letter page spans 130 cells.

A cover's result doesn't change either: the same test (the glyph's centre, and at least half its box) runs on the same covers. Only the cells a large cover is found through change.

## How it was checked

- The saved input replays in well under a second through `every_saved_crash_input_replays_without_a_panic` in `crates/laminapdf-extract/tests/regressions.rs`. Before the fix, the same test passed 13.9 GB and was killed.
- `a_cover_millions_of_points_across_is_tested_without_a_cell_each`, in `segments.rs`, builds a cover 10⁸ pt square, about 2.4 × 10¹² cells. The test checks that no cell is filed and that the cover still hides a glyph under it. Without the fix it aborts on the allocation.
- The crate's suites pass: `cargo test -p laminapdf-extract`.

## Left for later

The input isn't minimised: `cargo fuzz tmin` needs the nightly toolchain, which this machine doesn't have. At 5,334 bytes it is small enough to keep as it is.

Covers on a huge page are now found through the `wide` list, which every glyph walks. A page with thousands of huge covers would make that walk slow but not large, and the fuzz target's per-input timeout would report it.
