# The open-fonts e2e failed, and a late selection could drop typed text

[Resolution](resolution.md).

## What we saw

`open-fonts.e2e.test.ts` failed now and then in WebKit (#1107, #1111), and once in Firefox. The nightly of 2026-12-21 (run 50781573667) failed with it: on the first try the inspector never showed "Get Noto Sans", and on the retry it showed no "Edit text" button.

## How to reproduce

Run the file in WebKit on a Mac 30 times with `--retry 0`: about 1 run in 6 fails, in one of several places. Dumping the page at the failure showed the text box open for line 2 rather than line 1, or the inspector titled "Text block".

## Cause

1. **The test's aim.** It double-clicked computed coordinates again and again until the inspector's heading showed, while the first double-click was still reading the page. The inspector opening narrows the page, so a later double-click could land on the line below, or between lines.
2. **A fault in the app, found on the way.** A press on a page not yet read starts a read and selects what was under the press once it answers. A double-click's own read can answer first: it picks the line and starts typing. The press's read then selects the text block, which drops the line and what was typed. The same late answer also overrode a newer click or tool choice.
