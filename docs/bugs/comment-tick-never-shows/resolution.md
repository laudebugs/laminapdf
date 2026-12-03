# Resolution: a row's checkbox is the shared Checkbox

Each row now uses the shared [`Checkbox`](../../../packages/ui/src/components/choice.tsx), which takes a class of its own and needs no visible label when `aria-label` names it. The panel no longer draws a second copy of the box that could drift, and a row shows the same ticked, hover, focus and unticked states as every other checkbox.

## Tests

- [`interchange.e2e.test.ts`](../../../apps/web/e2e/interchange.e2e.test.ts): on `flatten.pdf`, a row's mark is not visible until the row is ticked, and the ticked box's fill differs from an unticked one's.

## Left for later

Nothing: the panel's rows were the only hand-drawn copy of the box in `@laminapdf/ui` and the web reader.
