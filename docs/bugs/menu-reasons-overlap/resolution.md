# Resolution: menu items keep their height

`.paper-menu-item` has `flex-shrink: 0`, so a menu taller than the window keeps each item as tall as what it holds and scrolls instead.

## Tests

- [`overlays.browser.test.tsx`](../../../packages/ui/test/browser/overlays.browser.test.tsx), "keeps each item's full height…": in Chromium, Firefox and WebKit, a menu of 40 items, half of them disabled with a two-line reason, opens in a window too short for it. Each reason ends inside its item, and each item starts below the one before. The test failed on all 20 disabled items before the change.

## Left for later

Nothing for this bug. U9a regroups the More menu, which will make it shorter.
