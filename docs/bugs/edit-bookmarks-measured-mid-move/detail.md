# The bookmarks test measured Edit bookmarks off centre

[Resolution](resolution.md).

## What we saw

The nightly on 2026-12-22 (run 51031338718) failed in Firefox: `bookmarks.e2e.test.ts`, "adds, renames, nests and moves a bookmark and renames a destination", expected the Edit bookmarks button's middle to be within 2 px of the rail's. It was 3.2 px off on the first try and 5.2 px on the retry. The same test passed on later nightlies of the same code.

## Cause

The test read the button's box, then the rail's box, in two calls right after the file opened. The gap differed between tries, which points to the layout still moving between the two reads. We did not reproduce the failure on a Mac.
