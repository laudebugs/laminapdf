# Resolution: a caret on a turned page pointed sideways

[Diagnosis](detail.md).

## The fix

`Caret` has a `rotation` (0, 90, 180 or 270, the page's `/Rotate`), set with `with_rotation` as a text box's and a stamp's are. `caret_at` and `replace_text` set it from the page. The appearance draws a turned caret in `upright`'s frame, so its tip points up as the page is shown; an unturned caret is drawn as before, byte for byte. The annotation keeps the value as its own `/Rotate`, as a stamp does, so drawing it again (moving it, changing its colour) reads it back and keeps the turn.

## How it was checked

- **Appearance test** at 90°: the content holds the quarter-turn matrix and the tip on the turned top. An unturned caret's tests are unchanged.
- **Façade test** on pages of every rotation: the edit carries the page's rotation, and the saved file holds a caret with an appearance.
- **Read-back test**: `/Rotate` 270, -90 and 45 read as 270, 270 and 0.

## Left for later

- **The parity goldens.** `fixtures/render-golden/annots-parity/` holds the old pictures for the turned pages. They are made on macOS Arm64, so they are regenerated from the nightly's artifact and checked by eye; this change does not touch them.
- **Carets from other programs.** One written without `/Rotate` on a turned page reads as unturned, so drawing it again (a move, a new colour) gives the sideways caret this bug described. Only a caret Lamina PDF added takes the page's turn; turning an existing one would mean reading the page's `/Rotate` at redraw, which `read_spec` has no page to do.
