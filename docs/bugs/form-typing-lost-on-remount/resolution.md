# Resolution: a remount's refocus is the same visit, and a late refusal puts the text back

- The layer remembers the one control a remount took out while focused (`#awaitingRefocus`) until it focuses something again. That control's focus, blur and visit end are ignored meanwhile, so the visit goes on with what was typed. Go to field choosing another field while the page is away also ends the wait, so a later visit to the first field starts afresh; choosing the same field keeps the visit.
- `#refuse` puts the typed text back into every control of the field, so a control made anew while the answer was on its way shows it.

## Tests

- [`form-layer.browser.test.ts`](../../../packages/viewer/test/browser/form-layer.browser.test.ts), in Chromium, Firefox and WebKit: what is typed stays through a remount; a refusal arriving after a redraw puts the text back; a visit after Go to field moved on during a remount hands its answer over. Each fails without its fix.
- [`forms-behaviour.e2e.test.ts`](../../../apps/web/e2e/forms-behaviour.e2e.test.ts) passed 20 runs in a row in WebKit with `--retry 0` (it failed 14 in 20 before).

## Left for later

In WebKit and Firefox, a control taken out while focused gets no blur. If the person then goes to another field, the first field's visit never ends and what was typed in it is not handed over until they come back to it. That predates this fix.
