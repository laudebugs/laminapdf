# Resolution: the WebKit CI job fails about one run in three

[Diagnosis](detail.md).

## The fixes

- **`@laminapdf/sdk`'s `Builder`** (`packages/sdk/src/builder.ts`) replaces a trapped instance before the handle records its generation, so a builder made as the first call after a trap works. A changeset records it.
- **D.14** (`apps/web/e2e/interchange.e2e.test.ts`) clicks the middle of page 2, clear of its own note, and scrolls that point into the viewer first if it sits far from the viewer's middle.
- **Comment mode** (`apps/web/e2e/comment.e2e.test.ts`) ends the polygon and the polyline with one double-click, both clicks in one Playwright action, as a person's are.
- **Reduced motion** (`apps/web/e2e/a11y.e2e.test.ts`) matches whole property names, so a colour that fades no longer counts as movement.
- **Polls**: `E2E_EXPECT` in `@laminapdf/test-utils/e2e-browser` sets `expect.poll`'s timeout to 30 s, as long as Playwright's own waits, in the reader's, the docs' and the website's e2e configs. A poll that meets its condition still returns at once.

The traps, the page crashes and the three open e2e tests are unchanged; [detail.md](detail.md) says what is known of each.

## How it was checked

- **The builder**: the new test in `packages/sdk/test/memory.test.ts` fails without the fix with CI's message ("the Builder belongs to a WebAssembly instance that reset() or a trap replaced") and passes with it. The SDK's 623 Node tests pass, and its browser tests pass three runs in a row in WebKit on Linux.
- **D.14**: a click on page 2's own note gives CI's `expected 1 to be 2`. The interchange suite passes in WebKit and Chromium.
- **The polygon**: the old two-click ending with a 600 ms wait between the clicks gives CI's `expected '8 unsaved changes' to be '9 unsaved changes'`. The comment suite passes in WebKit and Chromium.
- **The rest**: the a11y, bookmarks, forms-behaviour and touch-annotating suites pass in WebKit on Linux, and the a11y and bookmarks suites in Chromium.

None of this ran on macOS: WebKit on Linux is a different port from CI's.
