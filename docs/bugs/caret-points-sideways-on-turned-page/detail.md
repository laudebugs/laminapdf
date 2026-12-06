# A caret on a turned page pointed sideways

[Resolution](resolution.md).

## What we saw

The annotation parity suite (laudebugs/laminapdf#693) draws every kind of mark on pages turned 0°, 90°, 180° and 270°. On the turned pages the caret was drawn pointing sideways or down beside upright text, so it no longer pointed at the gap between words. Notes and text boxes on the same pages turned with the page. The three renderers it was checked in (pdf.js, PDFium and hayro) agreed, so the drawing itself was wrong, not one of them.

## Cause

A caret's box is stored in user space, the page's own coordinates before `/Rotate` turns it. The appearance drew the caret with its tip at the top of that box, which is the top of the page only when the page is not turned. On a page shown turned a quarter, the user-space top is the side of the screen. Text boxes and stamps avoid this by taking the page's rotation and drawing in an upright frame (`upright`); the caret never took it, so it had nothing to turn by.

## How to reproduce

`laminapdf-build`'s `a_caret_on_a_turned_page_is_drawn_in_the_turned_frame` draws a caret at 90° and looks for the quarter-turn matrix and a tip on the turned top. `laminapdf`'s `a_caret_keeps_the_turn_of_its_page` adds a caret to pages of every rotation and checks what the edit carries.
