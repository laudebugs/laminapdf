# 0010 — Platform adapter: one `Platform` interface, capability flags, no platform checks in UI code

- Status: Accepted (2026-10-31, when C2a's PR merges); amended 2026-11-04 by [ADR 0024](0024-app-shell-ux.md) (`ownsKeyboard`, `howToEnable`), 2026-11-09 by U2a (`canShare`, `shareText`) and by [ADR 0008](0008-desktop-shell.md) (`hasNativePrint` and `crossOriginIsolated` on desktop), 2026-11-10 by T5b (`positions`, `recent.reopen`'s `{ ask }`, `recent.add` giving the entry's id), 2026-11-11 by E1e (`SaveResult.file`), 2026-11-12 by D3a (`shellTakesDrops`), and 2026-11-15 by E2m (`canWriteDirectory`, `chooseFolder`, a zip through `saveAs`), and 2026-11-27 by E10c (`signatureLibrary`, `signatures`), and 2026-11-28 by E8i (`submitForm`, `canSubmitWithoutCors`), and 2026-11-30 by E10g (`trustStore`), and 2026-12-06 by E6h (`systemFonts`, `fonts`)
- Date: 2026-10-31

## Context

The same UI packages (`@laminapdf/ui`, `@laminapdf/viewer`, [ADR 0009](0009-web-client-architecture.md)) run in browsers and in the Tauri desktop app (ADR 0008, Round D), and later possibly on mobile (ADR 0025). The platforms differ in what they can do with files, windows, printing and storage ([web-frontend notes §6](../research/architecture/notes/web-frontend.md#6-offlinepwa-file-system-access-api-opfs-large-local-files-drag-and-drop); [research: the web client](../research/architecture/app-and-package-architecture.md#the-web-client-is-react-chrome-around-an-imperative-viewer-core)):

- **File pickers:** `showOpenFilePicker` / `showSaveFilePicker` are still not Baseline (Chromium only). Firefox and Safari have `<input type=file>`, drag and drop, and download-based saving. Safari 26 can write through a handle (`createWritable`) but has no pickers.
- **OPFS:** available in all three engines, including the worker-only `createSyncAccessHandle` (Firefox 111, Safari 15.2).
- **Opening from the OS:** installed PWAs get `launchQueue` file handling in Chromium only.
- **Desktop:** native dialogs, in-place saving, file watching, native printing, several windows and native menus.

If UI code asked "is this Tauri?" or sniffed the user agent, every feature would fork per platform and the web build would carry desktop paths. The research recommends a runtime adapter with capability flags (`canWriteInPlace`, `canWatchFiles`, `hasNativePrint`, `multiWindow`). The desktop todos already reference those names (D1b, D3a, D3b, D4a, D4c).

## Decision

### 1. The interface

`@laminapdf/ui` defines `Platform` and `Capabilities` in `src/platform/types.ts` (C4a). Each shell creates exactly one implementation at startup and passes it down through a `PlatformProvider`. The web shell uses `createWebPlatform()`; the desktop shell uses `createDesktopPlatform()` in `apps/desktop` (D2a).

```ts
export interface Platform {
  readonly capabilities: Capabilities;
  /** Why a false flag could become true here ("Install lamina to open files from your computer"),
   *  or undefined when this platform can never have it. Rule 2 hides or disables by it. */
  howToEnable(flag: keyof Capabilities): string | undefined;

  /** Ask the user for documents. Resolves to [] when the dialog is dismissed. */
  openFiles(options: { multiple: boolean }): Promise<PlatformFile[]>;
  /** Files dropped on the window or pasted (DataTransfer), normalised the same way. */
  filesFromDataTransfer(data: DataTransfer): Promise<PlatformFile[]>;
  /** Files the OS asked us to open (file handlers, "Open with", argv). Subscribe once at startup. */
  onOpenRequest(listener: (files: PlatformFile[]) => void): () => void;

  /** Save as a new file the user chooses (or a download). */
  saveAs(bytes: Uint8Array, suggestedName: string): Promise<SaveResult>;
  /** Overwrite the file `file` came from. Only when capabilities.canWriteInPlace and file.writable. */
  saveInPlace(file: PlatformFile, bytes: Uint8Array): Promise<SaveResult>;

  /** Print pages the viewer rendered, or the PDF itself where hasNativePrint. */
  print(job: PrintJob): Promise<void>;
  /** Plain text to the system clipboard (write only; lamina never reads the clipboard unasked). */
  copyText(text: string): Promise<void>;
  /** Text to the system's share sheet, where `canShare` (amended 2026-11-09). */
  shareText(text: string): Promise<void>;
  /** Open a URL outside the app, after the UI's own confirmation (C6b). http(s) and mailto only. */
  openExternal(url: string): Promise<void>;
  /** Make the one request a person confirmed in the submit dialog (E8i, amended 2026-11-28): `https:`
   *  only, no cookies or referrer, no redirect. Resolves with why a send failed; never rejects. */
  submitForm(request: SubmitFormRequest): Promise<SubmitFormResult>;

  /** Durable local storage: OPFS directory, small key-value metadata, persistence request. */
  readonly storage: PlatformStorage;
  /** Recently opened documents (metadata only; reopening needs capabilities.canReopenRecent). */
  readonly recent: RecentFiles;
  /** Where the reader stopped in each document, by its fingerprint (T5b). */
  readonly positions: ReadingPositions;

  /** Watch a file for changes on disk. Only when capabilities.canWatchFiles. */
  watch?(file: PlatformFile, onChange: () => void): () => void;
  /** Open a document in a new window. Only when capabilities.multiWindow. */
  openWindow?(file: PlatformFile): Promise<void>;
  /** The fonts on the computer: `list()` names each face and whether its licence allows embedding,
   *  `read(id)` its bytes (E6h, amended 2026-12-06). Only when capabilities.systemFonts. */
  readonly fonts?: SystemFonts;
}

export interface PlatformFile {
  readonly name: string;
  readonly size: number;
  /** Random access for the document worker (ADR 0009 §2): no whole copy. */
  read(offset: number, length: number): Promise<Uint8Array>;
  /** What the document worker opens, sent in the message body (structured clone, never the
   *  transfer list): a File or an OPFS/picker FileSystemFileHandle; undefined for URL sources. */
  readonly handle?: File | FileSystemFileHandle;
  /** True when saveInPlace can write back to this file. */
  readonly writable: boolean;
}
```

- **What `PlatformFile` carries:** a file's name and size are shown in the UI, but its contents only ever go to the document worker. `PlatformFile` carries no path on the web; on desktop, paths stay in the Rust process (ADR 0008).
- **`SaveResult`** is `{ saved: true, name, file? } | { saved: false, reason: "cancelled" }`. `file` (amended 2026-11-11 by E1e) is the file as saved, to read and save to next: read again after a write in place, since the one read before is stale, and the new file after a save dialog; a download gives none.
- **`PrintJob`:** the page range, a callback that renders pages at the print DPI, and the original bytes for native PDF printing (the desktop doesn't use them: it prints the rendered pages, [ADR 0008 §9](0008-desktop-shell.md#9-printing-the-engines-rasters-through-each-oss-print-api)).
- **`PlatformStorage`:**
  - `opfs()`, returning a `FileSystemDirectoryHandle` or `undefined`;
  - `get(key)`, `set(key, value)` and `delete(key)` for small metadata (IndexedDB on the web);
  - `persist()`, which requests persistent storage;
  - `clear()`, used by the settings page.
- **`RecentFiles`:** `list()`, `add(file, { pages })`, `remove(id)` and `clear()`, plus `reopen(id)` when `canReopenRecent`. The entries hold the name, size, page count, last-opened time, an opaque reopen token and whether one was kept (`hasHandle`). Never the bytes or a URL (ADR 0011 §3). (Page count and `hasHandle` added by C7b, 2026-11-09.) `reopen(id, { ask: false })` reads a file only where the browser kept the permission and never asks for it, since asking needs a click: start-up uses it (T5b). Entries also keep the document's `fingerprint`, and `add` gives the entry's id, so the caller can name it without listing again (T5b).
- **`SignatureLibrary`** (E10c): `list()` (newest first), `put(signature)` (adds, or replaces the one with its ID), `remove(id)` and `clear()`, over `SavedSignature` entries: a name, how it was made (`drawn`, `typed` or `image`), the picture's PNG or JPEG bytes and size, the strokes of a drawn one, and the time it was added. The newest 50 are kept. A signature image is not a key or a certificate (ADR 0020 §6 covers those), so `storage.clear()` leaves the library alone: the user removes signatures one by one or all at once from the signature dialog. Nothing in it leaves the device.
- **`ReadingPositions`** (T5b): `get(fingerprint)`, `set(fingerprint, entry)`, `remove(fingerprint)` and `clear()`. An entry is `{ view, pageCount, readAt }`, where `view` is opaque to the UI package (the app checks it on read). On the web it is the `positions` object store of the `lamina-pdf` IndexedDB database (version 2, indexed by `readAt`), trimmed to the newest 500 in each write's transaction, in memory where IndexedDB doesn't open. `storage.clear()` empties it too. The fingerprint is `"fp1:"` and a SHA-256 of the file's first revision (its head through the first `%%EOF` within 64 KiB), computed in the document worker, so a renamed copy and the file after an incremental update share it.

### 2. Capability flags and their web values

UI code **branches on these flags, never on the platform's identity**. Web values are **feature-detected once at startup** (no user-agent sniffing) and don't change during a session.

| Flag | Meaning | Web value | Desktop (D-rounds) |
| --- | --- | --- | --- |
| `canWriteInPlace` | `saveInPlace` can overwrite an opened file | `true` only when `showOpenFilePicker` and `FileSystemFileHandle.prototype.createWritable` both exist (Chromium); else `false` | `true` |
| `canSaveAsDialog` | `saveAs` shows a save dialog (else it downloads) | `true` when `showSaveFilePicker` exists; else `false` (download) | `true` |
| `canWatchFiles` | `watch` reports external changes | `false` | `true` |
| `hasNativePrint` | `print` uses the OS print dialog and prints with no browser headers, footers or margins (amended by [ADR 0008 §9](0008-desktop-shell.md#9-printing-the-engines-rasters-through-each-oss-print-api): the desktop prints the engine's rendered pages, not the PDF) | `false`: the web prints rendered pages from a hidden iframe (C6c) | `true` on macOS, Windows and Linux |
| `multiWindow` | `openWindow` exists | `false` (one document view per tab; a new tab is the browser's job) | `true` |
| `hasFileHandlers` | the OS can open files in the app (`onOpenRequest` fires) | `true` when `"launchQueue" in window` **and** the app runs installed (`matchMedia("(display-mode: standalone)")` or `window-controls-overlay` matches); else `false`. `"launchQueue" in window` alone only means the browser could, so the UI uses it for the "install to open files from your computer" hint (rule 2) | `true` |
| `canReopenRecent` | `recent.reopen` can read a file again without a picker | `true` only where file handles persist in IndexedDB (Chromium, with permission); else `false` | `true` |
| `hasOpfs` | `storage.opfs()` returns a directory, and workers can use `createSyncAccessHandle` | `true` when `navigator.storage.getDirectory` exists (all current engines); else `false` | `true` (the webview's) |
| `canPersistStorage` | `storage.persist()` can make storage durable | `true` when `navigator.storage.persist` exists | `true` |
| `hasNativeMenus` | the shell draws the menu bar; the UI hides its own overflow equivalents | `false` | `true` (D4b) |
| `canOpenUrl` | documents can be opened from an `http(s)` URL (range requests, ADR 0011 §2) | `true` | `true` |
| `crossOriginIsolated` | the threaded variant may run (ADR 0009 §5) | `self.crossOriginIsolated` (`false` in v0.1, which ships no COOP/COEP) | `false`: the desktop sends no COOP/COEP ([ADR 0008 §4](0008-desktop-shell.md#4-tiles-lossless-webp-over-the-lamina-scheme-512-px-single-threaded)) |
| `ownsKeyboard` | no browser sits around the app, so it may bind keys a browser keeps for itself (⌘W, ⌘[, F1; ADR 0024 §3) | `false` | `true` |
| `shellTakesDrops` | the shell takes files dropped on the window and opens them itself, so the UI's drop zone leaves drops alone and keeps paste ([ADR 0008 §10](0008-desktop-shell.md#10-opening-files-from-the-os)) | `false` | `true` |
| `canWriteDirectory` | `chooseFolder` asks for a folder and writes several files into it (the parts of a split); without it they save one by one, or as one zip | `showDirectoryPicker` exists | `false` until the desktop's own dialog (E2u) |
| `canShare` | `shareText` hands text to the system's share sheet (the selection's Share, UI/UX plan §5.3) | `typeof navigator.share === "function"` | `false` until the desktop platform implements it |
| `signatureLibrary` | `signatures` keeps the user's signature images on this device (E10c, [E10 plan §6](../plans/editor/e10-signatures.md#6-differences-between-the-shells)) | `true`: the `signatures` store of the `lamina-pdf` IndexedDB database, in memory for the session where it doesn't open ("stored in this browser only") | `true`, inherited from the web platform: the webview's same database, which lives in the app data folder |
| `canSubmitWithoutCors` | `submitForm` reaches any `https:` server, with or without its consent to cross-origin requests (CORS) (E8i, [ADR 0011 §3](0011-cloudflare-topology-and-privacy.md#3-the-v01-privacy-guarantees-testable) guarantee 3) | `false`: the request is a `fetch` from the page, which works only when the server sends CORS headers; else the submit dialog says "Not sent" and offers Export form data… | `false` until the main process sends the request ([E8m](../todos/ready/E8m-desktop-forms.md)); inherited from the web platform meanwhile |
| `trustStore` | signature validation can read the operating system's certificate store (E10g, [ADR 0020 §9](0020-signatures-and-crypto-backends.md#9-trust-stores)) | `false`: no store exists to read, so validation trusts only the anchors the caller gives it (the bundled EU Trusted Lists snapshot of ADR 0020 §9 is not built yet) | `false` until the desktop reads the OS store at the edge and passes its anchors in ([E10i](../todos/ready/E10i-platform-signers.md)); inherited from the web platform meanwhile |
| `systemFonts` | `fonts` lists the fonts on the computer and reads a face's bytes, for text added to a page ([E6h](../todos/ongoing/E6h-desktop-system-fonts.md), [Paper A01](../design/paper/add-edit-content.md#shared-decisions-for-the-area)) | `false`: a page can't list the fonts on the computer | `true`: the main process lists the faces in the OS's font folders, the list it serves the engines (ADR 0008 §5), and reads a face only if its `OS/2` `fsType` allows embedding |

### 3. Rules

1. **Capabilities, not platforms.** No package except the shell entry may import `@tauri-apps/*`, call `isTauri()` or read `navigator.userAgent` for behaviour. `apps/desktop` calls `isTauri()` once, in its entry (D2a). A lint check in `cargo xtask check ts` enforces this for `packages/*` (C4a).
2. **Disabled, not missing.** A control whose capability is `false` is hidden when the platform can never have it (no "watch" toggle on the web). It is disabled with an explanation when the user could change that, for example by installing the PWA or using a browser with pickers.
3. **One file contract.** Every way in (picker, drop, paste, OS open, recent, URL) produces a `PlatformFile`, and the viewer opens all of them the same way. The bytes go to the worker by range reads or a cloned `File`/handle, never through React state.
4. **Writing is gated twice.** `saveInPlace` requires both the capability and `file.writable`, and the save planner (ADR 0007) still decides the mode.
5. **Changing the interface.** A new method or flag is added to this ADR's tables in the same PR, with its web value. Desktop-only methods are optional members (`watch?`, `openWindow?`) with matching flags, so the web implementation never stubs behaviour it can't have. D2a may extend the interface this way.

## Consequences

- **The web build carries no desktop code paths**, and desktop features land by implementing the interface, not by editing components.
- **Tests:** UI tests can run against a fake `Platform` with any combination of flags, so every combination is testable in Vitest without a browser matrix (C4a).
- **Fewer features on some browsers:** Firefox and Safari users get downloads instead of in-place saves and no reopen-from-recent. The flags make that visible and explainable, not silently broken.
- **Some extra API surface:** each new platform ability needs a flag and an ADR table row, which is the price of keeping the UI single.

## Alternatives considered

- **`isTauri()` / user-agent checks in components.** The simplest at first. Rejected: platform forks spread through the UI, and desktop code ends up in the web bundle.
- **Separate UI packages per platform.** Rejected: the research's point of a shared UI (about 90 % of it) would be lost.
- **Feature detection inside each component.** Rejected: the logic gets duplicated and the answers can be inconsistent. Detection happens once, in the platform implementation.
- **Capabilities that change during a session** (re-detected live). Rejected for v0.1: installing the PWA reloads the app anyway, and fixed flags keep rendering predictable.
- **Passing paths or URLs around the UI.** Rejected: paths are a desktop security boundary (ADR 0008) and document URLs are private (ADR 0011). `PlatformFile` hides both.
