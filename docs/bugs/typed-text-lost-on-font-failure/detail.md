# Typed text is lost when a font fails to download

Text typed into a box in Edit mode disappeared when the reader couldn't download a font the text needed. The reader closed the box before it fetched the font, and nothing put the text back ([issue #974](https://github.com/laudebugs/laminapdf/issues/974)). The fix is in [resolution.md](resolution.md).

## What the user saw

A person typed text that needed a bundled font, such as "Total ∑" in Helvetica, and pressed Done while offline. The box closed, no object appeared, and the text was gone. The only message came from the core's refusal of the op, which named a missing character and left out the failed download.

The failed download reached every action that plans fonts:

| Action | With the font's download failing |
| --- | --- |
| A new box, ended by Done, Escape, a press elsewhere or a tool change | the text was lost |
| An added box typed into again, or given a symbol from the picker | the changed text was lost |
| A font change on a selected added box | nothing changed, and nothing said so |
| A line of the page's own text that needed a substitute font | the line kept its text, but no message appeared, a second Escape didn't give it up, and leaving Edit mode didn't report the text |
| A font picked for lines of the page's own text | nothing changed, and nothing said so |

Page marks used the same font plan and already kept their dialog open with the reason.

## How to reproduce it

1. Open a PDF in the reader and choose Edit, then Add text.
2. Block the requests for `.ttf` and `.otf` files, or go offline before the service worker holds the font.
3. Drag a box, type `Total ∑` and press Done.

## The cause

`ContentController`'s `#endTyping` (`apps/web/src/content/controller.ts`) cleared the typing state first and fetched the fonts second. A failed fetch was caught and replaced by a plan holding the chosen font alone. The core refuses a character that font lacks, so the op failed after the only copy of the text had been dropped. A refusal of the op for any other reason lost the text the same way.

The other paths awaited `DocumentFonts.forText` or `DocumentFonts.name` with no handler: `changeText`, Edit text's `planText` (through its font chain) and `TextTool.setFont`.

The same code held a second fault. `#endTyping` recorded the box's new font before `#editText` compared the old look with the new one, so a change of font alone, made while typing into an added box, counted as no change and made no op.
