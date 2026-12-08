# Resolution: a long name keeps about ten characters, and the bar wraps first

[Detail](detail.md).

## The fix

A name of more than 16 characters now shrinks only down to a floor (`top-bar-name-min-width`, 96 px): about ten characters and the ellipsis. The floor counts in the file area's least width, so a bar that can't give the name that much wraps its tools onto a second row, where the name has room again. A name of 16 characters or fewer keeps its whole width; a floor there would leave a gap before the ×, which follows the name (R19). The full name stays in the name's tooltip.

## The tests that prove it

Checked in the built web reader in Chromium with "Quarterly housing trust board report - final draft.pdf" in Edit: at 1,300 px the name shows "Quarterly hou…" on one row; at 1,200 px the tools wrap to a second row and the name shows whole. Before, the name shrank to one letter before the bar wrapped.

The component test "never cuts a long name below about ten characters: a narrower bar wraps its tools instead" (`packages/ui/test/browser/reader.browser.test.tsx`) narrows the bar from 1,400 to 500 px with that name and checks that the name never falls below the floor. Without the fix it fails.
