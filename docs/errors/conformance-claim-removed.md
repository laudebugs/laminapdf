# `conformance-claim-removed`

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

A sanitise, or `stripMetadata`, removed the XMP metadata, which held the file's PDF/A or PDF/UA claim. The saved file no longer says it conforms.

## Why

PDF/A and PDF/UA put their claim in the XMP metadata, and the metadata category removes all of it.

## How to fix

Leave metadata out of the sanitise if the file must keep its claim, or treat the saved file as an ordinary PDF.

## Example

Sanitising a PDF/A-2b file with `stripMetadata`.

## Data fields

- `pdfa`: the PDF/A part claimed, when there was one.
- `pdfua`: the PDF/UA part claimed, when there was one.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and their report
