# Resolution: the hint stays on the tool row and ends in an ellipsis

[Detail](detail.md).

## The fix

The hint now starts at no width (`flex: 1 1 0`, `min-inline-size: 0`), so it never makes the row wrap. It grows up to its text's width (`max-inline-size: max-content`) where the row has room, and cuts off with an ellipsis where it hasn't. Capping its growth at its text keeps the auto margins working in Redact, which centre the mark count and Done. Its `title` gives the whole hint on hover, and screen readers still read the whole status.

The form design toolbar keeps its hint on a row of its own, as before: there it spans the toolbar's width under the tools and wraps across lines.

The Edit, Redact and form design toolbars share the class, so all three change.

## The tests that prove it

Checked in the built web reader at 1440, 1100 and 800 px in Chromium: in Edit the hint sits at the right end of the tool row and ends in an ellipsis; in Redact it fits whole at 1440 px with Done centred. Layout of this kind has no component test; the gallery's states show it.

## Left for later

At 800 px the tools themselves wrap to two rows, and the top bar's controls wrap under the tabs; those are separate fixes.
