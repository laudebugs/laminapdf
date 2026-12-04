# @laminapdf/viewer

## 0.9.0

### Minor Changes

- bcfe2a4: A document whose edit couldn't be taken back now refuses further edits, undos and redos with a code of its own, `edit-diverged` (kind `state`), instead of `worker-failed`, so an app can tell it apart and ask for the document to be opened again. The viewer's edit history (`@laminapdf/viewer/edit-history`) adds `RewriteSteps`, which keeps the steps that only asked the next save to rewrite the file (a sanitise that found nothing to remove but earlier versions), so undoing one drops the request only when no other step, done or dropped at the depth limit, still asks for it.
- ca68b2a: `doc.cancelEncryption()` drops a `setEncryption` or `removeEncryption` waiting for the next save, which undo doesn't reach. The viewer now edits password-protected files: its worker keeps the passwords while the document is open, to draw the edits and to open the copies it reads from, and a protect or a removal is a step of its own that undo takes back. `documentSecurity(client)` says how the open document is protected, whether it asks for a password and what its limits forbid; `authenticateOwner(client, password)` gives its permissions password; `signatureNames(client, fields)` names the signatures a rewrite would remove. A file's limits now gate Edit mode, Organise's page changes and Fill & Sign as they gated Comment mode, and the worker refuses an edit they forbid with a new code, `edit-forbidden` (kind `security`), until the permissions password is given; `viewer.edits.permit(forbidden)` takes what they forbid after it, and `viewer.edits.forbids(ops)` says which tool they forbid that ops need. A protect mixed with other ops is refused (`invalid-op`), and a restarted worker replays the edits under the limits of the file as reopened. `documentSecurity` also says what a protect waiting for the save sets (`pendingProtection`, without its passwords), the annotation layer takes a `frozen` option, and a source's preview says when its limits forbid copying its pages (`copyLimited`). The edit session's `EditBlock` loses `"encrypted"`: an encrypted file is no longer blocked, a type-level change for code that matched on it.
- bcfe2a4: `doc.previewSanitise(categories)` says what a sanitise of those categories would remove, item by item, without removing anything: it returns the same `SanitiseReport` that `doc.sanitise()` would, while the document keeps no change, no step to undo and no rewrite request. Use it to show what a file holds before the person chooses what goes. Hidden content needs the extract or text module, as for `sanitise`. The viewer's worker client has it too, as `client.previewSanitise(categories)`, which moves the document to its extract-module copy when hidden content is asked for.

### Patch Changes

- 72d878b: You can now place a page of a protected PDF, and the viewer can summarise a password-protected file and import form data into it.
  
  - **Place a page of a protected PDF:** call `doc.addSource(bytes, { password })` (`add_source` in Rust), then use the ID it returns as the `blob` of a `form` object in `doc.content.add`. The permissions password lifts a limit on copying. The password stays out of the edit and out of the saved file.
  - **Comment summary in the viewer:** `client.commentSummary()` now summarises a file that needs a password, and draws its pages once `authenticateOwner` has lifted a limit on copying.
  - **Form data import in the viewer:** `client.planFormImport()` now works on a file that needs a password.
- 7f5b660: `client.commentThreads()` now takes `pages`, so an app can read one page's comment threads: `client.commentThreads({ pages: [0] })`.
- Updated dependencies [e7ad1ed]
- Updated dependencies [bcfe2a4]
- Updated dependencies [ca68b2a]
- Updated dependencies [7aff302]
- Updated dependencies [72d878b]
- Updated dependencies [14aea53]
- Updated dependencies [453f79b]
- Updated dependencies [88ea71d]
- Updated dependencies [6bc4288]
- Updated dependencies [ed20ae7]
- Updated dependencies [9f2e9ad]
- Updated dependencies [62082c9]
- Updated dependencies [b837cbe]
- Updated dependencies [bcfe2a4]
- Updated dependencies [c87e8c9]
- Updated dependencies [e561afc]
- Updated dependencies [e9832d1]
- Updated dependencies [50032c3]
  - @laminapdf/sdk@0.9.0
  - @laminapdf/wasm@0.9.0
  - @laminapdf/render-hayro@0.9.0
  - @laminapdf/render@0.9.0
  - @laminapdf/render-pdfium@0.9.0

## 0.8.0

### Minor Changes

