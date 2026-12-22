# Resolution: the open-fonts e2e, and the late selection

[Diagnosis](detail.md).

## The fix

- A press that had to wait for a read now selects nothing if the person has done something else meanwhile, a double-click that picked a line included (`packages/content/src/controller.ts`).
- The test waits for the switch to Edit to settle, double-clicks the line once, and waits for that line's text box.

## How it was checked

- Two new tests in `packages/content/test/controller-reads.test.ts` answer the press's read late, after a double-click and after choosing a tool. The first failed before the fix, with the block selected and no typing.
- The WebKit e2e file, 30 runs without retries: none failed.

## Left for later

Other paths still act on a late answer without checking for newer input: a slow double-click, Edit text on a block, and stepping lines with `[` and `]`.
