# The macOS desktop session scenario fails now and then: the second file never opens

[Resolution](resolution.md).

## What we saw

On macOS, `Desktop build and e2e` fails `session-save.e2e.ts` ("should be kept with both windows, their tabs, a page and a zoom, after Clear recent") with `page 1 wasn't drawn again` and no paint since the open: `{"pages":{"0":"sharp","1":"low"},"paints":[]}`. It failed twice (with its one retry) on the same run, passed on a rerun, and showed up on PRs and on `main` alike: #734, #763, #812 to #817, and `main` runs 46304395425, 46318770230 and 46331483606 (2026-11-29). The scenarios before it in the job pass. Issue #740 holds the list.

## How to reproduce

It doesn't reproduce on demand. The screenshot a failed run uploads shows the window with its one tab (`invoice_from_json.pdf`, the first file), so the second `openAndWait` never opened its file: the page states in the message are the first file's, not a slow draw of the second's.

## Cause

The scenario opens its first file with the Choose a file button, and its second with a synthetic ⌘O sent through WebDriver. A key press goes to the window that is key at that moment, and on a macOS runner that window isn't always the app's (or the press doesn't reach the web view). When it is lost, nothing in the app reports it and the scenario waits its 15 s for a draw that was never asked for.

This is the likeliest cause, not a proven one: the loss can't be made to happen locally, and the logs of a failed run hold nothing from the app for that moment.
