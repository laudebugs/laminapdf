# Detail: a crowded top bar cut the file name to one letter

[Resolution](resolution.md).

## What the user saw

In Edit mode, with an unsaved change, the top bar showed the file name as "F" followed by its ellipsis, the ×, and "1 unsaved change". The rest of the bar fitted on one row, so it did not wrap and nothing else gave way.

## How to reproduce it

1. Open a file with a long name, such as "Quarterly housing trust board report - final draft.pdf", in the web reader.
2. Choose Edit and make a change.
3. Narrow the window until the tools only just fit beside the file area (about 1,300 px with the side panel shut).

## The cause

The top bar is a wrapping flex row. The file area's least width counts its buttons and its save note but not the name, whose least width is none (#771 made it so, so that a bar too narrow for the buttons wraps instead of letting them slide under the mode switcher). The bar therefore stayed on one row as long as the buttons fitted, and the name took whatever width was left, down to nothing.