- 22350a2: An app whose document model runs outside the document worker, such as Lamina PDF's desktop app, can now search a document's pages the way the worker does. The new entry point `@laminapdf/viewer/find` exports `findPages`, which takes a page source (a page's glyphs, and a cache of searchable text) and returns each page's matches as quads with snippets, so a match lands on the same words in both.
- 7d9ac90: Add `FormDesignLayer`, the layer that draws a form's fields for design. Each widget is a button in design style, a dashed edge, a tint and the field's name; the selected one has eight handles and a size chip. A drag moves or resizes it, a tool draws a new one, and the arrow keys move it one point (ten with Shift), or resize it with Alt. A drag snaps to a six-point grid and to other fields' edges, which `setSnap` turns off, and Alt held turns off for the drag. The layer only shows and reports: the host makes each change as one edit.
- 103e949: `client.addedObjects(index)` lists the objects Lamina PDF added to a page as page content (text, pictures and shapes), as the open document's edits leave them, in the order they paint. An editor reads it to select them and show their handles.
- 2a790a3: `client.exportComments()`, `client.previewImport()`, `client.importComments()` and `client.commentSummary()` give the open document's comments to other apps and bring theirs back, in the document worker. An import is one undoable edit that a restarted worker imports again; the summary is a new document the worker saves and lets go, so the page only holds its bytes.
- e04b61b: Push buttons work in Fill & Sign. `client.formActions(id)` and `client.submitRequest(id, index)` read a button's actions and the request a submit would make. The form layer draws a button target over each push button and calls `onPress`.
- e78b490: The form layer follows a form's own rules. It filters keystrokes, sets `inputmode` for a field's format, and formats a value when the field is left. `setForm` takes `rules` (each field's helper calls and shown text); the `check` option decides an entry when its visit ends, and a refused entry keeps its text with a message (`aria-invalid`, `role="alert"` the first time) instead of being handed over. Escape puts the last valid value back; `discardProblems()` drops every refused entry. A calculated field is an `<output>` linked to its inputs. The client reads `formBehaviours()`, `formShown()`, `validateField(id, text)` and `formScripts()`.
- c210930: `client.pageMarks()` lists the page marks (watermarks, backgrounds, headers and footers, Bates numbers) Lamina PDF added to every page, and `client.textRuns(index)` the runs of text a page shows with their boxes, both as the open document's edits leave them. An editor reads them to manage the marks and to warn of text a new header or footer would run into.
- 9b17cde: `client.contentObjects(index)` lists the objects a page draws, in painting order, with each one's box in page space and why it can't be changed, as the open document's edits leave them. An editor reads it to select the images, shapes and text a file already had.
- 04ed4cb: `client.planEditText(index, run, text, fonts)` says what an `editText` would do without doing it: the characters the run's font can't draw, the font that would draw each and how much wider the line would grow. An editor shows it before it commits, so a font never changes silently.
- 0c835b0: `client.xfa()` says whether the open document's form has an XFA part and whether it is `"static"` or `"dynamic"`, without its packets. Fill & Sign reads it to name an XFA form plainly.

### Patch Changes

- Updated dependencies [06845d3]
- Updated dependencies [ab52e28]
- Updated dependencies [d402fd7]
- Updated dependencies [f9dd5f8]
- Updated dependencies [13bba9e]
- Updated dependencies [e04b61b]
- Updated dependencies [9fbffe3]
- Updated dependencies [e446d1c]
- Updated dependencies [ba8f61f]
- Updated dependencies [863469d]
- Updated dependencies [5d3f653]
- Updated dependencies [9b17cde]
- Updated dependencies [88d1136]
- Updated dependencies [2d20351]
- Updated dependencies [04ed4cb]
- Updated dependencies [4caf8cb]
- Updated dependencies [7d9ac90]
- Updated dependencies [14535e8]
- Updated dependencies [0c835b0]
  - @laminapdf/sdk@0.8.0
  - @laminapdf/wasm@0.8.0
  - @laminapdf/render-hayro@0.8.0
  - @laminapdf/render@0.8.0
  - @laminapdf/render-pdfium@0.8.0

## 0.7.0

### Minor Changes

- d410bcb: Read a text box back and change what it holds. `doc.textBox(id)` returns any app's text box in the same form you write one in: its text with bold and italic, its font and styling, and where it sits on the page. Change it with a `freeText` patch to `updateAnnot`. When another app's box uses styles Lamina PDF doesn't keep, such as a coloured word, `simplified` is true, and changing the box writes it again without them.
  
  In `@laminapdf/viewer`, `client.textBox(id)` reads a box in the worker. A document that opened before the extract module loaded can't take text boxes: adding one fails with `appearance-needs-text`. Call `client.editInTextCopy()` first, or `client.editInTextCopy({ text: true })` for a font given by its bytes or fallback fonts. Undo and redo still reach every edit made before the call. To check first, `doc.hasText` says whether a document can lay out text in a font given by its bytes.
- 86b1791: `viewer.adoptTouch(down)` gives the viewer's gestures a touch that a drawing tool had taken. Pass the touch's `pointerdown` event, and the gestures treat it as if they had seen it start. A tool that draws with one finger calls it when a second finger lands, so the two fingers scroll or zoom. The gestures now also ignore any pointer whose `pointerdown` a tool has already handled with `preventDefault`, so a pen can draw while a finger beside it scrolls.
- aa3e47a: `client.commentThreads()` reads the open document's comments as threads in its worker: each comment with its replies and review states, the text it marks, and whether a reply points to a missing comment.
- 7b4b37b: `placeBox(box, points, size, rotation)` positions an element you add to a page layer the same way the viewer positions its own layers. You size `box` in page points (`points` is the page's size in points), and one CSS transform scales it to the page's CSS size (`size`) and turns it by the view's `rotation`, so it stays over the page at every zoom.
- c465c12: `client.soundAsWav(id)` returns a sound comment's recording as a WAV file, read in the document's worker, so a page can play it in an `<audio>` element. Unsigned, signed, μ-law and A-law samples (every encoding PDF allows) all come out as WAV, which every browser plays. For a sound comment whose samples can't be read, the promise rejects with `sound-unavailable`.

### Patch Changes

- 66acdf7: The viewer can now fill in a PDF form. `new FormLayer(viewer, options)`, added with `viewer.addLayer`, puts a native control over each form field's widget: a text box, a check box or radio button, or a list. `layer.setForm(fields, access)` gives it the fields to show, and `options.onCommit(field, value)` hands over each field's new value once its visit ends, as one undo step. A field can be read-only, locked by a signature (it asks `options.guard` before its first change) or guarded on a certified file (it asks before the first change too). The control being filled keeps what was typed when another field's edit redraws the page.
  
  The document Web Worker reads the form for it, as `client.formFields()`, and the order Tab visits a page's fields in, as `client.tabOrder(index)`.
- Updated dependencies [1e05504]
- Updated dependencies [d44da10]
- Updated dependencies [fd817df]
- Updated dependencies [d17a018]
- Updated dependencies [04aa17a]
- Updated dependencies [175fd59]
- Updated dependencies [dbc8e1f]
- Updated dependencies [53316d5]
- Updated dependencies [7c344c5]
- Updated dependencies [c465c12]
- Updated dependencies [7b4b37b]
- Updated dependencies [032996a]
- Updated dependencies [d410bcb]
  - @laminapdf/wasm@0.7.0
  - @laminapdf/sdk@0.7.0
  - @laminapdf/render-hayro@0.7.0
  - @laminapdf/render@0.7.0
  - @laminapdf/render-pdfium@0.7.0

## 0.6.0

### Minor Changes

- 1dfa7b6: Attached files: `attachments()` lists every file a document carries with what holds it (its list of attachments, the document, a page or an annotation it is associated with, a paperclip annotation), `attachmentBytes(id)` gives a file's bytes with its checksum checked, and `collection()` reads a portfolio's schema and files. `attachFile`, `updateAttachment` and `deleteAttachment` edit them, with `attachFileOp` for a transaction. Attaching to a file that claims PDF/A-1 or PDF/A-2 warns `pdfa-attachment-forbidden` in `plan()`, and on PDF/A-3 `pdfa-attachment-incomplete` until the file has an association, a modification date and a MIME type. A file over the document's `maxStreamDecoded` limit, which `attachmentLimit()` gives, is refused with `attachment-too-large`. A file with usage rights holds each attachment edit to its `/EF` right; attaching to a page needs a right usage rights never grant, and to an annotation also `/Annots /Modify`. `addBlob` now works in every module.
  
  The builder's attachments now record an MD5 `/CheckSum` too.
  
  In Rust: `AttachFile`, `UpdateAttachment`, `DeleteAttachment`, `AttachTarget`, `Document::attachments`, `attachment_bytes`, `collection`, `attachment_limit` and `attach_file`; `AfRelationship` is now `laminapdf_model`'s, with three more relationships.
  
  The viewer's worker gains `attachments`, `attachmentBytes`, `attachmentLimit`, `collection` and `addBlob`, and replays attached bytes after a restart.

### Patch Changes

- 3b02d1b: The viewer can now edit annotations on the page. `new AnnotationLayer(viewer, client)`, added with `viewer.addLayer`, puts a button over each annotation, in reading order. The document Web Worker reads each page's annotations for it, as `client.pageAnnotations(index)`.
  
  An editing mode can select annotations with the pointer or Tab and move them by dragging or with the arrow keys (1 pt, or 10 pt with Shift). The selection shows its outline and handles. Each move is one edit and one undo step, with an `updateAnnot` for each annotation moved. Escape cancels a drag.
  
  A page never shows an annotation twice. While a drag lasts, `viewer.hideAnnotations(page, places)` draws the page without it, and a preview follows the pointer. On release, the preview disappears in the same frame that the page's new pixels appear; `viewer.whenDrawn(page)` says when that is. Other callers can open the same gesture with `layer.startGesture(page, hide)`.
- cb85284: The annotation layer can now resize annotations. Pass `resize` (`{ can, ops }`) to `new AnnotationLayer(…)`, and one selected annotation that `can` accepts gets live handles. Each handle's hit area is 24 CSS px across. Dragging one resizes the annotation from that handle, and Shift keeps its proportions. Alt+arrows resize from the handle at the bottom right of the screen, by 1 pt or by 10 pt with Shift. The layer stretches the annotation with its box, and your `ops` turns the stretched copy into the edit, at once or through a promise. `layer.letPointerThrough(true)` lets the pointer through the annotations to a tool that draws over them. `AnnotationWords` gains `resize`, the history label of a resize.
  
  Each annotation's button is now at least 24 CSS px a side, so a small mark such as a caret still has a target the pointer can reach.
  
  A square's or circle's record now carries the box it runs along: `geometry` is `{ kind: "inner", rect }` (`AnnotationGeometry::Inner` in Rust), inside its rectangle by the stroke's margin (`/RD`). An editor can resize the shape from that box, so the margin doesn't grow with each resize. `pageToUser(frame, point)` maps a page-space point to user space as the Rust model's `PageFrame` does.
- 9645485: Selections and find matches now show on dark pages, and a found word no longer disappears under its highlight. The text layer is no longer multiplied over the page, which turned a selection near black on a dark page; an app's `::selection` colour now needs to be translucent, such as the accent at 22%, and a column selection takes it from `--lamina-selection` (`SELECTION_PROPERTY`). Find highlights are blended with the page as a group, so the matched words show through them, with `--lamina-find-blend` (`multiply` by default, `screen` for a dark page); their outline and a new 1 px bottom edge (`--lamina-find-match-edge`) are drawn unblended, so the current match stays visible over a picture.
- ebd36cb: Adds the export dialog's worker calls: `extractText` (plain text, Markdown or JSON with positions), `extractPictures`, `exportSummary`, `linksAndBookmarks` (JSON or CSV) and `imagesToPdf`, each reading the document as its edits leave it. `exportPage` and `exportTiff` take `annotations: false` to leave comments and form fields out. `ZipWriter` writes a stored zip on the page a file at a time, as `Blob` parts. The worker's zip of split parts now refuses past its limits with `limit-exceeded` instead of a `RangeError`.
- Updated dependencies [cb85284]
- Updated dependencies [1dfa7b6]
- Updated dependencies [81705ed]
- Updated dependencies [6b13b29]
- Updated dependencies [698c058]
- Updated dependencies [fa10bae]
- Updated dependencies [3b02d1b]
- Updated dependencies [4543a46]
- Updated dependencies [58a25ea]
- Updated dependencies [d50bcec]
- Updated dependencies [1c228eb]
- Updated dependencies [9846e46]
- Updated dependencies [c8aa73e]
  - @laminapdf/wasm@0.6.0
  - @laminapdf/sdk@0.6.0
  - @laminapdf/render@0.6.0
  - @laminapdf/render-pdfium@0.6.0
  - @laminapdf/render-hayro@0.6.0

## 0.5.0

### Minor Changes

- e31c820: A document now reads back its page boxes and page labels in the form the edits take, so an app can show the current values and change them. `doc.pageBoxes(index)` returns a page's media, crop, bleed, trim and art boxes in user space, as `setPageBoxes` takes them, and says which of the last three the page sets itself. `doc.labelRanges()` returns the page labels as ranges, in the form `setPageLabels` takes, so they can be changed and written back. Both need the extract or text module; in Rust they are `Document::page_boxes` and `Document::label_ranges`.
  
  The viewer's document worker serves both reads, as `client.pageBoxes(index)` and `client.labelRanges()`. An edit that sets the page labels, and its undo and redo, now gives every page its new label in `EditResult.relabelled`, and `client.document.pages` takes them. No page is drawn again, since labels draw nothing.
- 3640cf8: An app whose document model runs outside the document worker, such as Lamina PDF's desktop app, can now keep its edit history the way the worker does. The new entry point `@laminapdf/viewer/edit-history` exports the code that keeps an edit session's history: its steps, where the document stands among them, and how many steps aren't saved.
- 8a65839: Bring pages in from other PDFs and write pages out as new files.
  
  `client.addSource(bytes)` makes another PDF a source of the open document, so `insertPagesFrom`, `replacePages` and `mergeDocuments` can copy its pages. If the worker restarts, the client adds the file again before it replays those edits. The client keeps no password, so a restart loses the edits that copied pages from a file opened with one. `previewSource` reads a file's pages and claims before they come in, and `renderSource` draws them as thumbnails. `writeParts` writes pages of the open document as new files, or as one zip of them, and `mergeFiles` merges files into a new document.
- ad7bf9f: A view that an app hides, for example under a page grid, keeps its place. Before, hiding the view's element refitted a fit zoom to no width, so the view came back on another page. Now a hidden view draws nothing, even when edits change its pages, and, once shown again, returns to where it was, with no new Back entry. If an edit moved or deleted the page it was on, it returns to that page's new place, or to the nearest page that stayed. A jump made as the view shows again, such as `goToPage`, wins over the kept place.
  
  The document worker answers two more questions about edits. Before an app applies ops, `client.wouldViolate(ops)` lists the signatures or the certification that saving them would break. An edit's `EditResult` now carries what it did to links, bookmarks and form fields (`references` and `fields`), so an app can tell the person what moved.
- 9d863bf: The viewer shows edits that insert, delete or move pages. Before, the document worker refused any edit that changed the page count. Now an edit, undo or redo that changes the page list returns the pages in their new order (`EditResult.order`). The view and its thumbnails follow each page to its new place, as do find, Back and Forward, and the edit history. A moved page keeps its pictures, and what the viewer kept for a deleted page, such as history entries or find's current match, moves to its nearest surviving page. Each history step lists its pages' IDs (`EditStep.pageIds`), so the history names a step's pages by where they are now. The viewer fires a `reorder` event when the page list changes.
- 72318e3: An app can show its own cursor over a page's words, such as a drawing tool's crosshair, in place of the I-beam: it sets the custom property `TEXT_CURSOR_PROPERTY` (`--lamina-text-cursor`) on the viewer's element. Each page also names how far its picture has drawn in `data-render` (`placeholder`, `low`, `sharp` or `error`), so an app can style it, for example to fade the picture in.

### Patch Changes

- Updated dependencies [80c83fa]
- Updated dependencies [a593fdd]
- Updated dependencies [91c927d]
- Updated dependencies [bd4b1e9]
- Updated dependencies [9767f69]
- Updated dependencies [2a447ca]
- Updated dependencies [e31c820]
  - @laminapdf/sdk@0.5.0
  - @laminapdf/wasm@0.5.0
  - @laminapdf/render-hayro@0.5.0
  - @laminapdf/render@0.5.0
  - @laminapdf/render-pdfium@0.5.0

## 0.4.0

### Patch Changes

- 482607e: A document opened into a view that was hidden and shown again before the browser's next frame, as the reader does while a quick open runs, is now drawn. Before, the view stayed empty until it was resized.
- Updated dependencies [690f036]
- Updated dependencies [4037b81]
- Updated dependencies [64bcf88]
- Updated dependencies [1d12ce8]
- Updated dependencies [2a11350]
- Updated dependencies [e183d4c]
- Updated dependencies [6d048db]
  - @laminapdf/sdk@0.4.0
  - @laminapdf/wasm@0.4.0
  - @laminapdf/render-hayro@0.4.0
  - @laminapdf/render@0.4.0
  - @laminapdf/render-pdfium@0.4.0

## 0.3.0

### Minor Changes

- 6e9dd39: Turn images into a PDF and export pages as PNG, JPEG or TIFF from TypeScript, as Rust already can:
  
  - `imagesToPdf(images, options)` makes a document with one page per image, as `laminapdf::images_to_pdf` does: JPEGs embedded as they are, each image drawn upright, and pages the image's size or a paper size (`fit: "A4"`, or `[width, height]` in points) with the image fitted inside the margins. It needs the extract or the text module (`init({ extract: true })`).
  - In the web reader's worker, `ViewerClient.exportPage(index, { format, dpi, quality })` draws a page as PNG or JPEG, and `exportTiff(indexes, { dpi, multiPage })` as TIFF, every page in one file or one file each. The resolution is recorded in each file. The TIFF writer is a WebAssembly module of its own, `@laminapdf/wasm/tiff`, loaded the first time a TIFF export starts.
  - In Rust, `laminapdf_render::TiffWriter` (feature `tiff`) writes a TIFF from pixels you drew yourself, a page at a time.

### Patch Changes

- 1f0cd41: The thumbnail strip no longer raises "the worker stopped" as an unhandled error when the document worker crashes, is stopped or is terminated while a thumbnail is drawing. The thumbnail keeps its placeholder. The client's `crashed` and `restarted` events already report a crash or a restart.
- Updated dependencies [a815a29]
- Updated dependencies [bc1bff5]
- Updated dependencies [2948e3f]
- Updated dependencies [6e9dd39]
- Updated dependencies [d9b6acf]
- Updated dependencies [e416ac6]
- Updated dependencies [2081146]
- Updated dependencies [8f21b98]
- Updated dependencies [bab4c9f]
  - @laminapdf/sdk@0.3.0
  - @laminapdf/wasm@0.3.0
  - @laminapdf/render-hayro@0.3.0
  - @laminapdf/render@0.3.0
  - @laminapdf/render-pdfium@0.3.0

## 0.2.0

### Minor Changes

- f49cfd9: `client.metadata()` reads the open document's metadata as its edits leave it: the title, authors, subject, keywords, the creating and producing applications and the dates, from the Info dictionary and the XMP metadata together, with the fields where they disagree. A properties form can show it, then apply its changes with `viewer.edits.apply` as `setMetadata` and `removeMetadata` ops.

### Patch Changes

- 2e74d7d: Every error's and warning's `docsUrl` now opens its page on the docs site, `https://docs.laminapdf.com/reference/codes/<code>/`, instead of the Markdown file on GitHub. The code still ends the path.
- 8ae1bae: `FlowTemplate` is now an interface rather than a type alias, with the same keys and the same checks, so the API reference names it where `builder.flow()` takes it instead of spelling out every key of every block. Its reference page explains the placeholders, with an example. Every type declaration in the TypeScript reference is now a code block, one key or union case to a line.
- bd0148e: The packages' descriptions, keywords and README openings now say what each package does for you, and each package links to the issue tracker.
- 1ad4b68: After the document worker crashes, or `stop()` ends it, `render()` sends each render that was waiting again, once, in the restarted worker. ADR 0009 §3.6 describes this. The pages and thumbnails those renders were for are drawn again. Before, they stayed blank, and the thumbnail strip reported "the worker stopped" to the page as an unhandled error. The render that was drawing when the worker was lost still fails, so a page that crashes the engine can't loop. When the restart can't reopen the document (an encrypted one waits for its password), a waiting render rejects with an `AbortError`.
- Updated dependencies [7a59051]
- Updated dependencies [e5fa57d]
- Updated dependencies [414a955]
- Updated dependencies [2e74d7d]
- Updated dependencies [abd2520]
- Updated dependencies [8ae1bae]
- Updated dependencies [97cbf89]
- Updated dependencies [cafed9f]
- Updated dependencies [755d6ec]
- Updated dependencies [bd0148e]
- Updated dependencies [55fc5eb]
- Updated dependencies [9f555a2]
  - @laminapdf/sdk@0.2.0
  - @laminapdf/render@0.2.0
  - @laminapdf/render-hayro@0.2.0
  - @laminapdf/render-pdfium@0.2.0

## 0.2.0-alpha.6

### Minor Changes

- 70eb584: An edit session for the open document. `viewer.edits` holds its history: each step with its label, pages and time, how many steps are done, and how many changes are unsaved. It runs `apply(ops, label)`, `undo()`, `redo()` and `goTo(step)` one after another, and each redraws only the pages it touched. An undo that could restore only part of a step says so, and `onFailed` reports a call that failed. The history keeps 500 steps. If the document worker restarts, it opens the file again and replays the session's steps, so nothing is lost; when the replay couldn't reproduce the document, it says the edits were lost. An encrypted document can't be edited yet, and says so when it opens (`encrypted`). When the zoom fits the width or the page, a page you turn is fitted again.
- 5dca35b: The viewer can put a reader back where they stopped. `client.open()` now answers with `fingerprint`, a hash of the file's first revision (`"fp1:"` and a SHA-256). It stays the same for a renamed copy and after an incremental update, so it can key a saved position. `viewer.viewPosition()` gives the place in view as a page and point, the zoom and the rotation, and `viewer.restore(position)` goes back there as a history jump, so Back returns to page 1. When the position is restored in the task that opened the document, the first frame paints that page and no other. A view opened or restored while its container is hidden now waits until it is shown, then starts at the top or at the restored place. Before, it kept the previous document's scroll.
- 37b5348: Edits show on screen. `viewer.applyEdit(ops)` applies `@laminapdf/sdk`'s ops to the open document as one transaction and redraws only the pages they touched: a turned page draws turned, at its new size, while every other page keeps what it drew. `ViewerClient.applyEdit(ops)` makes the edit alone, and `viewer.invalidate(pages, sizes?)` redraws any pages you name. A metadata edit redraws nothing, and a failed edit leaves the pages as they were.

### Patch Changes

- Updated dependencies [810d0d4]
- Updated dependencies [64f7860]
- Updated dependencies [70eb584]
  - @laminapdf/sdk@0.2.0-alpha.6
  - @laminapdf/render-hayro@0.2.0-alpha.6
  - @laminapdf/render@0.2.0-alpha.6
  - @laminapdf/render-pdfium@0.2.0-alpha.6

## 0.2.0-alpha.5

### Minor Changes

- 771fafd: Pages can be drawn in Sepia, Dark or High contrast instead of their own colours. Images and annotations keep theirs, and so does text under a highlight.
  
  - **Render request:** `RenderRequest.appearance` is `"original"` (the default), `"sepia"`, `"dark"` or `{ kind: "high-contrast", ink, paper }`, for both backends.
  - **Colour maps:** `recolourRgb` and `recolourTile` in `@laminapdf/render` give the same bytes as the Rust crate's.
  - **Viewer:** `setAppearance()` redraws the pages in view in the new colours, keeping the scroll position. The thumbnails follow.
- bc3d9e0: Each page is now a region that screen readers name and can land on. `createViewer({ pages: { name, roleDescription, focusOnJump } })` sets each page's name, "Page 4 of 120" unless the app gives its own, such as "Page iv, 4 of 120". With `focusOnJump`, a jump moves focus to the page it lands on: a link, the outline, a thumbnail or go to page. A find match leaves focus in the find field.
- 5fc1f96: `doc.properties()` reads what a properties view shows about a document in one call. It returns the Info entries, with the creation and modification dates as ISO 8601, and the XMP packet as text. It also gives the PDF version, page count, file size, whether the file is linearized and tagged, and the fonts the pages use (name, type, embedded, subset, encoding). Encryption comes with the author's permissions, and signatures are counted, never verified. `contains` says whether the file holds JavaScript, attachments or a form. It needs the extract or text module. For Rust callers, `Document::properties()` returns the same as `DocumentProperties`, and `laminapdf-model` gains `Pages::fonts()` and `Document::xmp_packet()`.
  
  The viewer's client gains `properties()`, `printPage(index, { dpi, annotations })` and `fileBytes()`. `printPage` draws a page in the document worker for printing, with annotations as their print flags say, and returns it as a PNG. `fileBytes` returns a linked file's bytes as opened.
- 95d2a70: Reader mode for tagged PDFs. `doc.reflow()` returns the document's blocks in its structure tree's order: headings, paragraphs, list items, quotes, captions and notes as text, and each figure, formula and table as a crop of its page with its alternate text, never as reflowed text. It checks the tree first: a file whose tree it can't trust comes back with `available: false` and the reason. It needs the extract module. The viewer's worker serves it as `client.reflow()`.
- 2675243: Copying from the viewer now follows the page's reading order. A selection across two columns copies the left column, then the right. A paragraph's lines join into one line, hyphenated words join again, and a blank line separates paragraphs. HTML with a paragraph per block goes to the clipboard alongside the plain text.
  
  `viewer.copySelection("exact")` keeps the layout's line breaks instead. An Alt/Option-drag, or a plain drag while `viewer.columnSelect` is on, selects the text inside a rectangle, such as one column. Selections also come as the viewer's `selectionchange` event, whose `settled` flag says when the pointer is up and a toolbar may show.
- 513aeb3: Links in PDFs now work in the viewer. `doc.pageLinks(index)` lists a page's links in page space, each with what following it does: a place in the document, a web address, another file, a named action, or an action such as JavaScript, which Lamina PDF never runs. The viewer draws an anchor over each link. Links inside the document go there, web links ask the app to confirm first, and anything else does nothing. `viewer.history` records each jump, so Back returns to where the reader was, and the web reader keeps those jumps in the browser's history.
- 123673d: A local file larger than 200 MiB now opens from a copy in the browser's origin-private file system (OPFS). The document worker makes the copy once, reuses it on later opens and reads it as needed, so it no longer holds the whole file in memory. The worker reports copying through the client's `progress` event, and a cancel stops it. `ViewerOpenOptions.copyAbove` sets the threshold.
  
  The file opens from memory, as before, when the browser lacks OPFS, the copy won't fit or fails partway, or another tab is reading the file. When the copies would pass their budget, those opened longest ago are deleted first. `ViewerOpenOptions.keepCopy: false` removes the copy when its document closes. `CACHE_FOLDER` names the OPFS folder of copies, so an app can empty it.

### Patch Changes

- 9605b6a: In Firefox, selecting a page's text with the mouse works again after the user has focused a text field on the page, such as the reader's page box. A drag that leaves the viewer can now highlight your app's own text in Firefox too, as it already could in Chromium and WebKit; set `user-select: none` on text you want to keep out. Copy still writes only the page text.
- 771fafd: A cancelled `open()` no longer leaves the page and the document Web Worker on different documents. The cancel can arrive after the Web Worker already opened the new file. `open()` then resolves with that document instead of rejecting, so renders keep working.
- Updated dependencies [526aae3]
- Updated dependencies [771fafd]
- Updated dependencies [5fc1f96]
- Updated dependencies [95d2a70]
- Updated dependencies [513aeb3]
  - @laminapdf/sdk@0.2.0-alpha.5
  - @laminapdf/render@0.2.0-alpha.5
  - @laminapdf/render-hayro@0.2.0-alpha.5
  - @laminapdf/render-pdfium@0.2.0-alpha.5

## 0.2.0-alpha.4

### Minor Changes

- 703c2d8: Read a document's outline and named destinations, and move through it with thumbnails. `Document.outline()` gives the outline's items with their titles, whether each starts expanded, and where each goes: a page and a view in page space (points from the displayed page's top-left, y down), whichever coordinates the file used. `Document.namedDestination(name)` finds one named destination. Both need the extract or text module, like `page.text()`.
  
  In `@laminapdf/viewer`, `ViewerClient.outline()` and `namedDestination(name)` read them in the document Web Worker, and `Viewer.goToDestination(target)` shows an item's or a destination's target, with each kind of fit. `ThumbnailStrip` is a list of the pages as small pictures. It mounts only the thumbnails near its view, renders after the main view's pages and goes to a page on a click or a key.
- 80193fe: The viewer keeps the page in view sharp at every zoom up to 800 %. Each page's canvas now holds at most 8 million pixels; a larger page keeps that canvas as a backdrop, and a detail canvas over the part in view takes the sharp tiles at the full pixel ratio. The detail canvas's size follows the viewport rather than the zoom, so the canvases fit the same memory as before. `createViewer` takes a `detailPool` option, and the render stats count `detailCanvases`.
- 9fffc56: Find now lists its results. `viewer.find.results()` gives every match found so far in document order, each with its page and a snippet of the text around it, and `goTo(ordinal)` goes to one. The web reader shows them in a Results tab in the sidebar while find is open.
- c399862: Find text across a whole document. `viewer.find` searches from the current page forward and wraps round, so scrolling never waits. Results stream in by page, and the first match shows as soon as it's found. `next()` and `previous()` move between matches and scroll each into view, and the matches on the page are highlighted. Options cover case, whole words and diacritics. Match counts agree with pdf.js's find. `ViewerClient.find(query, options, pages)` is the call underneath.
- b82b385: The document worker now counts every network request it makes from the moment it starts: `client.networkLog()` returns them all, with the requests its Content Security Policy blocked, and the `network` and `csp-violation` events report each as it happens. `watchNetwork` does the counting and is exported for the page too: it wraps `fetch`, `XMLHttpRequest`, `WebSocket` and `sendBeacon` and reads everything else the browser loads from Resource Timing.
- 8302db7: The viewer opens remote PDFs: `client.open({ url })` makes the document worker fetch the file itself with HTTP Range requests, so its bytes never pass through the page. Lamina PDF reads the file range by range, and a render fetches the bytes it needs, so page 1 of a large file appears after a small part of it has arrived. Requests send no cookies or referrer and skip the HTTP cache. A server that ignores `Range` sends the whole file, which the viewer accepts up to 256 MiB. The new `progress` event reports how much has been read.
- 60495bf: Every page's text is selectable and copyable, and a tagged document reads well in a screen reader. The viewer lays one transparent span over each text run of Lamina PDF's extraction, aligned to the rendered glyphs at every zoom and rotation, in any script. A selection runs from one page into the next, and the pages it touches stay mounted while you scroll away. Copy writes the extracted text in reading order. A tagged document's structure tree becomes a hidden tree of headings, paragraphs, lists, tables and figures that owns the spans.
  
  `createViewer`'s `text` option turns the layer off or sets `outline`, `untaggedLabel` and `onSelection`. `Viewer.keepMounted(pages)` pins pages. `ViewerClient.pageText(index)` and `structure()` give a page's runs and glyph quads and the document's structure tree. The document Web Worker loads the extract module once the render backend is ready, so the first page never waits for it.

### Patch Changes

- d9bb894: `ViewerClient.open` now returns the document's title from its metadata as `title`, when the file has one, so an app can name its window after the document.
- 26a9987: A mouse drag selects a page's text again. The layer slots above the text covered the whole page and took every press; every slot but `text` now lets the pointer through. A layer added with `addLayer` gets such a slot too, so an element in it that should be clicked, such as a link, sets `pointer-events: auto` on itself.
  
  A selection's colour no longer hides the text it selects: the text layer (`.lamina-text-layer`) now has `mix-blend-mode: multiply`, so an opaque `::selection` tint shows under the ink.
- baec4bc: The viewer is sharp at every zoom level. It sized each page's canvas and sharp tiles from the page's CSS width times the pixel ratio, while the renderer sizes the page in 32-bit floats, so at most zoom levels the right-hand tile came out one pixel wider than the page. The renderer refused it, and the rest of the page stayed blurry. `@laminapdf/render` now exports `pagePixels`, the page's size in pixels at a scale as its planner computes it, and the viewer sizes canvases and tiles with it.
- 70fec67: The page no longer flickers while zooming. Each pause in a pinch or ctrl+wheel zoom repainted the page for its new zoom with the blurry low-resolution pass, throwing away the sharp pixels it showed; the repaint now keeps those pixels, scaled, until the sharp tiles for the new zoom replace them.
- 19e70ca: When you zoom out far enough that more than three pages show, every page now turns sharp. Before, the first three did and the rest stayed blurry for good, because the canvas pool's rounding to whole pixels counted as a cap and every page waited for one of three detail canvases.
- Updated dependencies [00bf63b]
- Updated dependencies [915c253]
- Updated dependencies [4fdbfd4]
- Updated dependencies [f69228f]
- Updated dependencies [2254184]
- Updated dependencies [c74d78f]
- Updated dependencies [cc7f9ce]
- Updated dependencies [703c2d8]
- Updated dependencies [60495bf]
- Updated dependencies [2886263]
- Updated dependencies [baec4bc]
  - @laminapdf/sdk@0.2.0-alpha.4
  - @laminapdf/render@0.2.0-alpha.4
  - @laminapdf/render-hayro@0.2.0-alpha.4
  - @laminapdf/render-pdfium@0.2.0-alpha.4

## 0.2.0-alpha.3

### Patch Changes

- Updated dependencies [471ac52]
- Updated dependencies [0a68798]
- Updated dependencies [860bf03]
- Updated dependencies [110d8b9]
- Updated dependencies [bdd0af4]
- Updated dependencies [48dcd44]
- Updated dependencies [ee80542]
- Updated dependencies [9b579a4]
- Updated dependencies [f4a2d8e]
- Updated dependencies [7b2c22f]
- Updated dependencies [3536f81]
- Updated dependencies [658d8b8]
- Updated dependencies [2440a9a]
  - @laminapdf/sdk@0.2.0-alpha.3
  - @laminapdf/render-hayro@0.2.0-alpha.3
  - @laminapdf/render@0.2.0-alpha.3
  - @laminapdf/render-pdfium@0.2.0-alpha.3

## 0.2.0-alpha.2

### Patch Changes

- Updated dependencies [32a4963]
- Updated dependencies [2107764]
- Updated dependencies [a59a32a]
  - @laminapdf/sdk@0.2.0-alpha.2
  - @laminapdf/render-hayro@0.2.0-alpha.2
  - @laminapdf/render@0.2.0-alpha.2
  - @laminapdf/render-pdfium@0.2.0-alpha.2

## 0.2.0-alpha.1

### Minor Changes

- 5c2624e: The library is called Lamina PDF, and its public names follow. `@laminapdf/sdk`'s error class is `LaminaPdfError`, checked with `isLaminaPdfError`, and its warnings are `LaminaPdfWarning`. The error object's JSON Schema is `laminapdf.error/1`. `@laminapdf/wasm`'s modules are `lamina_pdf_base`, `lamina_pdf_text`, `lamina_pdf_extract` and `lamina_pdf_render_hayro` (`.js`, `.d.ts` and `.wasm`).
- 08e123d: `@laminapdf/viewer` exports only its documented API: `ViewerClient`, `createViewer` and `Viewer`, the types of their options, events and state, the protocol types `client.call` takes, and `MIN_ZOOM`/`MAX_ZOOM`. Its internal helpers (layout, canvas pool, bitmap cache, tiles, zoom maths), its byte-source functions and its protocol constants are no longer exported. Its worker no longer keeps a log of every render, which grew without bound, and no longer serves test-only methods. `@laminapdf/sdk/worker/server`'s `serve()` takes a `saveBudget` (work units per save step), and `workerStats()` reports the handles and calls a worker holds. `@laminapdf/sdk/worker` exports the `Emitter` its client uses.

### Patch Changes

- 6f7ae81: `@laminapdf/render` has one `WasmSource` type for where an engine's `.wasm` comes from (a URL, a `Response` or a promise of one, the bytes or a compiled module). `CloneableWasmSource` is the subset a Web Worker can be sent. `initPdfium` and `initHayro` both take it: `@laminapdf/render-pdfium`'s own `PdfiumWasm` type is gone, and `initHayro` no longer takes a `Request`, a promise of anything but a `Response`, or a view of a `SharedArrayBuffer`. `RenderBackend` declares `memory()`, which both backends already had; a backend written outside this repository has to add it. The adapters share the page-index check, the read handling and the pending-range merging, so hayro now reports adjacent missing reads as one range, as PDFium did.
- 1c6e773: A render `data-pending` thrown inside `@laminapdf/sdk`'s worker now reaches the page with its byte ranges: `LaminaPdfError.ranges` lists them. Before, they arrived empty. `RenderError` has a new `toDiagnostic()`, which returns the plain error object every Lamina PDF surface uses, and the worker posts that object for any error that has the method. `RenderError`'s `toJSON()`, `reviveRenderError` and `SerializedRenderError` are gone, and `ByteRange` and `RenderErrorKind` name its types. The viewer's worker now throws `RenderError`s for `cancelled` and `disposed` instead of plain objects, so they reach the page with a `docsUrl`.
- Updated dependencies [5c2624e]
- Updated dependencies [1c6e773]
- Updated dependencies [6f7ae81]
- Updated dependencies [08e123d]
- Updated dependencies [2a9e364]
  - @laminapdf/sdk@0.2.0-alpha.1
  - @laminapdf/render@0.2.0-alpha.1
  - @laminapdf/render-hayro@0.2.0-alpha.1
  - @laminapdf/render-pdfium@0.2.0-alpha.1

## 0.2.0-alpha.0

### Patch Changes

- Updated dependencies [2b4384a]
- Updated dependencies [592d285]
  - @laminapdf/sdk@0.2.0-alpha.0
  - @laminapdf/render-hayro@0.2.0-alpha.0
  - @laminapdf/render@0.2.0-alpha.0
  - @laminapdf/render-pdfium@0.2.0-alpha.0
