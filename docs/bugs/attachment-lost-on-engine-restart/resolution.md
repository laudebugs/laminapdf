# Resolution: the main process gives a restarted engine the attached files again

[Detail](detail.md).

## The fix

The main process now keeps each file picked to attach, the way it keeps a document's password. `Engines::add_attachment` stores the bytes in the document's registry entry, keyed by their SHA-256, then gives them to the engine. Keeping them first means an engine that dies before it answers still reopens the document with the file. A file the engine refuses is forgotten again, unless it was kept already.

When an engine restarts, `reopen_one` reopens each document, unlocks it if it can, then gives the new engine every kept file before the window is told. The webview's replayed `attachFile` then names a file the engine has, under the same ID, because the ID is a hash of the bytes.

The files stay with their document until it closes, so they cost the main process their size in memory for that time. Each file is at most what one frame to the engine carries, just under 64 MiB, and the engine already holds the same bytes. A file the new engine refuses is logged and left out. The edit naming it then fails when the window replays it, and the document is marked diverged, as before. An engine that dies while taking the files stops the reopen, as one that dies reopening a document does.

A locked document gets no files back: it takes no edits until it is unlocked, and an encrypted document's edits aren't replayed. A tab can't move to another window while it has unsaved edits, so a move needs no files either.

## The tests that prove it

- **The main process:** `a_file_picked_to_attach_should_reach_the_restarted_engine_before_the_edits_are_made_again` attaches a file, kills the engine and applies the `attachFile` again. It failed with `unknown-blob` before the fix and passes after it. Another checks that a file the engine refuses isn't kept. Two registry tests check that the reopen list carries each kept file once, and that closing the document drops them.
- **The fake engine:** it now names a file by a hash of its bytes, keeps the files per document and per engine, and refuses an op whose `args.file` names a file it wasn't given (`unknown-blob`), as the real engine does. It reads the op log as JSON, through an optional `serde_json` only its `test-support` feature turns on. Before this, it answered every file with the same ID and accepted any edit, so no test could see the bug.
- **The app:** the `navigation` scenario "keeps a file attached in Organise through an engine restart, and saves it" attaches a file, kills the engine, checks the file is still listed, and saves in place. In the Linux e2e build without the fix, the file was gone from the list after the restart. With it, the scenario passes, and so do the restart and password scenarios that reopen documents after a restart.

## Left for later

The files picked to attach aren't pruned: a file attached and then deleted stays in the main process until the document closes. Pruning would mean reading the op log in the main process, and the engine keeps the same bytes for as long.
