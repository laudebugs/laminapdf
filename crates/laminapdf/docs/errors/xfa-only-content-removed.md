---
title: "xfa-only-content-removed"
version: "0.9.0"
url: "https://docs.laminapdf.com/reference/codes/xfa-only-content-removed/"
---

# xfa-only-content-removed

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
