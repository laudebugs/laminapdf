# The WebKit CI job fails about one run in three

From 1 to 6 December 2026 the job "@laminapdf/sdk in WebKit" failed in 44 of its 150 finished runs, against 10 of 173 for Chromium and 34 of 160 for Firefox. Three more WebKit runs hit the job's 45-minute limit. A failure that a rerun clears teaches people to rerun, so the job stops guarding the reader. Most of the failures come from four test assumptions that hold on a fast machine and break on the macOS runner, and one from a bug in `@laminapdf/sdk`. The fixes are in [resolution.md](resolution.md).

## How the evidence was gathered

The 300 newest runs of `ci.yml` (main and pull requests, 1 to 6 December) were read through the REST API: each WebKit job's result, duration and log, and each job's "Flaky test" annotations, which name the tests that failed and then passed on their retry. The job runs on GitHub's `macos-15` (Arm64) runner. It runs the packages' browser tests (Vitest browser mode, Playwright's WebKit) and then the reader's e2e suite, `apps/web/e2e`, with one retry per test.

## What failed

| Test | Error in CI | Failed jobs (both tries) | Passed only on retry |
| --- | --- | --- | --- |
| interchange: flattens the comments on this page (D.14) | `expected 1 to be 2` after placing a note on page 2 | 7 | 14 |
| comment: makes each mark with the mouse | `expected '8 unsaved changes' to be '9 unsaved changes'` | 5 | 13 |
| a11y: moves nothing with motion reduced | `paper-toggle border-*-color` listed as movement | 1 | 8 |
| bookmarks I.05, docs runner Format, reading-position | `Matcher did not succeed in time` after 1 s | 3 | 5 or fewer each |
| sdk worker: the 21,000-page save; a stepped save; encrypted interchange | `wasm-trap` (`Unreachable`, `access to a null reference`, `Out of bounds memory access`), then `instance-reset` on the retry | 4 | 1 |
| forms-behaviour E.07 (two tests) | `.lamina-form-note-problem` never shown | 3 | 21 |
| touch-annotating: finger strokes on a phone | the last save's download never comes | 2 | 23 |
| sanitise: hidden-everything.pdf | axe `target-size` on "Show earlier versions" | 3 | 11 |
| viewer, sdk and render-hayro suites | "The webkit page crashed", `VITEST_BROWSER_CONNECTION_CLOSED` | 6 | none |

The other failed jobs were real failures, not flakes: a branch whose export and sanitise tests failed on every run (3 jobs), the reader's startup scripts over their size budget (3), WebKit missing after a Playwright upgrade (1), and four single failures.

Successful WebKit jobs took 25 to 45 minutes, most of them 34 to 40, against a 45-minute limit.

## The causes found

**A note placed on another note.** The D.14 test scrolled page 2 into view and clicked 100 px below the window's top. Page 2 of `review.pdf` is 300 pt square, drawn 1,368 px wide, with its own note at its top left. Where the scroll leaves the page decides what that click lands on. Clicking that note selects it instead of placing a second, and the test then counts one note where it expects two. Clicking on the note in WebKit on Linux gives CI's exact error. That the macOS runner's scroll puts the note at that spot is inferred: it would explain why the failure repeats on both tries there and never on Linux.

**A polygon closed by two separate clicks.** A second click on a polygon's last corner ends it only within 500 ms (`CLOSE_MS` in `packages/comment/src/tools.ts`). The test made that click as a second, separate `click()`. Each `click()` first reads two bounding boxes from the page, so on a loaded runner the two clicks land more than 500 ms apart. The polygon then gains a fourth corner and never finishes. With a 600 ms wait before the closing click, the test fails locally with CI's message.

**Colour read as movement.** The reduced-motion test flags any CSS transition whose property name contains `right`, `left`, `top` or `bottom`. `border-right-color` contains `right`, so a toggle's border fading while the test samples counted as movement. The design language allows colour to fade.

**Polls that wait one second.** Vitest's `expect.poll` gives up after 1 s unless told otherwise, and 361 of the e2e suites' 419 polls left that default. A poll waits on the app: a worker's answer, a render, a lazily loaded module such as Prettier. On the macOS runner WebKit took more than a second in three tests, on both tries.

**A builder made after a trap belonged to the old instance.** After a WebAssembly trap, `@laminapdf/sdk` replaces the trapped instance at the next call. `new Builder()` recorded the instance's generation before its first call did that replacement. The builder's raw object was made in the fresh instance, but the handle claimed the old one, so its first call threw `instance-reset`. The error's own advice is to "create a new builder", which failed. In CI the retry of every trapped test failed this way, so each trap failed the job. A Node test that traps and then builds reproduces it.

## What remains unexplained

**The traps themselves.** Four times, a tight loop on the page's main thread trapped, each in a different module and call: `wasmpagebuilder_finish` twice, `wasmpagebuilder_textBox` and `wasmdocument_save`. `allocationFailed()` was false, so the module had memory left. The same tests never trapped in the 300 Chromium and Firefox jobs, nor in three WebKit runs on Linux here. A trap message such as "access to a null reference" can't come from this Rust code. The hypothesis is a fault in JavaScriptCore on macOS, for example in its compiler tiers for hot WebAssembly loops; nothing here proves it.

**Page crashes.** Three of the six crashes came in the viewer's suite, which matches the open bug [`webkit-page-crash-opening-during-thumbnails`](../webkit-page-crash-opening-during-thumbnails/detail.md). The other three closed the page during the SDK's or render-hayro's tests, which run several files at once in one browser.

**Three e2e tests.** The forms-behaviour E.07 tests failed only when a price was entered before the refused date: the third E.07 test, which enters only the date, never failed. The touch test's last save sends no download after the note sheet closes. The sanitise test's axe check flags a 28 px button that passes on other runs. All three passed every time on Linux WebKit and Chromium here, so their causes are open.
