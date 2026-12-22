# Resolution: the cursor test found no controls in Organise

[Diagnosis](detail.md).

## The fix

The test waits for the page's finite animations to end before it checks cursors, in every state it checks. The axe helper already waited this way; the wait is now one function, `settled`, in `apps/web/e2e/reader.ts`, used by both.

## How it was checked

A probe run before the fix saw 0 controls at the first pass, which is the failure. The cursor and accessibility e2e files pass in Chromium on a Mac, apart from the reduced-motion test noted below.

## Left for later

On a Mac, `a11y.e2e.test.ts` › "moves nothing in the chrome with motion reduced in Settings" fails with `paper-icon-button scale`, with or without this change. It passes on the Linux nightly.
