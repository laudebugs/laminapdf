---
title: "Design a PDF form"
description: "Add text fields, check boxes, radio groups, drop-downs, list boxes, buttons and signature fields to a PDF, then name, place and set up each one."
version: "0.8.0"
url: "https://docs.laminapdf.com/help/designing-forms/"
---

# Design a PDF form

Add text fields, check boxes, radio groups, drop-downs, list boxes, buttons and signature fields to a PDF, then name, place and set up each one.

Form design turns any PDF into a form. You draw each field where you want it, name it, and say how it behaves, and the saved file works in other PDF readers too. This page covers the web reader at [app.laminapdf.com](https://app.laminapdf.com).

Nothing changes in your file until you save. Each field you draw, move, rename or change is one undo step.

## Start

Open the file, choose **Edit** in the mode switcher, then **Tools** and **Form design**. You can also run **Form design** from the command palette. The toolbar changes to the field tools, and the **Fields** tab in the sidebar lists the fields the file has, each with its name and kind. Entering Form design changes nothing. A file certified so that nothing may change shows its banner at once, and any other signed file shows nothing until a change would break a signature.

Every field on the page is drawn in design style: a dashed edge, a tint and the field's name. **Done** goes back to Edit.

## Draw a field

Pick a tool: **Text field**, **Check box**, **Radio group**, **Dropdown**, **List box**, **Button** or **Signature**. Then drag on the page to draw the field the size you want, or click to place it at the tool's usual size. The new field gets a name such as `text_1` and is selected, and the tool goes back to **Select**. Escape puts a tool down without drawing.

A radio group starts with two buttons, one below the other; a dropdown and a list box start with three options. Change them in the inspector. The **Date** tool is listed but off: a date field is a text field with a date format, and formats are not in this version yet.

## Select, move and resize

With **Select**, click a field to select it, and Shift-click to add another. Drag a field to move it, and drag one of its eight handles to resize it. A chip under the field shows its size in points. The whole drag is one undo step.

**Snap to grid** keeps fields on a six-point grid and lines their edges up with other fields; a line shows what a drag snapped to. Hold Alt while you drag to snap to nothing.

Everything you can drag has a keyboard or typed way too. With a field focused, the arrow keys move it one point, and Shift moves it ten. Alt with an arrow resizes it. The **Position** boxes in the inspector take exact values for X, Y, width and height.

## Set up a field

The inspector shows the selected field:

- **Field name** must be unique in the form. If another field has the name, the inspector says so and keeps the old one. A period makes a group, as in `address.city`.
- **Accessible label** is what screen readers say, and what other apps show as the field's tooltip. Give every field one.
- **Options** are a dropdown's or list box's choices. Each row has **Move up** and **Remove**, and **Add option** adds one. A dropdown can also **let people type their own answer**.
- **When filling in** sets **Required** and **Read-only**, and **Several lines** for a text field. Select several fields to set Required and Read-only on all of them as one step.
- **Duplicate field** copies a field under a new name, and **Delete field** removes it. Both are undoable.

## Lock fields with a signature

A signature field can lock other fields once it is signed. Select it and turn on **Lock these fields when signed**, then choose every field, only the fields you tick, or every field except those you tick. Changing a locked field after signing breaks that signature.

## Signed and certified files

On a file with a certification, or a signature that locks a field, the first change that would break it opens a question. Choose **Apply anyway** to keep the change, or **Cancel** to leave the file as it is. If you apply it, a banner names what saving breaks, and **Save a copy** keeps the original. Undo takes a change back until you save.

## Not here yet

Number, date and other formats, validation, calculations and the tab order are not in this version. Fields from a scanned form can't be found automatically yet either.
