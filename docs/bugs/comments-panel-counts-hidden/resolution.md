# Resolution: the panel counts the comments on screen

The panel and Flatten now share one rule, `onScreen` in [`threads.ts`](../../../apps/web/src/comment/threads.ts), so their counts follow one definition of a hidden comment. The heading's total and open counts, both numbers of "n of m shown" and the Filter menu's counts leave hidden comments out. On the C04 filter board, the status counts and the author counts each add up to the heading's 14.

The list still shows every thread, as C04 asks ("See every comment in the file as threads"). So `CommentsPanel` takes the number of hidden threads too: a file whose comments are all hidden lists them rather than saying "No comments yet".

## Tests

- [`threads.test.ts`](../../../apps/web/src/comment/threads.test.ts): the filter counts leave a hidden thread out, keep its author on offer and keep it in the list.
- [`interchange.e2e.test.ts`](../../../apps/web/e2e/interchange.e2e.test.ts): on `flatten.pdf`, the panel's heading counts what Flatten counts, and the list holds the hidden comments too.

## Left alone

- Rows carry no mark that says a comment is hidden; the design draws none.
- The Comment toolbar's "n comments on this page" still counts the page's annotations, hidden ones among them.
