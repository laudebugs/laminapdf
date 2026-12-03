# The Comments panel counted hidden comments

[Issue #975](https://github.com/laudebugs/laminapdf/issues/975): the web reader's Comments panel counted comments that don't show on screen, although [C07](../../design/paper/comment-review.md#c07-flatten-and-comment-summary) draws the panel's count without them.

## What the user saw

On a file with hidden comments, the panel's heading and Flatten disagreed. The heading counted every thread, while **Flatten comments…** counted only those on screen and added "Not counted: n hidden comments, which stay as they are."

## Reproduce it

Open [`flatten.pdf`](../../../fixtures/annotations/flatten.pdf), choose Comment, press the Comments button and compare the heading with **More › Flatten comments…**. The file has 11 threads, 3 of them hidden: the heading counted 11, and Flatten counts 8.

## Cause

Each thread has carried a `hidden` field since the E5l follow-ups ([#959](https://github.com/laudebugs/laminapdf/pull/959)), but only Flatten read it. The panel took its heading's two counts and the Filter menu's counts from every thread.
