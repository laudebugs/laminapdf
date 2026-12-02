---
title: "Fill in a PDF form"
description: "Type answers, tick boxes and choose options in a PDF form's fields, move between them with Tab, and save the filled form."
version: "0.8.0"
url: "https://docs.laminapdf.com/help/filling-forms/"
---

# Fill in a PDF form

Type answers, tick boxes and choose options in a PDF form's fields, move between them with Tab, and save the filled form.

The reader's Fill & Sign mode fills in a PDF form in place: you type into each field on the page, and the saved file holds your answers, so other PDF readers show them too. This page covers the web reader at [app.laminapdf.com](https://app.laminapdf.com).

Nothing changes in your file until you save. Each answer you give is one step, so Undo takes back a whole answer, not one letter at a time.

## Start filling

Open a PDF form, then choose **Fill & Sign** in the mode switcher at the top of the window, beside Read, Comment and Organise. You can also run **Fill & Sign mode** from the command palette, or select **Interactive form** in the status bar, which says how many fields the form has.

Each field gets a box you can type in, tick or choose from. **Highlight fields** in the toolbar tints every field, so you can tell where they are; it is on when you start.

## Fill each kind of field

- **Text fields:** type your answer. In a field that takes several lines, Enter starts a new line; in a one-line field, it moves to the next field.
- **Check boxes:** click the box, or press Space while it has the focus.
- **Radio buttons:** click the option you want. The arrow keys move between the options of one group.
- **Lists and drop-downs:** choose an option. Some drop-downs also let you type an answer of your own, and some lists let you pick several options with Ctrl (⌘ on a Mac).

To put a picture of your signature on a form, see [Add a signature image](../../pages/help/signature-images.md). Push buttons, signature fields and forms that check or calculate what you type come in later updates.

## Fill a form without fields

Many scanned or printed forms have no fillable fields. In **Fill & Sign**, use **Text**, **Check** or **Date** in the toolbar (or from the command palette) to place borderless answers anywhere on the page:

- **Text:** click where you want to write, type your answer, and press Escape or click away.
- **Check:** click where you want a check mark.
- **Date:** click to place today's date in your browser's date format.

Press Escape to put the current tool down. Each answer you place counts as one undo step, and saving writes it into the PDF so other readers show it too.

## Move through the form

Tab moves to the next field and Shift Tab to the one before, in the order the form sets. When the next field is on another page, the reader turns to it. **Next** and **Previous** in the toolbar do the same. From the last field, Tab leaves the form, so the keyboard can always reach the rest of the reader.

The **Fields** tab in the sidebar lists every field in that order, page by page, and says whether each is filled. Select a field there to go to it. **Focus next required field**, in the command palette, finds the next field the form needs that is still empty.

## Required and read-only fields

A field the form needs an answer for has a red edge, and the toolbar counts them: "2 of 5 required fields filled". A read-only field shows its value but takes no typing.

## Signed and certified forms

A signature can lock some of a form's fields. A locked field has a dashed edge, and the Fields tab names the signature that locks it. If you try to change it, the reader asks first, because changing it means that signature will no longer be valid. Choose **Apply anyway** to change it, or **Cancel** to keep the field as it is; Undo takes a change back until you save.

A form certified so that nothing may change shows a banner as you start filling. Before your first answer is kept, the reader asks; **Download a copy** keeps the certified file as it is.

A form certified for filling, or signed by someone else, takes your answers: saving adds them after the signature, and the signature stays valid.

## Move answers in and out

**Form data** in the toolbar opens a menu for answers as a file. Import accepts JSON, XFDF and FDF, and the answers stay on your device.

- **Import form data…** fills the fields whose names match the file's, as one undo step, and says how many it filled. Names the form doesn't have, and fields a signature locks, are left out and listed in the Fields tab. A file that isn't form data imports nothing and says why.
- **Export form data…** saves the answers as a separate file, in JSON, XFDF or FDF, for every field or only the filled ones. The PDF doesn't change, and signature fields are never exported. FDF always lists every field.
- **Reset form…** gives every field back its default answer, or empties it. Fields a signature locks stay as they are. Undo takes it back.
- **Flatten form…** draws each answer onto its page and removes the fields, so the answers can't change. Signature fields stay, so the form can still be signed. Nothing is written until you save, and Undo works until you close the file. On a certified file, the dialog warns that the certification will no longer be valid and asks for **Flatten anyway**.

## XFA forms

Some forms are XFA forms, an older Adobe format that only Adobe's apps lay out. The reader says so under the Fill & Sign toolbar.

A form that needs Adobe Acrobat or Adobe Reader has placeholder pages, often a message asking you to wait, and nothing to fill here. The Fields tab says so too. Open the file in Adobe Acrobat Reader, or ask the sender for a standard PDF form.

A form that also has an XFA version has real pages and ordinary fields. Fill it as usual. Adobe's apps show the XFA version's answers, not the fields', so your first change also removes the XFA version, in the same undo step, and the notice says so. **Undo** brings it back.

A signed file keeps its XFA version, because removing it would change the file after the signature. The notice warns that Adobe's apps may show the old answers. Some forms keep their answers only in the XFA version; their fields look empty once it is removed.

## Dates, amounts and totals

Some fields format what you type. A date, an amount, a percentage or a phone number is written the way the form asks when you leave the field, and it shows its plain value again while you edit it. Fields that take numbers refuse letters as you type.

If an entry isn't one the field takes, a message under the field says what to enter instead, and the field shows a red edge. The form keeps the last valid answer, never the refused text. Press Escape to put that answer back. Saving or closing the file asks first, because refused text is never saved. **Focus next invalid field** in the command palette walks the fields that need attention.

A total that the form works out has a Σ, a dashed edge and a caption naming the fields it adds. It follows its inputs, and one undo takes back both the change and the total.

## Scripts in forms

Lamina PDF never runs a form's scripts. It recognises Acrobat's own helpers for formats, ranges and totals, and does that work itself. When a form has other scripts, a notice names the fields to check by hand. **Details** lists every script and whether it was handled. A script that checks a rule Lamina PDF doesn't know can't refuse an entry, so look over those fields yourself.

## Buttons

A form can have buttons. Press one in Fill & Sign and the reader does what the form asks, if it is safe: go to a page, give some fields their starting answers, or hide and show fields. Undo takes the changes back.

A button that opens a link asks first and shows the address. A button that runs a script, opens another program or another file is not run. The reader says so where you pressed.

## Send a form

A button can send your answers to a website. The reader never sends anything until you choose **Send**. A dialog first shows the button, the address, the format, and every field and value that would leave your device. It also says what is never sent: the PDF itself, your comments and other files. Sending makes one request, which the status bar lists, and the reader asks again each time.

Only `https://` addresses are allowed. A button that would send the whole PDF is refused. If a required field is empty, the dialog lists it and waits until you fill it.

Many form servers don't accept a send from a web page. The dialog then says **Not sent**, and nothing was uploaded. Choose **Export form data…** and send the file yourself. A `mailto:` button opens your mail app with the address and no answers.

## Save the form

Choose **Download** in the top bar to save the filled form. Your answers are saved into the file's fields, with how each one looks on the page, so other readers show them as you typed them.
