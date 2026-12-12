# Motion in Lamina PDF: explain the change, then get out of the way

This standard covers every change that moves something in the reader, the desktop app, the component library and the sites. Motion in Lamina has one job, to show a person what changed, and it must never slow them down, hide the page or hold their input. The rules below come from Round U7's [motion and states plan](../plans/motion-and-states.md) and from the animation standard of drumrolls, another of the owner's apps, adapted to Lamina's tokens and code. The [Paper design language](../design/paper/design-language.md#70-shared-states) gives each component's states; this guideline says how anything moves between them.

**MUST**/**SHOULD** are rules. *Recommendation* marks advice.

## 1. Motion explains a change, or it isn't there

Motion is for three things: where a person went (opening a document, switching modes), what changed state (a panel opening, a picture arriving) and that the app heard them (a press). Everything else stays still.

- **MUST:** animate only to explain navigation, show a change of state or acknowledge input.
- **MUST NOT:** animate what a person does many times a minute: typing, find next, zoom steps, the command palette, scrolling and page turns. These change at once.
- **MUST NOT:** move the page canvas. The page is for reading; it never slides, scales or cross-fades with the chrome, and a view switch leaves it out of the capture (§3). Two switches are the exceptions: the Reader toggle, which swaps what the canvas holds, and opening or closing a document that has a row on the Recent list, which grows out of the row and shrinks back into it.
- **MUST:** motion never gates focus, input, submission or dismissal. Focus moves when the new view is in the DOM, not when its animation ends; a leaving overlay is `inert` and takes no pointer from its first frame; a view transition lets clicks through to the live page.
- **MUST NOT:** start an action, or its announcement, from `animationend` or `transitionend`. A transition that never runs (reduced motion, a hidden tab, an older webview) must leave the same result.

## 2. Timing, easing and the properties that move

Every duration and easing comes from a token in `@laminapdf/tokens`, so the whole app speeds up or calms down in one place.

| Token | Value | Use |
| --- | --- | --- |
| `duration-state-in` / `duration-state-out` | 80 / 150 ms | Hover in and out, release, a picture fading in |
| `duration-enter-small` / `duration-exit-small` | 120 / 80 ms | Menus, popovers, tooltips, a mode's toolbar row |
| `duration-enter-panel` / `duration-exit-panel` | 200 / 150 ms | Dialogs, sheets, toasts, the inspector, the rail |
| `duration-view` | 250 ms | A view switch (§3); the ceiling for any one change |
| `duration-skeleton-delay` | 150 ms | How long a loading panel waits before its skeleton fades in |
| `motion-scale` / `motion-press-scale` | 0.97 / 0.96 | An overlay grows from, a pressed control shrinks to; 1 under reduced motion |
| `motion-travel` | 1 | Multiplies every slide; 0 under reduced motion |
| `ease-enter` / `ease-exit` / `ease-standard` | | Things appearing, leaving for good, and changing in place |

- **MUST:** a transition or a single animation runs 300 ms at most. Only a loop's period (the indeterminate progress bar) and a delay may be longer.
- **MUST:** move things with `transform` (`translate`, `scale`) and fade them with `opacity`. Colour, background, border and outline colour may change on a control's state.
- **MUST NOT:** transition or animate size or layout: width, height, `inline-size`, `block-size`, margin, padding, `inset` and its sides, `gap`, font size. A panel takes its size on its first frame and moves its contents inside it.
- **MUST:** name the properties a transition runs (`transition-property: opacity, translate`), never `all`.
- **MUST:** write durations and easings as tokens, never as `ms` or `cubic-bezier()` in place.
- **SHOULD:** enter with `ease-enter`, leave with `ease-exit` and more quickly, and change in place with `ease-standard`.

`packages/ui/test/motion-rules.test.ts` checks the last four rules in every stylesheet the apps and sites ship, and fails on a duration token over 300 ms used as a length.

## 3. View switches: whole views cross-fade, the page stays live

A view switch changes what a whole region shows. Lamina has four, each a kind that `switchView(update, kind)` in `@laminapdf/ui` runs inside a same-document view transition:

| Kind | When | What moves |
| --- | --- | --- |
| `open` | A document opens from the home screen | The home screen fades out in place over `duration-exit-panel`, uncovering the live document. A document with a row on the Recent list grows out of that row: the row's box moves and grows into the document's over `duration-view`, and the document fades in over it |
| `close` | The last document closes | The home screen fades in over `duration-view`. A document with a row on the Recent list shrinks back into that row over `duration-view`, as the row fades in over it |
| `mode` | Read, Comment, Fill & Sign, Edit or Organise is chosen | The mode's toolbar row cross-fades in place; the canvas is not captured, and the inspector opens and closes with its panel motion (§4) |
| `reader` | The Reader toggle | The canvas: the reading column rises 8 px as it fades in |

While a switch runs, the root carries `data-view-switch="<kind>"`, and `view-switch.css` gives the root `view-transition-name: none`. So the browser captures only the parts the kind names; the chrome and the page canvas keep drawing live under the transition, and `::view-transition` takes no pointer, so a click reaches the live page. Leaving the page canvas out of the capture also keeps a big document's switch as cheap as the same change without motion (§8); the one pair below adds a single picture.

- **MUST:** run a view switch through `switchView`, never `document.startViewTransition` directly. When a store makes the change (the engine opening a document), use `useViewSwitch(view, kindOf)`: it keeps the old view for the captured frame, then shows the new one inside the switch. The chrome isn't captured, so it keeps its old state for that frame too, as the web reader's `useDocumentView` does; otherwise the new chrome shows a frame early over the old view. (The desktop app doesn't yet: see [the bug record](../bugs/home-screen-jumps-on-close/resolution.md#left-for-later).)
- **MUST:** a new kind names only the parts it moves and adds its row to this table. The page canvas is named only by `reader`, whose switch changes what the canvas holds, and by `open` and `close` for a document with a Recent row (below).
- **MUST:** under reduced motion, where `document.startViewTransition` is missing, or while the page is hidden, the switch is a plain update. `switchView` checks all three; nothing else does.
- **SHOULD:** a part of a view that opens or closes (a panel, a menu) uses CSS transitions (§4), not a view switch. A view transition freezes the parts it captures, and a panel's own motion would play inside the frozen picture.

A document with a row on the Recent list grows out of that row as it opens and shrinks back into it as it closes. Its row is the entry with its fingerprint, however the document opened: from that row, from Open recent or from the file picker.

- **The parts.** The row carries `data-document-origin`, and the box that shows the document carries `data-document-view`. During `open` and `close` both take the name `paper-document`, so the browser pairs them. Only then is the document's box captured, at the cost of one picture of the window.
- **With no row,** nothing but the home screen is named, and the home screen only fades. A link never has a row. A file opened for the first time has none as it opens, but the list has it by the time the file closes, so it shrinks into its new row. A document closed under reader mode's column closes with the plain fade too, because the column hides its box.
- **Why it resizes.** The pair's picture changes size between the two boxes, which §2 otherwise forbids. That rule protects the page's layout, and here only a picture over the page resizes, so nothing on the page moves. This switch is also the one whose motion says something: where the document came from, and where it goes back to.

When a document opens from the home screen, the home screen stays (inert, `aria-busy`) until the document is open, so the canvas switches straight from one to the other rather than through an empty frame.

## 4. Controls and panels answer at once

- **Press feedback.** A button, icon button, toggle, tool toggle or swatch shrinks to `motion-press-scale` while it is pressed, at once like its pressed fill, and grows back with the release over `duration-state-in`. A disabled or pending control keeps its size. **MUST:** a new control that people press gets the same, through the shared state rules in `states.css`, not a rule of its own.
- **Hover** fades in over `duration-state-in` and out over `duration-state-out`, only on a pointer that hovers (`data-hovered`, or `:hover` inside `@media (hover: hover) and (pointer: fine)`).
- **Overlays** grow from `motion-scale` at their anchor and fade; dialogs, sheets and toasts take the panel durations (`overlay-motion.css`).
- **Panels** (the inspector, the docked rail) take their width on the first frame, so the page view resizes once. Their contents slide a short way from their own edge and fade in. Leaving, they keep their width and last content while they slide back and fade, marked `data-exiting` and `inert`, then give the width back at once (`Presence`). The rail's slide is 16 px rather than its width, so it is on screen, and can be clicked, from its first frame. One exception: when its tabs go, as they do when its document closes, the docked rail leaves at once. The `close` switch captures the home screen in that frame (§3), and a rail still holding its width would hold that capture off centre.
- **MUST:** every element that animates in animates out, and an exit never blocks: use `Presence` or React Aria's `data-exiting`, both of which make the leaving element `inert`.

## 5. Loading: skeletons stand still, and say so once

A panel that reads before it can show anything shows skeletons in the shape of what it will show, the way the outline, the Comments panel and the Recent list do.

- **MUST:** build a loading panel from `Skeleton` blocks inside `Skeletons`, which is `aria-hidden` and `aria-busy`, laid out as the loaded content is (its rows, its gaps, its padding).
- **MUST:** give the panel one `LoadingStatus`, outside `Skeletons`, mounted for as long as the panel is, loading or loaded. A screen reader speaks a change to a live region that already exists, so `LoadingStatus` mounts empty, says "Loading the outline" while the panel loads, and empties when it is done.
- **MUST NOT:** shimmer, pulse or loop a skeleton. `Skeletons` only fades in, after `duration-skeleton-delay`, so a quick read never flashes one.
- **MUST:** a failed read ends the loading state (the panel shows its empty or error state), never a skeleton for ever.

Pages and thumbnails keep their own placeholders: the paper of the page, at its size, which the picture fades into over `duration-state-out`. The Pages tab needs no skeleton or status, since its thumbnails are usable buttons from the start.

## 6. Reduced motion means nothing moves

Reduced motion comes from the system's `prefers-reduced-motion` or from Settings › Reduce motion, which sets `data-motion="reduce"` on the root. The desktop sets the same attribute from the platform's own reading where WebKitGTK misses GNOME's setting ([GTK issue 5813](https://gitlab.gnome.org/GNOME/gtk/-/issues/5813)).

- Under reduced motion `motion-travel` is 0 and both scales are 1, so slides and presses stop and fades stay. View switches don't run at all (§3).
- **MUST:** read the tokens rather than the media query, so the setting and the system's preference act alike. Script that animates (the Web Animations API, as the document tabs use) reads the same tokens from computed style. The one exception is `switchView`, which decides whether a view transition runs at all, before any token applies: it checks the system's preference and `data-motion` both.
- **MUST:** feedback stays under reduced motion: a state still changes, at once or by a fade.

## 7. The desktop's webviews

The desktop reader draws in each system's own webview. CSS transitions and the Web Animations API work in all of them. Same-document view transitions don't, so each switch either cross-fades or takes the plain update; nothing in the app or its tests waits for one.

| System | Webview | View switches (§3) | Source |
| --- | --- | --- | --- |
| Windows 10 and 11 | WebView2, the Evergreen runtime, which follows Microsoft Edge (Chromium) | Cross-fade: Chromium has had same-document view transitions since version 111 (2023) | [Chrome for Developers](https://developer.chrome.com/blog/view-transitions-in-2025) |
| macOS 15 and later | WKWebView, the system's WebKit (Safari 18 or later) | Cross-fade: Safari 18.0 added the View Transitions API | [WebKit Features in Safari 18.0](https://webkit.org/blog/15865/webkit-features-in-safari-18/) |
| macOS 13 and 14 | WKWebView, the system's WebKit | Plain update with the WebKit those systems shipped. *Unverified:* where Safari 18 is installed on them, its WebKit may serve WKWebView too and cross-fade | Safari 18 release notes |
| Linux, WebKitGTK 2.46 or later | WebKitGTK (`webkit2gtk-4.1`) | Cross-fade: 2.46 lists CSS View Transitions among its new features. *Unverified:* that Tauri's webview settings leave it on | [WebKitGTK 2.46](https://webkitgtk.org/2024/10/04/webkitgtk-2.46.html), [2.48](https://webkitgtk.org/2025/04/08/webkitgtk-2.48.html) |
| Linux, older WebKitGTK | WebKitGTK | Plain update | |

The full lane's desktop e2e jobs run on Ubuntu 22.04 (the oldest Linux the app supports), macOS and Windows. The Ubuntu runner's WebKitGTK version is *unverified*; the suite passes either way, since it waits on what the app shows, never on an animation. WebKitGTK composites slowest of the three: if a switch drops frames there, take the plain update on that webview through a capability flag (ADR 0010), not a platform check.

## 8. Checking a change

- `packages/ui/test/motion-rules.test.ts`: tokens only, no `all`, no layout in a transition or keyframe, no duration token over 300 ms, `:hover` only inside the hover guard.
- Browser tests in Chromium, Firefox and WebKit (`packages/ui`, `pnpm exec vitest run -c vitest.browser.config.ts <file>`): each switch's kind, the plain update under both reduced-motion settings and without the API, focus after a switch, clicks through a running switch, press feedback, a panel's exit read as it starts (never after an awaited key), and one status per loading panel.
- The viewer's perf harness over the built reader: `pnpm --filter @laminapdf/viewer perf -- --browsers chromium --only transitions` opens the 1,000-page file and the 300 full-page pictures, switches modes, closes and opens the sidebar and closes the document, with motion and with reduced motion, and prints each switch's frames. A switch with motion should drop no more frames than the plain update.
- **MUST:** try every change by hand in the built app, with the system's reduced motion on and off, in light and dark, and with DevTools' animation slowdown to watch each frame.
