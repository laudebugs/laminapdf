# A ticked comment's row looked unticked

In the web reader's Comments panel, a row ticked for a bulk action showed an empty box. We found it while looking at screenshots for [#983](https://github.com/laudebugs/laminapdf/issues/983), whose hidden comments can be ticked only by hand.

## What the user saw

Ticking a row, or **Select all shown**, brought up the footer with its count and **Delete n…**, yet every row's box stayed empty. Nobody could tell which comments the footer would delete.

## Reproduce it

Open [`flatten.pdf`](../../../fixtures/annotations/flatten.pdf), choose Comment, press the Comments button and press **Select all shown**. The box above the list fills, the footer reads "8 selected", and no row shows a tick.

## Cause

[`comments-panel.tsx`](../../../packages/ui/src/comment/comments-panel.tsx) draws each row's checkbox itself, since the row's box has no visible label. It gave the drawing the `paper-checkbox-box` class but left `paper-checkbox` off the checkbox. [`choice.css`](../../../packages/ui/src/styles/choice.css) needs that class to fill a ticked box. The check mark, drawn in the colour for marks on the accent fill, therefore sat on a white box in both states. The browser tests counted the ticks through the footer and never looked at a row.
