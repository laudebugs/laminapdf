# A file attached in Organise was lost when the engine restarted

[Resolution](resolution.md). Reported in [#1005](https://github.com/laudebugs/laminapdf/issues/1005).

## What we saw

In the desktop app, attach a file in Organise (Attachments › Add file…), then let the document's engine crash before saving. The app restarts the engine and reopens the document, and the window makes its unsaved edits again in the new engine. The attach failed there with `unknown-blob`, so the document was marked diverged. It took no more edits, the attach's step couldn't be undone or redone, and the file couldn't be saved.

## How to reproduce

- **In the app:** in the e2e build, open a PDF, attach a file in Organise, then run `debug_kill_engine`. The `navigation` scenario "keeps a file attached in Organise through an engine restart, and saves it" does this and then saves in place.
- **In the main process's tests:** `a_file_picked_to_attach_should_reach_the_restarted_engine_before_the_edits_are_made_again` in `apps/desktop/src-tauri/src/engine/tests.rs` attaches a file, kills the engine, and applies the same `attachFile` again, as the window's replay does. Before the fix it failed with `unknown-blob`.

## Cause

An attached file's bytes never reach the webview. Add file… reads each file in the main process (`pick_attachments`), gives the bytes to the engine's edit session (`AddBlob`), and hands the webview only the ID the engine keeps them by, the SHA-256 of the bytes. The `attachFile` op names the file by that ID.

An engine keeps the bytes in memory, so a restarted engine starts without them. The main process reopened each document and unlocked it with its kept password, but nothing kept the attached files. When the webview made its edits again, the `attachFile` op named a file the new engine didn't have.

Edit mode's pictures and fonts don't have this problem: they come from the webview, which keeps each document's bytes and gives them to a restarted engine before it replays (`DesktopEngineClient.addBlob`, from #1004). Only the files the main process reads itself were left out.
