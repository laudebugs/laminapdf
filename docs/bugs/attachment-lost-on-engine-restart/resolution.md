# Resolution: the main process gives a restarted engine the attached files again

[Detail](detail.md).

## The fix

The main process now keeps each file picked to attach, the way it keeps a document's password. `Engines::add_attachment` gives the bytes to the engine and stores them in the document's registry entry under the ID the engine returned. When an engine restarts, `reopen_one` reopens each document, unlocks it if it can, then gives the new engine every kept file before the window is told. The webview's replayed `attachFile` then names a file the engine has, under the same ID, because the ID is a hash of the bytes.

The files stay with their document until it closes, so they cost the main process their size in memory for that time. That is at most what one frame carries for each file, and the engine already holds the same bytes. A file the new engine refuses is logged and left out. The edit naming it then fails when the window replays it, and the document is marked diverged, as before. An engine that dies while taking the files stops the reopen, as one that dies reopening a document does.

A locked document gets no files back: it takes no edits until it is unlocked, and an encrypted document's edits aren't replayed. A tab can't move to another window while it has unsaved edits, so a move needs no files either.

## The tests that prove it

- **The main process:** `a_file_picked_to_attach_should_reach_the_restarted_engine_before_the_edits_are_made_again` attaches a file, kills the engine and applies the `attachFile` again. It failed with `unknown-blob` before the fix and passes after it. Two registry tests check that the reopen list carries each kept file once, and that closing the document drops them.
- **The fake engine:** it now names a file by a hash of its bytes, keeps the files per document and per engine, and refuses an `attachFile` naming a file it wasn't given (`unknown-blob`), as the real engine does. Before this, it answered every file with the same ID and accepted any edit, so no test could see the bug.
- **The app:** the `navigation` scenario "keeps a file attached in Organise through an engine restart, and saves it" attaches a file, kills the engine, checks the file is still listed, and saves in place. In the Linux e2e build without the fix, the file was gone from the list after the restart. With it, the scenario passes, and so do the restart and password scenarios that reopen documents after a restart.

## Left for later

Nothing from this bug.
