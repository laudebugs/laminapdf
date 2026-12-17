# Resolution: Open recent shows while an entry reopens without the picker

The command no longer requires a capability. The web shell gives its handler only while the list holds an entry that reopens without the picker: a link in every browser, or a local file with a kept handle in Chromium. Chosen from the palette with no entry named, it opens the newest such entry. `newestReopenable` in [`recent-list.tsx`](../../../packages/ui/src/reader/recent-list.tsx) holds that rule, beside the one that marks a row "choose again". The desktop app, which keeps every file it can, is unchanged.

## Tests

- [`recent-reopen.test.ts`](../../../packages/ui/test/recent-reopen.test.ts): the palette's choice skips local entries without a handle, and finds nothing when every entry needs the picker.
- [`remote.e2e.test.ts`](../../../apps/web/e2e/remote.e2e.test.ts), "reopens a closed link from the palette's Open recent, in every browser": it fails on the old code in Firefox and WebKit.

## Left for later

Nothing.
