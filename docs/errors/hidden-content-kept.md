# `hidden-content-kept`

- Type: warning
- Kind: `unsupported` (valid input that Lamina PDF can't handle yet)

## What happened

A sanitise left hidden content in place: layers that are turned off, content outside the page, and text drawn so no one sees it. It didn't look for any.

## Why

Removing hidden content means editing what pages draw. Removing most hidden content (off layers, off-page, low-contrast, tiny and covered text) comes in a later release; invisible text and unapplied redactions are kept.

## How to fix

Run `laminapdf reveal` on the saved file to see what hidden content it holds.

## Example

Any `sanitise` edit.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and their report
