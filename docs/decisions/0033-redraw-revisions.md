# 0033 — Redraw revisions: each redraw appends only what changed since the last one

- Status: Accepted (2026-12-09, owner decision in [#1067](https://github.com/laudebugs/laminapdf/issues/1067))
- Date: 2026-12-09

## Context

An edit reaches the screen through a redraw: the model writes a copy of its overlay and PDFium opens the file joined with that copy (`redraw` in `packages/viewer/src/worker/edit.ts` and `crates/laminapdf-desktop-engine/src/edit.rs`). The copy is an appended revision of every change since the file was opened or last saved ([ADR 0007](0007-save-planner.md) §5), so its size grows with the unsaved work. E1g and E6f accepted this path because it was fast for small edits on fresh files.

E19f measured it when the unsaved work is large ([full-editor §E19](../plans/full-editor.md#e19-editor-responsiveness)). PDFium's open costs under 1 ms in every case, since it reads only the trailer and cross-reference. The copy is the cost, and it grows two ways:

- **With the file, on the first edit only.** The copy hashes the base for `/ID`: 413 ms on a 100 MB file, for a 13 KB revision. That is work only a save needs, which [E19h](../todos/ongoing/E19h-redraw-copy.md) removes.
- **With what was placed, on every edit after it.** A 20 MB picture is written again by each later redraw: 83 ms of copy per edit, and the page drawn 205 ms after the release, over the 150 ms budget. A font embedded or a page imported does the same. Nothing but changing what a redraw writes removes this.

## Decision

### 1. A redraw writes only what changed since the last redraw

The model marks the overlay at each redraw. The next redraw appends a revision holding only the overlay entries changed since that mark: objects added or modified, and objects freed, including those an undo or redo took back. Its cross-reference section points to the previous redraw revision with `/Prev`, as any incremental update does (ISO 32000-2 §7.5.6), so PDFium reads the base, then each redraw revision in turn.

The cost of a redraw then follows the edit, not the unsaved work before it.

### 2. A save is unchanged

What a save writes comes from the model's overlay, as today, in one clean revision or a full rewrite as the planner decides. Redraw revisions are never saved, offered for download or handed to anything but the render backend. No save golden changes.

### 3. The chain is compacted

PDFium reads every revision in the chain, so a long chain slows its open and grows the bytes held in memory. When the chain passes a limit, the next redraw writes today's whole-overlay copy and starts a new chain on it. The limit is set from the harness's figures in the implementing PR: a number of revisions, and the chain's bytes against the overlay's. A save, which rebases the model, also ends the chain.

### 4. A redraw revision skips what only a save needs

No `/ID` hash, no plan warnings, no signature scan, no metadata stamp: PDFium needs none of them. E19h makes the whole-overlay copy drop these too, so compaction keeps the gain.

### 5. Both shells

The web's worker and the desktop's engine both draw from redraw revisions. The model's marks live in `laminapdf-save` and the document model, under both.

### 6. The base stays as it is

A file that would take a full rewrite on every redraw (a repaired file, or one with no base) is first rewritten once ([E19i](../todos/ready/E19i-repaired-file-base.md)); redraw revisions then append to that copy.

## Consequences

- A redraw after a placed picture, font or imported page costs what the new edit costs.
- The model keeps one more mark per document, and each shell one more chain.
- Two readings of the same edits exist, the chain and the saved file. Tests hold them to drawing the same pages.

## Alternatives considered

- **Keep the path.** Rejected by the owner on E19f's figures: a placed 20 MB picture puts every later edit over budget.
- **Draw edited pages from our own model.** That would drop the second parser altogether, but [architecture §6](../plans/architecture.md#6-risks) defers it, and E19f's figures don't need it.
