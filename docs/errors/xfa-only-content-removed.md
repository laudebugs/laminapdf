# `xfa-only-content-removed`

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

A sanitise, or `stripActiveContent`, removed the form's XFA part, and the form had no ordinary form fields to fall back on. Viewers that drew the XFA form now show what the PDF's pages hold, often a placeholder page asking the reader to wait.

## Why

XFA forms carry their own scripts, so active-content removal takes the whole XFA part. A static XFA form keeps its ordinary fields; a dynamic one has none.

## How to fix

Leave active content out of the sanitise to keep the form, or convert the form to an ordinary PDF form first.

## Example

Sanitising a dynamic XFA form, whose `/AcroForm /Fields` is empty.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and their report
