# Resolution: only a version registered before this page counts

`AppUpdates.start()` asks `getRegistration()` before it registers. Only a version active then, before this page registered, makes a later claim another tab's update.

## Tests

- [`updates.test.ts`](../../../apps/web/src/offline/updates.test.ts), "offers nothing when the first install has taken over by the time it registered": fails on the old code, passes on the new.
- [`comment.e2e.test.ts`](../../../apps/web/e2e/comment.e2e.test.ts)'s mouse test passed 30 runs in a row in WebKit with `--retry 0`.

## Left for later

Nothing.
