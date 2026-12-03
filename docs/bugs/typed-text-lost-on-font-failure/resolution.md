# Resolution: the box closes only once its fonts are here

## Fix

An added box now closes in two steps (`apps/web/src/content/controller.ts`). The fonts are fetched while the box stays open, and the box closes only when the whole font plan is in hand.

- A failed fetch leaves the box open with its text and brings back its inspector. A message says that a font couldn't be loaded. If Edit mode was left meanwhile, the message quotes the text, and the box returns with the mode. Deleting the text closes a box whose font never arrives.
- If the text or its look changes while a font is on its way, or the person goes back into the box, it stays open.
- Opening another box waits for the open one to close, so a box that can't be saved is never replaced. Choosing a tool or pressing elsewhere meanwhile drops the request. The layer takes the focus off a closing box at once, so the next box starts with its own text.
- A refused op brings the box back with its text, in place of an empty box opened since. If that box has text, a message quotes the unsaved text in full.

The other callers now say why nothing happened. A font change on selected text, or on lines of the page's own text, shows a message. Edit text has a plan of its own for a font that didn't load. The line stays open, even if Edit mode is left and entered again. The inspector says why, and a second Escape gives the text up.

The second fault is fixed too. `#editText` now compares a font changed during typing with the font the box had, so the change is saved.

## Proof

- `apps/web/src/content/controller-typing.test.ts` drives the controller and its layer in Node with a `fetch` that fails or waits. It covers a new box, an existing box, a symbol, a second box, a slow download, a return to the box, leaving Edit mode, a refused op, and the font changes.
- `text-edit.test.ts` covers a line of the page's own text whose substitute font doesn't load.
- `apps/web/e2e/content-edit.e2e.test.ts` blocks the font requests in the built reader, types "Total ∑", presses Done and elsewhere, then unblocks them and saves. pdf.js reads the text back.

## Left for later

- A box that couldn't be saved isn't counted as an unsaved change: saving or closing the document leaves its text out, as with any box still open.
- The box remembers its page by position. Reordering pages in another mode while it waits would move it to whatever page holds that position.
