# Resolution: the panel counts the comments on screen

In the web reader, the panel's totals and Filter counts now share Flatten's rule in [`threads.ts`](../../../apps/web/src/comment/threads.ts). The UI package, which can't import from the app, counts the rows shown by each row's `hidden` flag. The heading's total and open counts, both numbers of "n of m shown" and the Filter menu's counts leave hidden comments out. On the C04 filter board, the status counts and the author counts each add up to the heading's 14.

The list still shows every thread, as C04 asks ("See every comment in the file as threads"). So `CommentsPanel` takes the number of hidden threads too (`hiddenCount`): a file whose comments are all hidden lists them rather than saying "No comments yet".

## Tests

- [`threads.test.ts`](../../../apps/web/src/comment/threads.test.ts): the filter counts leave a hidden thread out, keep its author on offer and keep it in the list.
- [`comments-panel.test.ts`](../../../packages/ui/test/comments-panel.test.ts): the panel leaves hidden rows out of how many are shown, and lists a file's comments when all are hidden.
- [`interchange.e2e.test.ts`](../../../apps/web/e2e/interchange.e2e.test.ts): on `flatten.pdf`, the panel's heading counts what Flatten counts, and the list holds the hidden comments too.

## Left alone

- Rows carry no mark that says a comment is hidden; the design draws none.
- **Select all shown** ticks hidden rows too, so on `flatten.pdf` filtered to Open the header reads "8 of 8 shown" and the footer offers "Delete 11…".
- The Comment toolbar's "n comments on this page" still counts the page's annotations, hidden ones among them.
