---
title: "Comment on a PDF"
description: "Mark up text, add notes, text boxes, stamps and attached files, draw ink and shapes, review comments, and send, flatten or summarise them."
version: "0.9.0"
url: "https://docs.laminapdf.com/help/annotating/"
---

# Comment on a PDF

Mark up text, add notes, text boxes, stamps and attached files, draw ink and shapes, review comments, and send, flatten or summarise them.

The reader's Comment mode marks up a PDF the way you would a printout: highlight a sentence, leave a note in the margin, circle a figure. Each comment is stored in the PDF as an annotation, so other PDF readers show it too. This page covers the web reader at [app.laminapdf.com](https://app.laminapdf.com).

Nothing changes in your file until you save. Every comment you add, move or change is one step that Undo takes back.

## Start commenting

Open a PDF, then choose **Comment** in the mode switcher at the top of the window, beside Read and Organise. The Comment toolbar appears under the top bar. You can also run **Comment mode** from the command palette.

The first time you add a comment, the reader asks for your name. Each comment carries it, so others can tell who made it. The name stays on your device; you can change it later from the inspector.

## Choose a tool

The toolbar's tools, from left to right:

| Tool | Key | What it does |
| --- | --- | --- |
| Select | | Selects comments to move, resize or change |
| Highlight | H | Marks text with a see-through colour |
| Underline | U | Draws a line under text |
| Strike | | Draws a line through text |
| Caret | | Marks a place where text should be inserted |
| Note | | Places a note you can open to read |
| Text box | T | Types text on the page: a text box, a callout with a line to what it points at, or typewriter text with no border |
| Ink | P | Draws freehand |
| Shapes | | Draws a rectangle, ellipse, line, arrow, polygon (a closed shape of straight sides) or polyline (an open one) |
| Stamp | | Stamps the page: Approved, Draft and the other standard stamps, a stamp with your name and the time, or your own image |
| Attach file | | Attaches a file to a spot on the page |

A tool's key works while the page has the focus. To turn these keys off, with the reader's other single-key shortcuts, switch off **Single-key shortcuts** in Settings › Appearance and accessibility.

While a tool is active, the status bar says how to use it:

- **Highlight, Underline and Strike:** drag across text, or select text and press Enter.
- **Caret:** click between two letters.
- **Note:** click where the note goes, or press Enter to place one in the middle of the page.
- **Text box:** click where the box goes, or drag to set its width, then type. Enter places one in the middle of the page.
- **Shapes:** drag to draw, or press Enter to place one in the middle of the page. Hold Shift for squares, circles and 45° lines.
- **Polygon and polyline:** click each corner, then click the last one again or press Enter.
- **Ink:** drag to draw. Strokes made within a second of each other join one drawing.
- **Stamp:** pick a stamp, then click the page to place it, or press Enter to place it in the middle of the page.
- **Attach file:** click where the file goes, or press Enter to put it in the middle of the page, then choose the file.

Escape goes back to Select.

**Colour** and **Width** on the toolbar set how your next comment looks. Highlights, notes and fills come in yellow, green, blue or pink. Lines come in black, red, blue or green, from 0.5 to 8 points wide (a point is 1/72 inch).

## Type a text box or callout

**Text box** on the toolbar types on the page itself. The arrow beside it chooses what you type:

- **Text box:** the box grows downward as you type.
- **Callout:** press on the thing the callout points at and drag to where its box goes. A line with an arrow joins the two.
- **Typewriter text:** click where the text starts. It has no border or fill and never wraps, so it suits filling in a printed form.

Type, then press Escape or choose **Done editing** to finish. The box stays selected, and Escape again goes back to Select. A new box you leave empty is removed. Everything you type in one go is one step that Undo takes back.

While you type, Ctrl+B and Ctrl+I (⌘B and ⌘I on a Mac) make the selected words bold or italic, or the words you type next.

Drag the round handles at the box's sides to change its width. On a callout, drag the handles on the line to move its bend or its arrow. Tab also reaches each handle, and the arrow keys then move it.

To change a box's text later, double-click it with Select, or select it and press Enter.

The inspector shows the box's **Font** (Helvetica, Times or Courier), **Size**, **Bold** and **Italic**, **Alignment**, **Text and line colour**, **Fill**, **Border width** and, for a callout, **Line end**. The reader saves bold and italic as rich text, a styled copy of the box's words. A PDF reader that ignores rich text shows the words without bold or italic.

Helvetica, Times and Courier have no Arabic letters, so the reader sets Arabic in Noto Sans Arabic instead, and the inspector says *Some characters use a fallback font*. Other scripts these fonts lack, such as Greek or Chinese, can't be typed in a text box yet: the reader says so when the box can't be made.

