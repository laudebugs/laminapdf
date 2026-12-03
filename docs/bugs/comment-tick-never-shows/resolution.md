# Resolution: the row's checkbox takes the shared checkbox styles

Each row's checkbox now carries `paper-choice paper-checkbox`, and its mark `paper-checkbox-check`, as the shared `Checkbox` does. A row therefore shows the same ticked, hover, focus and unticked states as every other checkbox.

## Tests

- [`interchange.e2e.test.ts`](../../../apps/web/e2e/interchange.e2e.test.ts): on `flatten.pdf`, a row's mark is not visible until the row is ticked, and the ticked box's fill differs from an unticked one's.
