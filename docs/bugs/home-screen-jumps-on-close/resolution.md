# Resolution: the chrome and the canvas switch together, and the home screen covers what it leaves

- **`useDocumentView`** ([`app.tsx`](../../../apps/web/src/app.tsx)) runs the document switch once, for the whole window. For the frame the browser captures, the chrome and the canvas both keep the state and the viewer they showed before, and both take the new ones inside the switch. The top bar reads a store of that state; the rail's tabs read that viewer. The engine lets the viewer go before its state says the document closed, so the viewer is held too.
- **`LeftRail`** ([`left-rail.tsx`](../../../packages/ui/src/shell/left-rail.tsx)): the docked rail leaves at once when its tabs go, as they do when the document closes, since the view switch moves the screen. Closed by the person, it still slides out at its width.
- **`.paper-open-scroll`** ([`reader.css`](../../../packages/ui/src/styles/reader.css)) paints the ground, so opening fades the home screen out over the document instead of showing the document through it.

## Tests

- [`feel.browser.test.tsx`](../../../packages/ui/test/browser/feel.browser.test.tsx), "leaves at once, with no exit, when its document closes": a docked rail whose tabs go is gone in the same render and is never marked leaving. It failed before the change: the rail was still on the page.

## In the reader

The reader from this change, in Chromium at 1600 × 1000 px with `fixtures/corpus/outline.pdf`, recorded and read frame by frame against `main`:

- Closing: the top bar, the rail and the canvas change in the same frame, and the home screen fades in at its place and stays there.
- Opening: the home screen stays whole on its own ground while the document's tab appears, then fades out over the document.

## Left for later

- On the frame a document closes, the rail's panel is empty for one frame under its tabs: the outline and the thumbnails read the engine's stores, which have already let the document go.
