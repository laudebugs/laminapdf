# `hidden-content-kept`

- Type: warning
- Kind: `unsupported` (valid input that Lamina PDF can't handle yet)

## What happened

A sanitise left hidden content in place: layers that are turned off, content outside the page, and text drawn so no one sees it. The build that ran it doesn't edit what pages draw, so it didn't look for any.

## Why

Removing hidden content means editing pages' content and measuring their text, which only a build with content editing can do. The WebAssembly base module leaves content editing out to stay small; the default Rust build, the CLI, and the SDK with the extract or text module loaded include it.

## How to fix

Sanitise in a build that edits content: in the SDK, load the extract or text module (`init({ extract: true })`) before you open the document. Run `laminapdf reveal` on the saved file to see what hidden content it still holds.

## Example

A `sanitise` edit in the WebAssembly base module.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.3
- [E11d](../todos/done/E11d-sanitiser.md): the sanitiser ops and their report
- [E11h](../todos/done/E11h-strip-hidden-content.md): removing hidden content, which this warning now marks only in builds without content editing
