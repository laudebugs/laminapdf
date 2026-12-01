# `field-formatting-removed`

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

A sanitise, or `stripActiveContent`, removed form fields' format and keystroke scripts with the rest of the file's scripts. Those scripts turned what someone typed into `$1,234.50` or a date; without them the values stay as typed.

## Why

Every script goes when active content is removed, the harmless ones too: Lamina PDF can't tell a formatting helper from any other script once it is gone, and keeping some would let a script through.

## How to fix

Fill the fields with values already formatted before you share the file, or leave active content out of the sanitise if the form must keep formatting.

## Example

Sanitising a form whose `amount` field formats its value as a number.

## Data fields

- `fields`: the object numbers of the fields (or their widgets) that lost their formatting.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and their report
