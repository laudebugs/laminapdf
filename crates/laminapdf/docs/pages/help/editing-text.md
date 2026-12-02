---
title: "Edit the text a page already has"
description: "Click a line of text in a PDF to retype it, delete it, or make it bold, italic or underlined, and see what happens when the file's font lacks a letter."
version: "0.8.0"
url: "https://docs.laminapdf.com/help/editing-text/"
---

# Edit the text a page already has

Click a line of text in a PDF to retype it, delete it, or make it bold, italic or underlined, and see what happens when the file's font lacks a letter.

In Edit mode, the **Edit text** tool changes the words a PDF already has, in place. This page covers the web reader at [app.laminapdf.com](https://app.laminapdf.com).

Nothing changes in your file until you save. Every edit is one step that Undo takes back. Saves add to the file, so the earlier wording stays inside it until you choose **Save as optimised**. To remove what text says for good, use Redact.

## One line at a time

Lamina PDF edits and styles a whole line of text, or a piece of a line that is set in one font and size. It can't change part of a line: a bold word inside a sentence is not possible yet. Pick the line, then change it.

## Retype a line

1. Choose **Edit** in the mode switcher, then **Edit text** in the toolbar. Dashed outlines show the lines you can edit.
2. Click a line. A box opens over it, set in the line's own look at the page's zoom, with the text selected.
3. Type. Press Enter, Escape or click away to make the change as one step, as **Done** in the inspector does. Tab saves the line and moves to the next one; Shift+Tab goes back. Past the last line, Tab leaves the text for the inspector, and Shift+Tab before the first line returns to the page, so the keys never trap you.
4. To give a change up, press **Revert text** in the inspector, then Escape. If text can't be saved, a second Escape gives it up.

With the Select tool, double-click a line, or choose **Edit text** in the inspector of a text block, to do the same. In the command palette, search for "edit text". With a line picked, Enter opens the box, and `[` and `]` step from line to line, so no pointer is needed.

**Revert text** in the inspector puts the line's original words back into the box.

## Delete a line

Pick a line and press Delete or Backspace, or use **Delete text** in the inspector. Shift-click picks more lines first. It is one step, named "Delete text".

## Bold, italic, underline, size, font, colour and alignment

The **Paragraph** inspector styles the picked lines. Each change is one step. The inspector can't read the colour, alignment or underline the file already has, so none of them looks pressed.

- **Bold** and **Italic** use the bold or italic face of the line's font. A font that has no such face refuses, and a message says so.
- **Underline** adds a line under the text. Lamina PDF draws it as a separate line and can't take it off, so Undo is the way back. Deleting or retyping underlined text leaves the line on the page, and a message says so; select the line to delete it.
- **Font** keeps the file's font until you choose another, which is added to the file as a subset.
- **Alignment** sets where the lines of the text block start.

## When the font lacks a letter

If you type a letter the file's font doesn't have, the inspector says so before anything is saved: it names the letters and the font that will draw them. The rest of the line stays in the file's own font. Press Enter again to accept. Clicking away shows the notice too, and keeps what you typed until you accept it. A letter that no font Lamina PDF has can draw is named too, and the line is not saved until you remove it or add a font file.

## Text that can't be edited in place

Some text can't be retyped: letters drawn as shapes (a Type 3 font), vertical or right-to-left text, text the file gives other words for, and more. The inspector says why in plain words, with the reason's name under it. **Select to move or delete** switches to Select with the text's block picked, so you can still move or delete it whole.
