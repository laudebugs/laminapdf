---
title: "redaction-marks-kept"
version: "0.9.0"
url: "https://docs.laminapdf.com/reference/codes/redaction-marks-kept/"
---

# redaction-marks-kept

- Type: warning
- Kind: `usage` (the caller misused the API)

## What happened

A sanitise, or `stripAnnotations`, kept redaction marks that were drawn but never applied. The text and images under them are still in the file.

## Why

Removing a mark would hide nothing: what it covers stays either way. Keeping it keeps the only sign that a redaction never happened.

## How to fix

Apply the redactions first, so what they cover is removed, then sanitise.

## Example

Sanitising a file with a Redact annotation that was never applied.

## Data fields

- `annotations`: the object numbers of the redaction marks.
