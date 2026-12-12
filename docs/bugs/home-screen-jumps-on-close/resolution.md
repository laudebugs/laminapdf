# Resolution: the chrome and the canvas switch together, and the home screen covers what it leaves

- **`useDocumentView`** ([`app.tsx`](../../../apps/web/src/app.tsx)) runs the document switch once, for the whole window. For the frame the browser captures, the chrome and the canvas both keep the state they showed before, and both take the new one inside the switch. The top bar reads a store of that state.
- **`LeftRail`** ([`left-rail.tsx`](../../../packages/ui/src/shell/left-rail.tsx)): when its tabs go, as they do when the document closes, the docked rail leaves at once: the `close` switch captures the home screen in that frame, and a rail keeping its width would hold that capture off centre. Closed by the person, the rail still slides out at its width.
- **[`motion.md`](../../guidelines/motion.md)** §3 and §4 say both: the chrome keeps its old state for the captured frame, and the rail of a closing document leaves without its exit.
- **`.paper-open-scroll`** ([`reader.css`](../../../packages/ui/src/styles/reader.css)) has an opaque background (`--paper-ground`), so opening fades the home screen out over the document instead of showing the document through it.

## Tests

- [`close.e2e.test.ts`](../../../apps/web/e2e/close.e2e.test.ts), "switches the top bar and the canvas in the same frame…": the reader, with motion and the docked rail on, records every frame while the × closes the document. Every frame shows exactly one of the two, the × or the home screen; the home screen's left edge never moves; and its background is opaque in every frame. Run against the code before each of the three changes, it failed on each: a frame with the home screen's chrome over the document, a left edge of 220 px then 0 px, and a background of `rgba(0, 0, 0, 0)`.
- [`feel.browser.test.tsx`](../../../packages/ui/test/browser/feel.browser.test.tsx), "leaves at once, with no exit, when its document closes": a docked rail whose tabs go is gone in the same render and is never marked leaving. It failed before the change: the rail was still on the page.

## In the reader

The reader from this change, in Chromium at 1600 × 1000 px with `fixtures/corpus/outline.pdf`, recorded and read frame by frame against `main`:

- Closing: the top bar, the rail and the canvas change in the same frame, and the home screen fades in at its place and stays there.
- Opening: the home screen stays whole on its opaque background while the document's tab appears, then fades out over the document.

## Left for later

- On the frame a document closes, the rail's panel is empty for one frame under its tabs: the outline and the thumbnails read the engine's stores, which have already let the document go.
- While a document opens, the top bar already shows its name and "Loading pages…" over the inert home screen. This was so before U9f, and the opaque home screen keeps the document out of sight until the switch.
- The desktop app switches only its canvas (`useViewSwitch` in `apps/desktop/src/app.tsx`), so its chrome may still change a frame early. Its rail already leaves with its last tab, and the home screen's background is the shared one.
