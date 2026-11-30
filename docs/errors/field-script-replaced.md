# `field-script-replaced`

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

A `SetFieldBehaviour` op replaced a script that wasn't one of Acrobat's helper calls. The field's format, keystroke, validation or calculation trigger held other JavaScript, and the op wrote the helper call it was given in its place. The change was made.

## Why

A trigger holds one script. Lamina PDF never runs scripts, but it does the work of the helper calls natively, so a field whose script isn't one of them gets none of that work. Writing a helper call over such a script is the only way to give the trigger a behaviour Lamina PDF handles, and the script it replaces is lost to the document.

## How to fix

Nothing, if the helper call is what you meant. To keep the script, undo the change and leave that trigger out of the op.

## Example

A field whose format script is `event.value = "x";`, given a number format by `SetFieldBehaviour`, lists `field-script-replaced` with the field's name and the trigger `F`.

## Data fields

- `scripts`: each replaced script's `field`, the fully qualified name, and its `trigger`, the `/AA` key (`K`, `F`, `V` or `C`).

## For contributors

The decisions and todos behind this code:

- [E9g](../todos/ongoing/E9g-behaviour-and-order-ops.md): write field behaviours, calculation and tab order
- [E9 plan §2.3](../plans/editor/e9-form-authoring.md#23-behaviour-calculation-order-and-tab-order): behaviours
- [ADR 0021](../decisions/0021-pdf-javascript-policy.md): the policy on scripts
