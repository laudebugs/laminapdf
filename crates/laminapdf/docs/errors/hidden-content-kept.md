---
title: "hidden-content-kept"
version: "0.9.0"
url: "https://docs.laminapdf.com/reference/codes/hidden-content-kept/"
---

# hidden-content-kept

- Type: warning
- Kind: `unsupported` (valid input that Lamina PDF can't handle yet)

## What happened

A sanitise left hidden content in place: layers that are turned off, content outside the page, and text drawn so no one sees it. The build that ran it doesn't edit what pages draw, so it didn't look for any.

## Why

Removing hidden content means editing pages' content and measuring their text, which only a build with content editing can do. The WebAssembly base module leaves content editing out to stay small; the default Rust build and the SDK with the extract or text module loaded include it.

## How to fix

Sanitise in a build that edits content: in the SDK, load the extract or text module (`init({ extract: true })`) before you open the document. Run `laminapdf reveal` on the saved file to see what hidden content it still holds.

## Example

A `sanitise` edit in the WebAssembly base module.

## Data fields

None.