A box made in another app may have styles the reader can't keep, such as one word in another colour. The inspector warns about these, and changing the box rewrites its text without them.

## Stamp a page

**Stamp** on the toolbar opens the stamps, in three tabs:

- **Standard:** Approved, Not approved, Reviewed, Draft, Final, Confidential, For comment and Void, each in its colour.
- **Dynamic:** Approved, Reviewed, Received and Not approved, with your name and the time under the title. The name is the one your comments carry; set it with **Change your name…** in the inspector. The name and time are written into the stamp when you place it, and they don't change later.
- **Custom:** your own stamps. **Add image…** adds a PNG or JPEG image, such as a company seal. **Rename** and **Remove** change or delete one. Custom stamps are kept in this browser on this device only. An image of your signature is only an image: it doesn't sign the document.

Choose a stamp, then click where it goes; while you press, its outline shows where it will land. Each stamp is one step that Undo takes back.

## Attach a file

**Attach file** on the toolbar puts a file inside the PDF, under an icon on the page. Click where the icon goes, then choose the file. The PDF grows by about the file's size.

Select the icon to see the file in the inspector:

- **Save file as…** saves a copy of the file exactly as it was attached (**Download file** in browsers that download instead). The reader never opens an attached file itself: save it, then open it with an app you trust. Before saving a program, the reader asks you to confirm.
- **Replace…** puts another file in its place. The icon, its description and any replies stay as they were.
- **Description** is shown beside the file in other PDF readers.
- **Icon** is a paperclip, a push pin, a graph or a tag, and **Icon colour** is its colour.

## Play a sound comment

Some PDFs carry sound comments, recorded with another app. Select one, then choose **Play sound comment** in the inspector to hear it.

## Annotate on a phone or tablet

On a phone, tap **Annotate** in the bottom bar. The annotate bar takes its place: **Pen**, **Highlighter**, **Eraser**, **Note** and **Done**. Above it, choose the colour and how thick the line is. One finger draws, and two fingers scroll or zoom. A reminder says so the first few times you annotate. **Undo** in the top bar takes back the last stroke or change.

Tap a comment to open it in a sheet at the bottom of the screen, where you can change its note, reply and set its status. **Done** goes back to reading, and your changes stay unsaved until you download or save.

On a tablet, Comment shows its usual toolbar until you draw with a pen. Then the tool shelf replaces it: **Pen**, **Highlighter**, **Eraser**, **Lasso**, **Shapes**, **Text box** and **Note**, with the colours, the widths and **Draw with finger**.

- **A pen draws and a finger scrolls.** A hand resting on the screen while you write is ignored. Turn on **Draw with finger** to draw with a finger instead; two fingers still scroll.
- **Pressure** makes a pen's line thicker where you press harder, on pens that report it.
- **Strokes drawn within a second** of each other make one drawing, but **Undo** still takes back one stroke at a time.
- **Highlighter** highlights the words you drag across when you start on text, and draws a see-through line anywhere else.
- **Eraser** takes away every whole stroke you tap or drag across. When you erase a drawing's last stroke, the drawing is removed.
- **Lasso** selects the comments inside a loop you draw, to move, recolour or delete them.

## Change a comment in the inspector

With Select, click a comment to select it. Shift-click, or Ctrl-click (⌘-click on a Mac), adds a comment to the selection or takes it out. The inspector at the side of the window shows what you can change:

- **Colour** (**Line colour** for shapes and lines), **Fill** and **Opacity**
- **Width** and **Border**: solid, dashed or cloudy
- **Line start** and **Line end** for lines and arrows
- **Smoothing** for ink
- the **Note** text and the **Author**, where **Change your name…** changes the name your comments carry
- **Delete**, which removes the selected comments; Delete or Backspace on the keyboard does the same

If a comment was already in the file, a setting the reader can't read yet shows "As in the file". It stays that way until you change it. A comment the file locks can't be moved or changed, and the inspector says so.

## Review comments in one list

Press the Comments button, the list icon at the right end of the Comment toolbar, to list every comment in the file, page by page. Each comment shows who wrote it, when, the text it marks and its note. Press a comment's heading to go to it on the page. Select a comment on the page and its thread opens in the list.

- **Reply:** type in the open thread's reply field and press **Reply**, or press Ctrl+Enter (⌘+Return on a Mac). The reply is saved in the PDF, so other PDF apps show it under the comment too.
- **Set a status:** choose Accepted, Rejected, Cancelled or Done from **Status**, or tick **Mark as checked**. The list says who set each status.
- **Find comments:** search the notes, replies, marked text and authors, or use **Filter** to show only some statuses, authors or types of comment. The heading says how many are shown.
- **Hidden comments:** a file can hold comments that don't show on screen. The list marks each one **Hidden**. The counts on the toolbar, in the list's heading and in the **Filter** menu leave hidden comments out. So does **Select all shown**, so tick a hidden comment yourself to include it in a bulk action. Export and the comment summary still include hidden comments.
- **Delete several at once:** tick the comments, or **Select all shown**, then press **Delete**. Each comment goes with its replies, and **Undo** brings them back until you save.

