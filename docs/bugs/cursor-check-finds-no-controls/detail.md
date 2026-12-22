# The cursor test found no controls in Organise

[Resolution](resolution.md).

## What we saw

The nightly on 2026-12-21 (run 50781573667) failed in Chromium: `cursors.e2e.test.ts`, "shows the hand on every control in every main state", with `controls on screen in organise: expected 0 to be greater than or equal to 5`, on its first try and on its retry.

## How to reproduce

Run the cursor check in a loop from the moment the first page tile appears after choosing Organise. On a Mac in Chromium it counted 0 controls on the first pass, 30 while the view transition ran, and all 39 once it ended.

## Cause

The check counts a control only when `elementFromPoint` at its middle meets it, so that covered controls are left out. Choosing Organise switches the mode inside a view transition. The new view's tiles are in the page before the transition ends, and while it runs the pointer can meet none of them. The test waited for a tile, then checked at once. The app behaves as designed: the transition lasts a fraction of a second.
