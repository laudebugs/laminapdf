---
title: "Mark text and areas for redaction"
description: "Mark what must go from a PDF, review each mark, and preview how the page will look. Marking removes nothing yet."
version: "0.9.0"
url: "https://docs.laminapdf.com/help/redacting/"
---

# Mark text and areas for redaction

Mark what must go from a PDF, review each mark, and preview how the page will look. Marking removes nothing yet.

You can mark text and areas for redaction, review each mark and preview the result, but **Lamina PDF can't remove anything yet**. Applying the marks comes in a later release; until then, a marked file still holds everything you marked. Real redaction matters because a black box drawn over a name hides it only from the eye; anyone can still select the name under the box and copy it. Applying will remove the text, pictures and drawings under each accepted mark from the file itself. This page covers marking and reviewing in the web reader at [app.laminapdf.com](https://app.laminapdf.com).

## Start marking

Switch to **Edit** and choose **Redact** on its toolbar, or run **Redact…** from the command palette. Redact's toolbar takes the place of Edit's, and the **Review** tab opens in the side panel. The status bar reminds you that saving now keeps the marks only; nothing is removed until you apply them. When you are done, choose **Done** to go back to Edit.

## Mark text and areas

Each mark is one step you can undo. Three tools make one:

- **Mark text:** drag across the words you want to mark. If you selected text before choosing the tool, it marks that text at once.
- **Mark area:** drag a box over anything on the page, such as a photo, a signature or a block of text. With the keyboard, press **Enter** to start a box in the middle of the page and move it with the arrow keys (add **Shift** for bigger steps). Size it with **Alt** and the arrow keys, and press **Enter** again to mark it.
- **Mark for redaction:** select text in any mode and choose **Mark for redaction** on the toolbar beside the selection. Lamina PDF switches to Redact and marks it.

A mark is a red outline over a light red tint. The text under it stays readable, so you can still check what you marked. In Comment mode, a filled shape over text shows a warning that the text stays in the file. The warning's **Mark for redaction** button marks the shape's area for redaction and opens Redact.

## Review every mark

The Review tab lists every mark by page, with the words applying would take (whole words, even where a box covers only part of one), or **Area** when it covers no text. Each mark starts **to review**, shown with a dashed outline. Choose **Accept** to keep it for applying, and its outline turns solid. Choose **Reject** to leave it out: the mark stays, dashed and grey, and the list strikes it through. Press a pressed button again to send the mark back to review.

**Accept all** accepts every mark still to review, and **Next to review** takes you to the next one. With the keyboard, the arrow keys move through the list and **Enter** shows the mark on its page.

Choose a mark, on the page or in the list, to see it in the inspector. There you can set **Text shown in the box**, such as "Redacted", and the **Box colour**, black or white. **Delete mark** removes the mark itself.

Some marks carry a note in the list:

- **An area over text.** Applying draws each line of text under the area as a box of one fixed width, so the box can't show how long the hidden text was. When you choose the mark, the page shows those boxes inside the area.
- **A mark that touches a signature.** Applying it removes the signature's appearance.
- **A scanned page.** The text recognised in a scan may not line up with the picture of it, so check that the box covers both.
- **Text that can't be read.** A page whose fonts Lamina PDF can't read can't be previewed, and its marks say so: check them before you apply them.

## Preview the result

Turn on **Preview result** to see what applying the accepted marks will take. Each accepted mark becomes a solid box in its colour, and every other letter applying would remove is covered in white, such as the rest of a word the box only touches, because applying takes whole words. A comment or other annotation that meets an accepted mark is covered too, since applying removes it whole. Marks to review and rejected marks stay readable, because applying leaves them as they are.

The preview is close to the result, not the same. Applying draws each removed stretch of text as a box of one fixed width and moves the text after it to close the gap. The preview keeps each box as wide as the text and leaves the rest of the line where it is. It also covers removed letters in white, whatever the page's own background colour.

While the preview is on, you can't change the marks; choose **Mark text** or **Mark area**, or turn the preview off, to carry on. If a page can't be previewed, it is covered and says so: check its marks before you apply them.

## Save the marks

Saving keeps the marks in the file as standard PDF redaction marks, with their review state, so you can come back to them later. The file still holds everything under them until the marks are applied.

Redact isn't offered on a phone: the **More** menu says **Redact on a larger screen**.
