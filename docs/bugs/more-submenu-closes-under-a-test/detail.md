# A submenu of More closed under the properties test

[Resolution](resolution.md).

## What we saw

The nightly on 2026-12-23 (run 51303944485) failed in Firefox: `properties.e2e.test.ts`, "adds an XMP property and changes another on the XMP tab", timed out clicking **Document properties…** in More › More file actions, on both tries. The first try's log shows the item unstable, then detached.

## Cause

More fills in as the reader's later code loads. An item that arrives above an open submenu moves it from under the pointer, which closes it ([#1097](https://github.com/laudebugs/laminapdf/issues/1097)). The test helper `fromMore` clicked once and then waited for an item whose submenu had closed. `fromProtect` already allowed for this; `fromMore` did not. We did not reproduce the failure on a Mac.
