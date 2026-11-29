# `pdfa-field-actions`

- Type: error
- Kind: `usage` (the caller misused the API)

## What happened

A push button was given a form action that a file claiming PDF/A forbids, so nothing was changed.

## Why

PDF/A-2 and PDF/A-3 forbid some actions by type (ISO 19005-2 §6.6.1): Launch, Sound, Movie, ResetForm, ImportData, Hide, SetOCGState, Rendition, Trans, GoTo3DView and JavaScript. SubmitForm is not among them. A ResetForm button would make the file fail PDF/A validation.

## How to fix

Leave the ResetForm action off, or add the button to a copy of the file that doesn't claim PDF/A. A SubmitForm button is allowed.

## Example

A `CreateField` for a push button with a ResetForm action, applied to a file whose XMP metadata has `pdfaid:part` 2, fails with `pdfa-field-actions`.

## Data fields

None.
