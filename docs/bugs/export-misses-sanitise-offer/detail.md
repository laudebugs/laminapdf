# Export… made no offer to sanitise first when chosen right after opening a file

Export… offers "This file contains 1 attachment and 2 scripts. Sanitise first?" for a file that holds either. Chosen just after a file opened, it made no offer. We found it from `sanitise.e2e.test.ts`'s offer test, which failed 1 run in 20 with two browsers running at once.

## What the user saw

Opening a file with attachments or scripts and choosing More › Export… at once showed the Export dialog without the offer. Closing it and choosing Export… again showed the offer.

## Reproduce it

Open [`hidden-everything.pdf`](../../../fixtures/sanitise/hidden-everything.pdf) with the reader's later-loaded code held back (the e2e test does this with a network route on `later-*.js`), choose Export…, then let the code load. The dialog makes no offer.

## Cause

Sanitise document… comes with the editing code the reader loads once a document is open ([`later.ts`](../../../apps/web/src/later.ts)). [`export.tsx`](../../../apps/web/src/export.tsx) read what the file holds once, when Export… was chosen, and only where Sanitise document… was available. Chosen before that code loaded, it read nothing, and nothing read again when Sanitise document… arrived.
