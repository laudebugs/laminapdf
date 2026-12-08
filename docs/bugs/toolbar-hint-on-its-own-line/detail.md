# Detail: the toolbar's hint wrapped onto a line of its own

[Resolution](resolution.md).

## What the user saw

In Edit mode, the content toolbar showed its hint ("Click an object to select it · Drag over empty page to select several · Arrow keys nudge · Esc to deselect") on a second line, pushed to the right edge under the tools. Any window narrower than the tools and the whole hint together did this: 1440 px and 1100 px both did, with the side panel shut. The Redact toolbar has the same hint, and wrapped the same way in a narrower window.

## How to reproduce it

1. Open any PDF in the web reader in a window 1440 px wide.
2. Choose Edit.
3. The hint sits on its own line under the tools, at the right.

## The cause

The toolbar is a wrapping flex row, and the hint was a flex item that kept its text on one line. Its basis was its full text width, so when the tools and the hint didn't fit together, the row moved the whole hint to a new line, where `margin-inline-start: auto` pushed it right. The design (A01, `docs/design/paper/add-edit-content.md`) puts the note at the right end of the tool row.
