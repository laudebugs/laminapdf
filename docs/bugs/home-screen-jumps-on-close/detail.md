# The home screen jumped sideways after a document closed, and opening showed the pages through it

In the web reader, the owner recorded opening a document from the home screen's Recent list and closing it again (staging, Chrome, 2026-12-11), and saw the screen flicker at each switch.

## What the user saw

- **Closing:** for one frame the top bar had already become the home screen's while the document's page still showed. The home screen then faded in about 120 px (CSS) right of its place, and jumped back to the middle as the fade ended.
- **Opening:** the document's tab and toolbar appeared, and the home screen's heading, drop zone and Recent list stood over the document's white pages and placeholder thumbnails while they faded out.

## Reproduce it

Open a PDF from the home screen with the left rail open, then close it with the × beside its name. Motion must not be reduced: the switches run only as view transitions.

## Cause

U9f ([#1101](https://github.com/laudebugs/laminapdf/pull/1101)) runs opening and closing a document as view transitions (`switchView` in [`view-switch.ts`](../../../packages/ui/src/view-switch.ts)). The page canvas holds its old view for the frame the browser captures (`useViewSwitch`), then takes the new one inside the transition. Only the home screen is captured; the rest of the window stays live.

1. **The chrome switched a frame early.** The web app switched only the canvas (`Canvas` in [`app.tsx`](../../../apps/web/src/app.tsx)). The top bar, the mode toolbar and the left rail followed the engine's state at once, so the frame before the capture showed the new chrome over the old canvas.
2. **The rail held the home screen off centre.** Closing the document took the rail's tabs away, and the docked rail played its exit (`Presence`), keeping its width while it slid out. The browser captured the new home screen in that frame, centred in the canvas beside the leaving rail. The snapshot stayed there for the whole transition while the live screen re-centred under it once the rail went, so the end of the transition showed the jump.
3. **The home screen had no background.** `.paper-open-scroll` was transparent, so opening, whose switch captures only the home screen, showed the live document through the home screen's snapshot from the first frame.

Measured in Chromium (Playwright, 1600 × 1000 px, `fixtures/corpus/outline.pdf`, the home screen's left edge read every frame):

| | Closing: chrome and canvas | Closing: the home screen's left edge |
| --- | --- | --- |
| Before | the home chrome over the document's page for 1 frame | 220 px while the rail leaves, then 0 px when it goes, during the transition |
| After | switch in the same frame | 0 px from its first frame |
