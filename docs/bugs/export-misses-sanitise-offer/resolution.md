# Resolution: the offer is read while the dialog is open and Sanitise document… is there

`useOffer` reads the file in an effect that runs while the dialog is open and the reader can sanitise. It runs again when Sanitise document… arrives, and drops a read a later one replaced.

## Tests

- [`sanitise.e2e.test.ts`](../../../apps/web/e2e/sanitise.e2e.test.ts), "makes the offer when Sanitise document… loads after Export… was chosen": the editing code is held back until Export… is chosen. It fails on the old code in Chromium, Firefox and WebKit, and passes on the new.
- [`export.test.ts`](../../../apps/web/src/export.test.ts): the read happens only where the reader can sanitise.

## Left for later

Nothing.
