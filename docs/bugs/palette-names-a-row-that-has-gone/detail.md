# The command palette named a row that had gone

[Resolution](resolution.md).

## What we saw

The full nightly on 2026-12-12 (run 49031758487) failed in `@laminapdf/sdk in Firefox (timings)`: the UI test "passes axe with a command's choices open" found `aria-valid-attr-value` on the palette's search input, on its first try and on its retry. The same test had failed once on #1129's Firefox job and passed on a rerun, so it was taken for a flake.

## How to reproduce

Open the palette, type "Mode", press Enter, and wait at least half a second. The input's `aria-activedescendant` then names `…-option-commands/view.theme`, a row of the command list, which the choices list has replaced. It names it until the arrow keys move. This happens in Chromium, Firefox and WebKit alike. A test that checks the input 600 ms after Enter fails every time in all three; the axe test failed only when its run happened to fall after the half second, which a busy CI runner made likely.

## Cause

React Aria's autocomplete waits 500 ms after typing before it names the active row, so a screen reader's announcement of the typed letter isn't cut off (`useAutocomplete`, `delayNextActiveDescendant`). The palette gives each step a new list, keyed by the command whose choices it shows, but kept the same autocomplete. Pressing Enter within the half second swapped the list while the old step's timer was still pending, and the timer then named a row of the list that had gone. Nothing cancels it: React Aria clears the timer only on its own focus events and when the input clears its focus.

A screen reader user meets the same thing: after choosing Mode, the input points to nothing until they press an arrow key.
