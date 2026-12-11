# The reader offered a new version on a first visit

On a first visit the reader could show "A new version of Lamina PDF is ready. Reload to use it", with nothing new to load. We found it from `comment.e2e.test.ts`'s polyline flake in WebKit ([#1095](https://github.com/laudebugs/laminapdf/issues/1095), about 1 run in 10): the toast sat over the bottom of the page, and all four of the polyline's clicks landed on it.

## What the user saw

A first visit to the reader showed the update toast, and the status bar's "Update ready". Reload reloaded into the same version.

## Reproduce it

Open the reader in a fresh browser profile. Whether the toast shows depends on how fast the service worker installs; the unit test below reproduces the order of events directly.

## Cause

[`updates.ts`](../../../apps/web/src/offline/updates.ts) tells a first install from an update by whether a version was already active. It read that from the registration `register()` returned. On a first visit the new worker can install and activate before `register()` answers. It is active then, so it was taken for an earlier version, and its claim of the page for another tab's update.
