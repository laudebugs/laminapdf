# The home screen jumped sideways after a document closed, and opening showed the pages through it

In the web reader, the owner recorded opening a document from the home screen's Recent list and closing it again (staging, Chrome, 2026-12-11), and saw the screen flicker at each switch.

## What the user saw

- **Closing:** for one frame the home screen's chrome showed over the document's page. The home screen then faded in about 110 px right of its place, half the rail's width, and jumped back to the middle as the fade ended.
- **Opening:** the document's tab and toolbar appeared, and the home screen's heading, drop zone and Recent list stood over the document's white pages and placeholder thumbnails while they faded out.

## Reproduce it

Open a PDF from the home screen with the left rail open, then close it with the × beside its name. Turn reduced motion off: under it, the switches are plain updates and the bug doesn't show.

## Cause

U9f ([#1101](https://github.com/laudebugs/laminapdf/pull/1101)) runs opening and closing a document as view transitions (`switchView` in [`view-switch.ts`](../../../packages/ui/src/view-switch.ts)). The page canvas holds its old view for the frame the browser captures (`useViewSwitch`), then takes the new one inside the transition. Only the home screen is captured; the rest of the window stays live.

1. **The chrome switched a frame early.** The web app switched only the canvas (`Canvas` in [`app.tsx`](../../../apps/web/src/app.tsx)). The chrome (the top bar, the mode toolbar and the left rail) followed the engine's state at once, so in the frame the browser captured, the new chrome stood over the old canvas.
2. **The rail held the home screen off centre.** Closing the document took the rail's tabs away, and the docked rail played its exit (`Presence`), keeping its width while it slid out. The browser captured the new home screen in that frame, centred in the canvas beside the leaving rail. The snapshot stayed there for the whole transition. The live screen re-centred under it once the rail went, so when the snapshot ended, the home screen jumped back to the middle.
3. **The home screen had no background.** `.paper-open-scroll` was transparent, so opening, whose switch captures only the home screen, showed the live document through the home screen's snapshot from the first frame.

Measured in Chromium (Playwright, 1600 × 1000 px, `fixtures/corpus/outline.pdf`, read every frame). The home screen's box starts where the rail ends; its centred content moves half as far:

| | Closing: chrome and canvas | Closing: the home screen's box, left edge | Opening: the home screen's background |
| --- | --- | --- | --- |
| Before | the home screen's chrome over the document for 1 frame | 220 px while the rail leaves, then 0 px once it goes | `rgba(0, 0, 0, 0)`, transparent |
| After | switch in the same frame | 0 px from its first frame | `--paper-ground`, opaque |
