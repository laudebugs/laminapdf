---
title: "pdfa-field-actions"
version: "0.9.0"
url: "https://docs.laminapdf.com/reference/codes/pdfa-field-actions/"
---

# pdfa-field-actions

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A push button was given a form action, or a field was given a format, validation or calculation script, that a file claiming PDF/A forbids, so nothing was changed.

## Why

PDF/A-2 and PDF/A-3 forbid some actions by type (ISO 19005-2 §6.6.1): Launch, Sound, Movie, ResetForm, ImportData, Hide, SetOCGState, Rendition, Trans, GoTo3DView and JavaScript. SubmitForm is not among them. A ResetForm button would make the file fail PDF/A validation. So would a field's `/AA` with a JavaScript action, which is how Acrobat's format, validation and calculation helpers are written (§6.4.1 and §6.6.1).

## How to fix

Leave the ResetForm action off, or add the button to a copy of the file that doesn't claim PDF/A. A SubmitForm button is allowed. Clearing a behaviour from such a file works.

## Example

A `CreateField` for a push button with a ResetForm action, applied to a file whose XMP metadata has `pdfaid:part` 2, fails with `pdfa-field-actions`; so does a `SetFieldBehaviour` that sets a number format on a text field of that file.

## Data fields

None.
