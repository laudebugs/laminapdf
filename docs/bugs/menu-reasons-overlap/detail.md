# A disabled menu item's reason ran over the items below it

In the web reader, the owner opened the top bar's More menu on a protected file and saw grey text written over other items. The menu was taller than the window, and each disabled item's reason, such as "This file's permissions don't allow inserting, rotating or deleting pages.", spilled into the items under it.

## What the user saw

Undo and Redo read "There is nothing to undo." and "There is nothing to redo." over the next item's label. Lower down, the reasons of Redact…, Rotate page right and Rotate page left ran into one another and over Protect document… and Download a copy, so neither those labels nor the reasons could be read.

## Reproduce it

Open a file whose limits forbid changes, such as one saved by Protect with the limits ticked, in a window too short for the More menu. Open More.

## Cause

[#1079](https://github.com/laudebugs/laminapdf/pull/1079) let a menu taller than the window scroll. It made `.paper-menu` a flex column capped to the popover's height in [`popover.css`](../../../packages/ui/src/styles/popover.css). A flex item may shrink by default, so the browser shrank each item to its least height (`min-block-size`, one line) before scrolling the menu. A disabled item's reason, a second line in the item's grid, kept its height and overflowed into the next item. #1079's test had items of one line only, so it didn't see this.

Measured in Chromium, in an 800 px window, with a menu of 40 items, half of them disabled with a reason:

| | A disabled item's height | Its reason's bottom below the item | The menu's scroll height |
| --- | --- | --- | --- |
| Items may shrink (before) | 32 px | 26 px | 1,280 px |
| Items keep their height (after) | 58 px | 0 px | 1,799 px |

The item shrank to its one-line least height, while the reason it holds needed 58 px.
