# Resolution: a submenu of More closed under the properties test

[Diagnosis](detail.md).

## The fix

`fromMore` in `apps/web/e2e/reader.ts` gives each click two seconds. When the item isn't there, it closes More and opens it again.

## How it was checked

The 14 e2e files that open More through these helpers pass in Firefox on a Mac.

## Left for later

The menu still moves under a person's pointer: that is [#1097](https://github.com/laudebugs/laminapdf/issues/1097), which stays open.
