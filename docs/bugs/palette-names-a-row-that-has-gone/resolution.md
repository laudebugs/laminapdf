# Resolution: the command palette named a row that had gone

[Diagnosis](detail.md).

## The fix

The palette now keys its autocomplete by the step, where before it keyed only the list (`packages/ui/src/overlays/palette.tsx`); the list remounts with it. Each step gets a new autocomplete, and unmounting the old one clears its pending timer. The input has `autoFocus`, so focus stays in it across the step. The query and the chip naming the command come from the palette's props, so nothing a person sees changes.

## How it was checked

- A new test, "names no row of the earlier list as active once a command's choices open", waits past React Aria's delay after Enter and checks that the input names no row, as the choices open with none. It failed in Chromium, Firefox and WebKit before the fix and passes after.
- The axe test waits past the same delay, so it fails on this bug every time instead of on some runs.
- The palette, command and reader browser tests pass in all three browsers.
- In the built reader, from the keyboard: after Enter on Mode, focus stays in the input with the Mode chip and no active row; ↓ picks Light; Backspace goes back to the command list with focus in the input.

## Left for later

The delayed timer is React Aria's. If a later release cancels it when the collection changes, the key on the autocomplete can go.
