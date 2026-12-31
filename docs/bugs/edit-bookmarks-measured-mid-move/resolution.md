# Resolution: the bookmarks test measured Edit bookmarks off centre

[Diagnosis](detail.md).

## The fix

The test polls the distance between the two middles until it is under 2 px. A button that stays off centre still fails.

## How it was checked

`bookmarks.e2e.test.ts` passes in Firefox on a Mac.
