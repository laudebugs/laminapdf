# Resolution: menu items keep their height

`.paper-menu-item` has `flex-shrink: 0`, so a menu taller than the window keeps each item as tall as what it holds and scrolls instead.

## Tests

- [`overlays.browser.test.tsx`](../../../packages/ui/test/browser/overlays.browser.test.tsx), "keeps each item's full height…": in Chromium, Firefox and WebKit, a menu of 40 items, half of them disabled with a two-line reason, opens in a window too short for it. Each reason ends inside its item, and each item starts below the one before. It first checks that the menu is taller than the window, the case the fix is for. The test failed on all 20 disabled items before the change.

## In the reader

The reader built from this change, in Chromium, with an 800 by 640 px window and a file whose permissions forbid changes (`fixtures/encrypted/written/r6-owner-permissions.pdf`): the More menu scrolls, and each reason, such as Redact…'s four lines, sits under its own item without touching the next.

## Left for later

Nothing for this bug. U9a regroups the More menu, which will make it shorter.