With a comment selected on the page, press Shift+F10 for its menu: Reply, Accepted, Rejected, Done, Show in Comments and Delete. To change the name your comments carry, open **Settings › Your name**.

## Send comments to others, and bring theirs back

The Comments list has a **More** menu (the three dots beside its title) with everything that moves comments in and out of the file. The same commands are in the command palette.

- **Export comments…:** writes your comments to a separate file, and your PDF doesn't change. Choose **XFDF** (for Acrobat and most PDF apps, with replies and status), **FDF** (an older format some apps still ask for) or **Markdown** (highlights and notes as text, for a notes app). Markdown shows a preview and has **Copy** as well as **Save as…**; choose what it includes: page headings, author and date, and replies. **Export highlights as Markdown** (⌥⌘E on a Mac) opens the dialog on Markdown, and **Copy highlights as Markdown** copies it straight away.

A Markdown page heading also names the page's section, taken from the file's bookmarks. To send only some comments, narrow the list with the search or **Filter**, then choose **Shown in the Comments panel** under **Comments**.
- **Import comments…:** choose an XFDF or FDF file a reviewer sent back, or drop one on the window. The dialog says how many new comments will be added and on which pages, how many are already in your file, and what it will skip (a sound comment, a reply whose comment isn't there). For comments already in your file, **Merge** keeps them and adds new replies and status, **Replace** uses the imported version, and **Add** keeps both.

A file made for a different PDF shows a warning, and a file that isn't valid XFDF or FDF names the line where reading stopped. The whole import is one step, and **Undo** takes it back.

## Flatten comments

**Flatten comments…** draws comments onto their pages as part of the page. They can't be edited or removed as comments afterwards, and every PDF app shows them the same way. Choose **All comments**, **On this page**, **Shown in the Comments panel** or **Selected**. Form fields and signature fields are never flattened, and a comment the reader can't draw, such as a sound, stays as it is. Hidden comments stay too: the counts leave them out, and the dialog says how many there are. **Undo** reverses the flattening until you save.

Saving normally adds to the file, so earlier versions inside it still hold the comments. To drop them, tick **Also remove the comments from the file's history**: the next save writes a whole new file.

On a file with an approval signature, the signature stays valid, but its details show that page content changed after signing. Removing the history writes a new file, which invalidates that signature, so the dialog asks you to confirm.

On a certified file, flattening isn't allowed in place: the button reads **Flatten in a copy…**, which leaves the signed original as it is. To flatten it in place anyway, tick **I understand the signature will no longer be valid**.

## Make a comment summary

**Comment summary…** makes a new PDF that lists every comment with its author, date, the text it marks, its note, its status and its replies. Choose to show each page beside its comments, with the comment numbers marked on it, or only the comments as a list; which comments; whether to include replies, status and pages without comments; and the paper size.

The summary opens as a new, unsaved document in a new browser tab, and your file doesn't change. **Print…** prints it through the browser instead. A page whose fonts the file doesn't embed is listed without its drawing, and the dialog names those pages once the summary is made. The summary's own words, such as "Page" and "Status", follow the language of the reader.

## Move and resize

Drag a selected comment to move it. Carets, ink, lines, shapes, polygons and polylines also resize: drag one of the eight handles round a single selected one. Hold Shift to keep its proportions.

From the keyboard:

- the arrow keys move the selection 1 point, and Shift with the arrows 10 points;
- Alt with the arrows resizes a shape or drawing from its bottom-right corner.

## A shape over text doesn't hide it

When a shape covers text, the reader warns: *This shape covers text, but the text stays in the file: anyone can still select and copy it.* A shape is drawn on top of the page, so the words under it are still there. To remove text for good, use redaction instead.

## Files that limit comments

Some files say who may change them, and a comment is a change:

- **A file certified to allow no changes, or only form filling:** its author signed it and limited what may change later. A banner under the toolbar warns: *Saving will invalidate the signature.* **Save a copy…** (**Download a copy** in browsers that can't save to a folder) keeps the original signed. If you save the file itself, the reader asks before it removes the signature.
- **A file whose usage rights don't allow comments:** the banner offers the same: save or download a copy to keep the rights.
- **An encrypted file:** the reader can't edit it yet, so the tools are turned off.

Once your comments are in, save the file, or save a copy to keep the original as it was.
