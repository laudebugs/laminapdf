# Resolution: the panel counts the comments on screen

In the web reader, the panel's totals and Filter counts now share Flatten's rule in [`threads.ts`](../../../packages/comment/src/threads.ts). The UI package, which can't import from the app, counts the rows shown by each row's `hidden` flag. The heading's total and open counts, both numbers of "n of m shown" and the Filter menu's counts leave hidden comments out. On the C04 filter board, the status counts and the author counts each add up to the heading's 14.

The list still shows every thread, as C04 asks ("See every comment in the file as threads"). So `CommentsPanel` takes the number of hidden threads too (`hiddenCount`): a file whose comments are all hidden lists them rather than saying "No comments yet".

## Tests

- [`threads.test.ts`](../../../packages/comment/test/threads.test.ts): the filter counts leave a hidden thread out, keep its author on offer and keep it in the list.
- [`comments-panel.test.ts`](../../../packages/ui/test/comments-panel.test.ts): the panel leaves hidden rows out of how many are shown, and lists a file's comments when all are hidden.
- [`interchange.e2e.test.ts`](../../../apps/web/e2e/interchange.e2e.test.ts): on `flatten.pdf`, the panel's heading counts what Flatten counts, and the list holds the hidden comments too.

## Settled afterwards

The first fix left three questions open, which the owner decided on 2026-12-03 ([#983](https://github.com/laudebugs/laminapdf/issues/983)):

- Each hidden row now carries a **Hidden** badge.
- **Select all shown** ticks only the comments the counts include. On `flatten.pdf` filtered to Open, the header reads "8 of 8 shown" and the footer offers "Delete 8…", not "Delete 11…".
- The Comment toolbar's "n comments on this page" leaves hidden comments out: page 1 of `flatten.pdf` reads 8, not 11. [`count.ts`](../../../packages/comment/src/count.ts) reads the page's threads (`commentThreads` with `pages`), since only a thread says whether its comment is hidden. Their tests are in [`count.test.ts`](../../../packages/comment/test/count.test.ts), `threads.test.ts`, `comments-panel.test.ts` and `interchange.e2e.test.ts`.

## Left for later

- A filter that matches only hidden comments reads "0 of n shown" above their rows.
- The toolbar still counts the replies and review statuses of comments that show on screen.
- The toolbar's read of a page's threads walks every page's annotations, since the library groups threads over the whole document. In Node it took about 25 ms per page change on a generated file of 1,000 pages and 5,000 notes. A hidden flag on `pageAnnotations`' records would spare the walk.
- Beside that read, the panel's first read of a document's threads is slower when Comments is clicked as Comment mode opens: over 12 opens of `review.pdf` in WebKit it took 0.4 to 1.5 s, against 0.4 to 0.9 s before.
