# @laminapdf/desktop

The desktop reader: `@laminapdf/ui`'s reader chrome around `@laminapdf/viewer` in a Tauri 2 window on macOS, Windows and Linux ([ADR 0008](../../docs/decisions/0008-desktop-shell.md)). Choose a file opens one PDF from the system's file dialog. A separate engine process parses and draws it, and restarts after a crash (todo [D2b](../../docs/todos/done/D2b-engine-process.md)). The engine's tiles reach the viewer over the app's own `lamina://` scheme (todo [D2d](../../docs/todos/done/D2d-tile-transport-and-first-document.md)). A locked document asks for its password. The app opens the PDFs the OS hands it: a double-click or "Open with", a second launch, Finder and the Dock on macOS, and files dropped on the window (todo [D3a](../../docs/todos/done/D3a-open-from-os.md)). The start window lists recent files, which also reach the OS's own recent lists, and a document whose file another app changes reloads at the same page (todo [D3b](../../docs/todos/done/D3b-recent-files-and-file-watching.md)). Text selection, search, links and thumbnails come later: the engine doesn't read text yet.

## Build, run and test

The Cargo workspace includes the app, so building it on Linux needs WebKitGTK and D-Bus (`cargo xtask doctor` checks for them):

```sh
sudo apt-get install libwebkit2gtk-4.1-dev libdbus-1-dev pkg-config
```

Without a GPU driver on Linux, set `WEBKIT_DISABLE_DMABUF_RENDERER=1` (ADR 0008 §7). macOS and Windows need nothing beyond the repository's toolchain: the app uses WKWebView and WebView2, which the OS provides.

The frontend imports the built viewer and UI packages, and the viewer is built over `@laminapdf/sdk` and its WebAssembly, so build them once, then run the app:

```sh
cargo xtask desktop-frontend                          # the WebAssembly, @laminapdf/sdk, the viewer, ui, tokens, fonts and icons
pnpm --filter @laminapdf/desktop run desktop:dev      # the engine and PDFium, then Vite on port 1420 and the app
pnpm --filter @laminapdf/desktop run desktop:build --debug --no-bundle   # what CI builds: target/debug/laminapdf-desktop
pnpm --filter @laminapdf/desktop test                 # the frontend's tests (Node, Tauri's IPC mocked)
pnpm --filter @laminapdf/desktop run typecheck:wasm   # the frontend's types, over the built viewer
cargo test -p laminapdf-desktop                       # the shell's tests and the capability guard
cargo xtask desktop-sidecar [--release]               # only the engine and PDFium (desktop:dev and desktop:build run it)
cargo xtask desktop-notices                           # target/desktop/THIRD_PARTY_NOTICES.md
```

`desktop:dev` and `desktop:build` merge `src-tauri/tauri.bundle.conf.json`, which bundles the engine binary (`src-tauri/binaries/`, Tauri's sidecar naming) and PDFium (`src-tauri/resources/pdfium/`); `cargo xtask desktop-sidecar` writes both, and Git ignores them. The base `tauri.conf.json` names neither, so plain `cargo build` and `cargo test` work on a fresh clone; documents then fail to open with `engine-start`, because no engine sits beside the app.

### End-to-end tests

WebdriverIO drives the app's e2e build through the WebDriver server it embeds, so no driver needs installing ([ADR 0008 §8](../../docs/decisions/0008-desktop-shell.md#8-test-strategy-per-os)). The scenarios share one app and run in a fixed order. `e2e` runs them, then four more runs, each a new launch of the app: one started with a PDF's path, as a double-click does, and four for the last session, which save it, bring it back, and check that nothing is kept, or brought back, with the switches off. Two scenarios need generated fixtures:

```sh
cargo xtask fixtures large-pdf --pages 1000 --out target/fixtures/1000-pages.pdf
cargo xtask fixtures large-pdf                                     # target/fixtures/1gb.pdf
pnpm --filter @laminapdf/desktop run desktop:build:e2e             # feature e2e + tauri.e2e.conf.json
pnpm --filter @laminapdf/desktop run e2e                           # every run (Linux: under dbus-run-session and xvfb-run)
pnpm --filter @laminapdf/desktop run cold-start                    # five launches, median time to the empty state
```

Each OS needs only what building the app needs. Linux adds `xvfb` for a display, a D-Bus session bus so a second launch can find the running app, and `WEBKIT_DISABLE_DMABUF_RENDERER=1` without a GPU driver: run `dbus-run-session -- xvfb-run pnpm --filter @laminapdf/desktop run e2e`. Windows needs the WebView2 runtime, which Windows 10 and 11 include, and no driver, since the app embeds its own. A failed scenario leaves a screenshot in `target/desktop-e2e/`. The first launch after a fresh build is slow on macOS while the OS checks the new binary, so run the scenarios again before trusting a first-run failure. A locked Mac screen stops WebKit's animation frames, so nothing draws and every scenario that waits for a page fails: run them with the screen unlocked.

### Opening from the OS

Every way the OS hands the app a file goes through `src-tauri/src/open.rs` ([ADR 0008 §10](../../docs/decisions/0008-desktop-shell.md#10-opening-files-from-the-os)). From a terminal, start the built app with a path, then start it again with another while it runs: the second process hands its file over and exits.

```sh
target/debug/laminapdf-desktop fixtures/golden/examples/invoice.pdf
target/debug/laminapdf-desktop fixtures/golden/examples/hello.pdf   # opens in the first app
```

File associations exist only in an installed bundle. `bundle.fileAssociations` registers the app for PDFs as an alternate handler, never the default, and `src-tauri/linux/laminapdf.desktop` passes the files (`%F`) on Linux. [`e2e/MANUAL-OPEN.md`](e2e/MANUAL-OPEN.md) builds a dev bundle per OS and lists the checks WebDriver can't make: Finder, Explorer, the Dock and a real drag.

### Recent files and files that change on disk

The main process records each document as it opens, in `recent.json` in the app's config folder and in the OS's list: the Dock and File ▸ Open Recent on macOS, the taskbar's Jump List on Windows, and `recently-used.xbel` on Linux ([ADR 0008 §11](../../docs/decisions/0008-desktop-shell.md#11-recent-files-and-files-that-change-on-disk)). It also watches each open document's folder and reloads a file another app saved, once the change has settled. To see a reload, open a PDF and copy another one over it:

```sh
cp fixtures/golden/examples/hello.pdf /tmp/watched.pdf
target/debug/laminapdf-desktop /tmp/watched.pdf
cp fixtures/golden/examples/invoice_from_json.pdf /tmp/watched.pdf   # the window reloads: 2 pages
```

Settings (in the More menu) has a switch for each: Remember recent files and Reload files that change on disk, and a Clear recent files button. Its other sections are Appearance, Updates, Privacy, About and, on Linux, Graphics; the `settings` scenario checks each with axe. The config folder is `~/Library/Application Support/com.laminapdf.desktop` on macOS, `%APPDATA%\com.laminapdf.desktop` on Windows and `~/.config/com.laminapdf.desktop` on Linux; e2e builds use `com.laminapdf.desktop.e2e`. [`e2e/MANUAL-OPEN.md`](e2e/MANUAL-OPEN.md) lists the checks of each OS's own recent list.

The engine runs sandboxed on every OS ([ADR 0008 §5](../../docs/decisions/0008-desktop-shell.md#5-sandboxing-per-os)): it can't open files, use the network or start processes. It gets the system's fonts from the main process, which lists them once at start-up. To see whether a problem comes from the sandbox, turn it off in a debug build and try again:

```sh
LAMINA_PDF_ENGINE_SANDBOX=off pnpm --filter @laminapdf/desktop run desktop:dev
cargo run -p laminapdf-desktop-engine --features selftest -- --sandbox-selftest   # what the sandbox blocks, probe by probe
cargo build -p laminapdf-desktop-engine --features seccomp-trap                  # Linux: name a system call the filter refuses
```

The log names each engine's sandbox layers (`engine 4242 is ready; sandbox: seatbelt`) and says `off` when the variable is set. A release build ignores the variable, so a user's environment can't turn the sandbox off, and the main process refuses an engine that reports a layer missing. On Linux the seccomp filter kills an engine that makes a system call it doesn't expect; the log then says `sandbox violation: SIGSYS`, and a `seccomp-trap` build also prints which call it was.

To measure the engine on a large file:

```sh
cargo xtask fixtures large-pdf                        # target/fixtures/1gb.pdf: 20,000 image pages
cargo build --release -p laminapdf-desktop-engine
cargo run --release -p laminapdf-desktop-engine --example measure -- \
    --engine target/release/laminapdf-desktop-engine --file target/fixtures/1gb.pdf --tiles 200
```

### Windows and tabs

Each window holds tabs, one per open document; the tab strip shows from the first tab, so opening a second moves nothing below it, and tabs fade in and slide to new places as they open, close and move. Opening a file adds a tab to the frontmost window (Settings › Files can open each file in its own window instead), and opening a file that is already open shows its tab. Rust makes every window (`src-tauri/src/windows.rs`, labels `main` then `doc-1`, `doc-2`, …) and knows which window owns each document. The tabs themselves (their order, the shown one, each one's view) live in the webview (`src/tabs/`). Each window has its own engine, so moving a tab to another window reopens its document in that window's engine, keeping its password, page and zoom.

Dragging a tab moves it too. Dragged along the strip, a tab reorders the tabs, and an accent bar marks where it will go. Dropped on another window, it moves there. Dropped outside every window, it opens in a new window under the cursor. Escape cancels the drag.

The strip drives the drag with pointer events (`packages/ui/src/reader/tab-drag.ts`), not HTML5 drag and drop, which doesn't work on Windows while Tauri replaces WebView2's drop handler to take dropped files, and which shows a "not allowed" cursor elsewhere. The tab captures the pointer, so its release arrives even outside the window; the cursor reads `grabbing` while it is over the window the tab comes from. Rust decides where a tab dropped off the strip goes from the OS's cursor and window positions (`src-tauri/src/tab_drag.rs`), because a webview can't read a drop that lands in another window ([ADR 0008 §2](../../docs/decisions/0008-desktop-shell.md#2-process-model-a-main-process-that-owns-files-and-a-sandboxed-engine-per-window)). The e2e scenario `tab-drag` drags with WebDriver's pointer actions and places the cursor Rust reads with `e2e_place_cursor`, since WebDriver never moves the OS's cursor. To measure the engines with documents spread over windows:

```sh
cargo run --release -p laminapdf-desktop-engine --example windows -- \
    --engine target/release/laminapdf-desktop-engine \
    --pdfium apps/desktop/src-tauri/resources/pdfium --files fixtures/golden/examples
```

Add `#raw` to the window's address (in the dev tools) to fetch tiles as raw RGBA instead of WebP, which ADR 0008 §4 keeps for diagnosis.

### The last session

When Lamina PDF starts, the windows and tabs it had when it last quit come back: each window at its size and place, each tab at its page and zoom ([ADR 0008 §11](../../docs/decisions/0008-desktop-shell.md#11-recent-files-and-files-that-change-on-disk)). Only each window's shown tab opens at once, and the others open when first shown, so a session of many large files starts fast. On macOS a bookmark finds a file that moved. A file that can't be found comes back as a tab marked in the strip, and the tab offers Locate…. The main process keeps the session in `session.json` in the app's config folder (`src-tauri/src/session/`) and writes it every 30 seconds while it changes and when the app quits. The webview gets each tab as a token and a name, never a path. `tauri-plugin-window-state` keeps the windows' sizes and places, saved with the session, so a crash keeps them too.

After a restore, each window's notice says how many tabs came back and how many files are missing. The notice goes away when you dismiss it, turn a page or choose another tab (`src/tabs/restore-notice.ts`). Locate… asks first when the chosen file's size or date differs from the one the session recorded (`src-tauri/src/session/locate.rs`).

Settings › Files has "Reopen last session", on by default. The session lists the same files as the recent list, so it is kept only while "Remember recent files" is on too: turning either off deletes `session.json`. "Clear recent" empties the recent list and leaves the session.

### A window, not a web page

The window behaves as a native one (motion plan §5):

- **Its frame matches the theme.** Before the webview paints, the window shows Paper's `ground` for the OS's light or dark (`src-tauri/src/windows.rs`), and `index.html` asks the webview for the same, so a dark window never opens on a white frame.
- **The chrome stays still.** The page doesn't bounce past its ends, the chrome's labels can't be selected, and right-clicking the chrome shows no webview menu (Back, Reload, Inspect Element). Everything else, the document, the reader view, dialogs, notices and fields, keeps its menu and selection (`src/app.css`, `src/window-state.ts`).
- **An inactive window looks it.** The bars' text and icons turn muted while another window has the focus.
- **Motion follows the system, or Settings.** Settings › Appearance and accessibility › Motion reduces motion in every window; it is kept with the other preferences in `preferences.json`. Each OS's webview reads the system's reduce-motion setting itself, except WebKitGTK under Wayland, which misses GNOME's "Reduce animations" (GTK issue 5813). On Linux the main process reads it through `gsettings` (`src-tauri/src/motion.rs`, the `system_motion` command) whenever a window comes to the front, and `src/motion.ts` sets `data-motion="reduce"` on the page.

### Native menus

The menus (Paper [S03](../../docs/design/paper/desktop-shell.md#s03-native-menus)) come from the command registry, so a menu item's title and keys are the palette's and the shortcut help's:

- `src/menus/layout.ts` lists which commands each menu holds, in order, by id; nothing else. The words that aren't a command's title (the menus' names, Open recent's) are in its `MENU_WORDS`.
- `src/menus/menus.ts` reads each command's title and its menu keys (`menuAccelerator` in `@laminapdf/ui`: the first binding that holds Ctrl, Alt or ⌘, or is a function key) into `src-tauri/menus.json`. Run `pnpm --filter @laminapdf/desktop menus` after changing the layout or a command's title or keys; `test/menus-json.test.ts` fails while the file is out of date.
- `src-tauri/src/menu.rs` embeds the file and builds the menus for the OS it runs on. macOS has one menu bar, with the app menu. Windows and Linux show the same menus in every window, with Settings at the end of Edit, Quit in File and About in Help. Quit is the app's own command on every OS, so a window with unsaved edits asks first: macOS's own Quit would end the app without asking. The snapshots in `src-tauri/tests/menus/` show both (`LAMINA_UPDATE_MENUS=1 cargo test -p laminapdf-desktop menu` writes them).
- Each window reports which of the menus' commands it can run now (`menu_state`), and the menus show the focused window's. Choosing a command sends it to that window (`menu://command`), which runs it through its registry. Rust does the rest: the OS's own items, the window list, Open recent's files and the Help menu's links.
- A key press can reach a command through the web view's shortcut and the menu's accelerator. The desktop's registry (`src/menus/echo-registry.ts`) runs it once.

The end-to-end scenarios choose menu items with `e2e_menu_click` and read the menus with `e2e_menu_snapshot`, since WebDriver can't reach the OS's menus. WebDriver's key presses reach the web view only, never a menu's accelerator, so whether one press runs a command once is checked by `EchoRegistry`'s unit test, not end to end.

### Editing

View › Rotate page right and Rotate page left turn the page you're viewing. Edit › Undo and Redo undo and redo a rotation, from the menu or with ⌘Z and ⇧⌘Z (Ctrl+Z and Ctrl+Y elsewhere). While a text field has the focus, Undo and Redo are the field's.

The engine process makes each edit. It applies the change to its copy of the document, writes the edits as a revision appended to the file, and reopens PDFium over the file and that revision, so the pages show the change. If any step fails, the engine takes the change back, and the pages stay as they were (`crates/laminapdf-desktop-engine/src/edit.rs`).

The webview keeps the history: each step's name, its pages, and how many steps aren't saved (`src/engine/desktop-edits.ts`, over `@laminapdf/viewer`'s `edit-history`). It keeps one history per document, so switching tabs keeps it. When the engine restarts, the webview makes the edits again in the new engine.

While a document has unsaved edits, the window's title starts with "•", and closing its tab, closing the window or quitting asks first, offering to save. The window reports which of its documents have unsaved edits to the main process (`set_unsaved`), which holds back a close or a quit and asks the window (`src-tauri/src/unsaved.rs`).

Each window's engine holds its own edits, so a tab with unsaved edits can't move to another window yet: undo them to move it.

File ▸ Document properties… opens the web reader's Properties dialog. When it opens, the engine reads the document's facts, metadata and XMP packet in one call, with the edits made so far (`GetProperties`, `crates/laminapdf-desktop-engine/src/properties.rs`), since only the engine parses. The facts take a pass over every object, so the engine keeps them until an edit or a save changes the document. That pass also waits behind the tiles already queued for the screen. On the Description and XMP tabs, Apply makes the changes one step of the edit session, which File ▸ Save then writes in place. An encrypted document shows the facts alone, because the engine can't edit it (`src/properties.tsx`).

Edit mode adds text, pictures and shapes to the page, edits the text and paths the page already draws, and adds page marks: watermarks, headers and footers, and Bates numbers. It is the web reader's mode, from `@laminapdf/content`, mounted over the window's engine (`src/content.tsx`). The engine lays out each text box and answers the mode's reads from its copy of the document, with the edits made so far. Unlike the web reader, the desktop shows no list of the standards a file claims, so the mode offers no Fix it. A picture comes from the toolbar's picker, dropped from Finder, Explorer or a file manager, or pasted with ⌘V or Ctrl+V. The webview sees neither the drop nor the paste, so the main process reads the picture and hands the webview its bytes (`src-tauri/src/pictures.rs`, `src/pictures.ts`). The webview converts a kind the core can't read, such as GIF, WebP or HEIC on macOS, to PNG. Each change is one step of the edit session, which File ▸ Save writes in place.

The font picker lists the fonts on the computer, one entry per family, after the bundled ones: under "On this Mac", "On this PC" or, on Linux, "On this computer". The main process lists them once at start-up, the same list it serves the engines, and reads a face's bytes only when a person picks it (`src-tauri/src/fonts.rs`, `src/platform/fonts.ts`). The webview never learns a path. A font whose licence forbids embedding it (its `OS/2` `fsType`), or one too big to use, is listed but greyed out; the main process refuses to read the first.

### Saving

File ▸ Save (⌘S or Ctrl+S) writes the document's file in place, and File ▸ Save as… (⇧⌘S or Ctrl+Shift+S) writes a new file, which the document reads and saves to from then on. Like the web reader, a save plans first and asks before removing signatures or breaking a standard the file claims (`src/saving.tsx`).

No file's bytes pass through the webview. The engine writes the save and keeps the output, and the main process reads it in parts and puts it in place (`src-tauri/src/save/`):

- **An incremental save** appends only the new revision to the file, so a large file isn't copied. If the write fails, the file is cut back to its old length.
- **A full rewrite** goes to a temporary file beside the original, which is renamed over it once complete. The new file keeps the old one's permissions, and a read-only file is refused.

The engine takes the written file as the document's saved one only after the write worked, so a failed save leaves the edits unsaved and the file as it was. After a save, a restarted engine opens the saved file and makes only the later edits again.

While a window saves, the watcher holds off looking at the file. It then takes the written file as the one that window's document reads, so a save never reloads its own document. Another window showing the same file reloads it, as it would after any outside change.

When another app changes the file of a document with unsaved edits, the window asks instead of reloading. Reload drops the edits and shows the other app's version, Save as… keeps both, and Overwrite replaces the other app's version with a full rewrite. A save that finds the file changed asks the same question. To tell, the main process compares the file's size, modification time, identity and a hash of its ends with what the document last read. It checks again just before it writes, so a change made during the save stops it.

Overwrite needs the bytes the edits build on. After an editor's atomic save, macOS and Linux still read the old file through the handle the document holds, so Overwrite works. A file written in place has lost those bytes. So has a replaced file on Windows, where the app reads documents by path. In both cases Overwrite says it can't save, and Reload or Save as… remain.

### Updates

The app updates itself from the update Worker (`apps/updates`, [ADR 0014](../../docs/decisions/0014-desktop-distribution.md); Paper [S06](../../docs/design/paper/desktop-shell.md#s06-updates)). `src-tauri/src/update/` checks 10 s after start and then once a day, plus or minus half an hour, at `https://updates.laminapdf.com/{channel}/{{target}}/{{arch}}/{{current_version}}`. It sends the anonymous install ID only as the `Lamina-Install-Id` header. A new version downloads in the background, and the updater plugin checks its signature against the release public key in `tauri.conf.json` before calling it ready. It installs when the app quits, or at once with Restart to update.

- `settings.rs` keeps the Automatic updates switch, the channel, the last check and the install ID in `updates.json`.
- `policy.rs` reads what an administrator set through `crates/laminapdf-desktop-os`: `HKLM\Software\Policies\Lamina` on Windows, a configuration profile's forced `UpdateChannel` and `DisableUpdates` on macOS, `/etc/lamina/policy.json` on Linux. A Linux `.deb` or `.rpm` install (no `APPIMAGE` in its environment) and a Windows MSI install never update themselves. The MSI marks its install with `HKLM\Software\Lamina\InstallFlavour = msi` (`src-tauri/windows/registry.wxs`); the per-user NSIS installer is the one the updater serves.
- `plan.rs` decides each check, and makes no request while updates are off. The webview can call only the `update_*` commands, so it can't point the updater anywhere or read the ID.
- `src/updates.tsx` is Settings › Updates and the status bar's "Update ready". Help › Check for updates… (the app menu on macOS) opens that section and checks.

A development build checks the production Worker's beta channel, which offers nothing to a version newer than every release.

#### The update test

`.github/workflows/desktop-update-e2e.yml` installs `0.0.1` on macOS, Windows and Linux (AppImage), then checks two things. First, the app refuses a `0.0.2` bundle with one byte changed and stays on `0.0.1`. Second, the real `0.0.2` installs and the app restarts as `0.0.2`. On pull requests the update Worker runs on the runner under `wrangler dev`. On `main`, every night and by hand, the test uses the deployed staging Worker and its bucket. `e2e/update/update-test.ts` runs the test. It also checks that every request sent the install ID in the header and never in the URL.

Both versions come from one run, signed with a throwaway updater key that `.github/actions/desktop-update-builds` makes. In `e2e` builds, `src-tauri/src/update/e2e.rs` works only when the app's config folder holds `update-test.json`, which names a server and a report file. The app then asks that server on the `staging` channel, checks at once, and installs as soon as an update is ready. Each step goes to the report file. Plain HTTP to the local server comes from a `--config` override; no committed configuration allows it.

To run the test on your machine, run the action's steps from the repository root (`$RUNNER_TEMP` stands for any empty folder). Then run:

```sh
UPDATE_TEST_OLD=<0.0.1's .app, installer or AppImage> UPDATE_TEST_NEW=<0.0.2's updater bundle> \
  node apps/desktop/e2e/update/update-test.ts
```

The test installs and launches the app. On Windows, it installs for your user under `%LOCALAPPDATA%\Lamina PDF`.

### Releases

`.github/workflows/desktop-release.yml` builds and publishes the app: nightlies every night, staging trials by hand, and beta releases from `desktop-v*` tags. The release runbook, [Cutting a release](../../docs/guidelines/desktop-release.md#6-cutting-a-release), has the steps. The workflow's builds merge up to three more configs over `tauri.bundle.conf.json`:

- `tauri.release.conf.json` bundles the third-party notices (`cargo xtask desktop-notices --bundle`: the Rust crates, the npm packages and the fonts), which Help ▸ View licences opens in the OS's text viewer. A development build bundles none, so the item does nothing.
- `tauri.nightly.conf.json` (nightlies only) puts the nightly updater key in nightlies, so they update only to nightlies.
- A config the workflow writes sets the version and turns on the updater's bundles.

`tauri.macos.conf.json`, `tauri.windows.conf.json` and `tauri.linux.conf.json` name each OS's bundles, which Tauri merges on its own: the `.dmg`, NSIS and MSI, the AppImage, `.deb` and `.rpm`. A nightly passes `--bundles` without the MSI and the `.rpm`, whose formats refuse a `-nightly` version.

### Crash reports

A crash leaves a report on this computer, and the report leaves only with the user's consent ([ADR 0014 §10](../../docs/decisions/0014-desktop-distribution.md#10-crash-reports); Paper [S08](../../docs/design/paper/desktop-shell.md#s08-crash-recovered)). Sending is off until the user says otherwise: the app asks once, after the first crash, and Settings › Privacy turns it on or off.

- **Where crashes come from.** The main process's panic hook keeps a report at once, and the next launch asks about it in a dialog. The engine's panic hook sends the main process its panic's summary (`FromEngine::Panic`) and aborts. The supervisor then reports how the engine ended, with that summary, and the window asks in its notice. The webview hands its uncaught errors to `report_ui_error`.
- **What a report holds.** `src-tauri/src/crash/report.rs` builds it from an allow-list matching `apps/updates/schemas/crash-report.schema.json`, and `scrub.rs` takes paths, `file:` URLs, document names, e-mail addresses and long numbers out of its free text. A page error keeps only its type, from a fixed list, and its frames: bundle file, line, column and scrubbed function name.
- **Where it waits.** `queue.rs` keeps reports in the app's data folder, in `crashes/held/` until the user lets one go and in `crashes/outbox/` until the Worker takes it: ten at most in each, none past 30 days.
- **How it goes.** `upload.rs` posts it to `https://updates.laminapdf.com/crash` with its own reqwest-over-rustls client, built as the updater's is. It never sends the install ID. While the Worker can't be reached, it tries again after a minute, then at longer waits up to an hour.

The e2e build reads the endpoint from `LAMINA_PDF_CRASH_ENDPOINT`. Its `e2e_crash_engine_panic`, `e2e_crash_engine_segv` and `e2e_crash_main_panic` commands force each kind of crash. For the first, the engine is built with `cargo xtask desktop-sidecar --e2e` and panics with the test's message; `e2e/wdio.crash.conf.ts` runs the crash scenario against a local stand-in for the Worker.

### Graphics on Linux

WebKitGTK leaves some windows blank or draws them slowly, mostly with NVIDIA's own driver under Wayland. Settings › Graphics, shown on Linux only, picks the workarounds the app starts with (`src-tauri/src/graphics.rs`):

| Choice | Sets |
| --- | --- |
| Automatic (default) | nothing; on NVIDIA's driver under Wayland, `WEBKIT_DISABLE_DMABUF_RENDERER=1` and `__NV_DISABLE_EXPLICIT_SYNC=1` |
| Compatibility | `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
| Safe mode | that, and `WEBKIT_DISABLE_COMPOSITING_MODE=1` (slower; the last resort) |

WebKitGTK reads these once, as it starts, so a change takes effect at the next start, and Settings offers Restart now. The app doesn't call `set_var`: when its environment isn't the one the choice needs, it runs itself again in place (`exec`, same process ID) with it. It never changes a variable you set yourself, and it names the ones it set in `LAMINA_GRAPHICS_ENV`, so choosing Automatic again removes them. To check what a running app has, read `/proc/<pid>/environ`.

- **Can't reach Settings?** Start it with `laminapdf-desktop --safe-graphics` (or the AppImage with the same flag) for Safe mode until you quit it.
- **It closes as it starts:** when two starts in a row end within 10 s, the next one switches Automatic to Compatibility and saves it, says so once at start, and Settings › Graphics says why. A second launch that hands its files to the running app doesn't count. End-to-end builds have no such guard, since the tests start and stop the app within seconds.

## How it fits together

```text
 webview (src/)                     main process (src-tauri/)               engine process
 ─────────────                      ─────────────────────────               ──────────────
 @laminapdf/viewer                  commands: open_dialog,                  laminapdf-desktop-engine
   └ DesktopEngineClient ─invoke──▶   unlock_document, cancel_tiles … ─┐      parses and renders
       fetch lamina://localhost/ ──▶ scheme handler: checks the URL,   ├─▶  (stdin/stdout frames,
         tile/{doc}/{page}?…          the window owns the doc ─────────┘      laminapdf-desktop-
       ◀── WebP tile ───────────────  encodes the engine's RGBA  ◀────────    protocol)
       ◀── engine://restarted ─────   restarts a crashed engine             reads ranges of the
                                      answers its range reads ──────────▶   file over the pipe
```

- **`src/main.tsx`** loads the design tokens (`@laminapdf/tokens`), fonts and component styles, creates the desktop `Platform`, and renders the app. It is the only module that asks about its surroundings: whether it runs inside Tauri (`isTauri()`; `cargo xtask check ts` refuses the call anywhere else) and whether shortcuts show ⌘ or Ctrl.
- **`src/platform/desktop.ts`** is the desktop `Platform` (ADR 0010). It starts from the web platform, which works in any webview, and sets the capability flags the desktop shell adds. `ownsKeyboard` turns on the shortcuts a browser would keep, such as ⌘− and ⌘W. `recent` (`recent.ts`) and `watch` go through the main process. `saveInPlace` rejects with `NotYetSupportedError`: the window saves through the main process instead (`src/saving.tsx`), so the file's bytes never reach the webview. `print` rejects too: it is the web reader's path, and the desktop prints from the main process (below).
- **`src/app.tsx`** puts the reader's top bar, home screen, the document's view and status bar in the window, with the command palette (⌘K or Ctrl+K), the password dialog, the failure page, the repaired-file notice and the "Document process restarted" toast; **`src/app-info.ts`** calls `app_info`, whose version the status bar shows. **`src/recent.tsx`** is the start window's recent list, **`src/settings.tsx`** the Settings dialog with its Files and Appearance and accessibility sections, and **`src/file-changes.tsx`** shows a reloaded document in place, or the strip for a file that was moved or deleted.
- **`src/print.tsx`** handles File ▸ Print… (⌘P or Ctrl+P). It calls `print_document` with the document shown and the page on screen, which the dialog offers as "Current page" on Windows and Linux. While pages spool, the status bar shows how many were sent and a Cancel printing button that calls `cancel_print` (GTK's own window on Linux). Reading goes on meanwhile.
- **`src/engine/`** is the viewer's engine on the desktop. `desktop-engine-client.ts` is `DesktopEngineClient`, the `ViewerEngine` that `@laminapdf/viewer` draws from, as it draws from `ViewerClient` on the web. It fetches each tile from `lamina://localhost/tile/{doc}/{page}?…` (`http://lamina.localhost/…` on Windows; `tile-url.ts` builds the address), decodes the WebP, and closes a tile that lands after its render was aborted or its document went. An aborted render's ticket goes to `cancel_tiles`, so the engine skips it. The engine's restart events become the viewer's `restarted`, which redraws the pages on screen. `open.ts` holds the open dialog's files and the reader's opener, which shows a document or unlocks it first. `tauri-shell.ts` is the Tauri side the client runs on; the tests pass Tauri's mocks.
- **`src-tauri/`** is the Rust crate `laminapdf-desktop`, a member of the Cargo workspace. `src/lib.rs` builds the app and its main window; `src/commands.rs` holds the commands the webview may call; `src/error.rs` holds `DesktopError`, which reaches the UI as `{ kind, message }`.
- **`src-tauri/src/open.rs`** opens what the OS asks: the command line, a second launch (`tauri-plugin-single-instance`, the first plugin registered), macOS's `RunEvent::Opened` and drops on the window. `route_open` queues the paths until the webview calls `take_pending_opens`, then opens each request's last path, in order, in the window's engine and sends `open://document` with its id and name. `src/engine/open.ts`'s `listenForOsOpens` shows each in turn, and the app shows the drop overlay from `open://drag-enter`.
- **`src-tauri/src/opened.rs`** handles every open from a path, whether it came from the dialog, the OS or the recent list: the window's engine opens the file, `recent.rs` and the OS's list record it (through `crates/laminapdf-desktop-os`, the edge crate that holds the FFI), and `watch/` watches it. `prefs.rs` keeps the two switches in `preferences.json`, and `store.rs` writes both JSON files atomically.
- **`src-tauri/src/session/`** keeps the last session. `track.rs` holds what each window reported through `session_tabs` and turns it into `session.json` (`mod.rs`); `restore.rs` plans the windows to make again at launch, each tab as a token its window takes with `take_session_tabs` and opens with `session_open`; `app.rs` saves every 30 seconds and on quit, and deletes the file when the preferences stop keeping it. `src/tabs/window-tabs.ts` reports the tabs and restores them, and `src/file-changes.tsx` shows a restored tab whose file is gone.
- **`src-tauri/src/watch/`** watches each open document's folder with `notify`. `stamp.rs` decides when a change has settled; `mod.rs`'s thread waits for it and asks `app.rs` to reload, which opens the changed file as a new document, closes the old one and sends the window `document://reloaded`, `document://missing` or `document://unreadable`.
- **`src-tauri/src/engine/tiles.rs`** answers the `lamina://` scheme (ADR 0008 §4). It parses the tile's address strictly, takes the window from the webview that asked (never from the address), has the window's engine draw the tile, checks the pixels against the size asked for, and sends them as lossless WebP, or raw RGBA when the address has no `fmt`. A failure answers `{ kind, message }` with a status the client maps back.
- **`src-tauri/src/engine/`** runs documents in the engine process (ADR 0008 §2). Each window gets its own engine, `crates/laminapdf-desktop-engine`, started on its first document and sandboxed (`crates/laminapdf-desktop-sandbox`). The main process opens each file read-only and answers the engine's range requests with positioned reads (`bytesource.rs`), so neither the webview nor the engine ever sees a path. `documents.rs` maps each document to its file, its window and its kept password, and keeps each window's engine away from other windows' documents. When an engine crashes or stops answering, the protocol crate's supervisor starts a new one, and `mod.rs` reopens the window's documents, unlocking encrypted ones with the kept password (`secret.rs`). The window then gets `engine://restarted`, which says whether each document is open, locked or closed; a document that fails to reopen, or kills the new engine, is closed. A fourth crash within 60 s sends `engine://failed` instead.

## Printing

File ▸ Print sends the document through the OS's own print path. The main process never hands the PDF to the OS and never parses it: the sandboxed engine renders every page, and the main process moves its pixels to the printer.

1. The OS's print dialog opens: AppKit's panel on macOS, `PrintDlgExW` on Windows, GTK's dialog on Linux. It offers the printer, the pages (all or a range, and the current page on Windows and Linux), copies, and two-sided printing where the driver offers it.
2. For each page chosen, the main process asks the window's engine for the page at 300 dpi (lower for a page too wide to render at 300) with the print intent, one band of up to 16 MiB at a time (`RenderPrintBand`), and checks each band's stated size against its byte length.
3. `laminapdf-desktop-os` draws each band into the OS's job, on paper of the page's size and orientation, from the paper's corner, with no margins: a Core Printing session on macOS, GDI on Windows, cairo in `GtkPrintOperation` on Linux.

On macOS and Windows the pages spool on a worker thread, and the status bar shows their progress with Cancel. Each page prints at its actual size; on Windows, a driver that substitutes other paper leaves the page's shape intact. GTK prints only from the main thread, so on Linux GTK shows its own progress window. Cancel stops before the next band and drops the one the engine is drawing.

Known limit: on macOS, a document of mixed page sizes prints every page on the job's paper, in its own orientation ([#626](https://github.com/laudebugs/laminapdf/issues/626)). Uniform documents print right.

Tests: `crates/laminapdf-desktop-os/tests/print_to_file.rs` prints pages of four sizes through the real OS path to the OS's PDF printer on macOS and Windows. The e2e scenario `print` prints fixtures through the whole app (`e2e_print_to_file`) and reads the result back in the engine. A physical printer is a manual check: [`e2e/MANUAL-PRINT.md`](e2e/MANUAL-PRINT.md).

## Security baseline

ADR 0008 §6 sets these rules, and every later todo keeps or tightens them:

- **The webview gets no plugin permissions.** The dialog, log, opener and updater plugins are for Rust's use. The webview may call only the app's own commands, each allowed by name in `src-tauri/capabilities/main.json` (today `allow-app-info`, `allow-open-dialog`, `allow-unlock-document`, `allow-page-info`, `allow-cancel-tiles`, `allow-close-document`, `allow-take-pending-opens`, the four `allow-recent-*` and `allow-preferences`, `allow-set-preferences`), plus `core:event:allow-listen` and `allow-unlisten` for the engine's, the open requests' and the file changes' events; not `core:default`. The webview names documents and recent files by id, never by path. Tauri itself sends dropped files' paths to the webview's `tauri://drag-*` events, which the app doesn't listen to, and no command opens a path the webview names, so the webview can see a dropped path but can't open it.
- **The capability guard checks the files.** `src-tauri/tests/capabilities.rs` fails on a `shell:`, `fs:`, `http:`, `dialog:`, `process:`, `opener:`, `log:` or `updater:` permission, on a capability file missing from `app.security.capabilities`, and on an `e2e` capability outside `tauri.e2e.conf.json`.
- **A window reads only its own documents.** The tile scheme takes the window from the webview that asked, and every command checks the document belongs to the calling window.
- **A password is typed once.** `unlock_document` moves it into memory that is wiped when dropped as soon as it arrives; the main process keeps it for restarts and never logs it.
- **The CSP allows the app's own files plus the tile and IPC schemes.** `tauri.conf.json` allows no inline script, no other web origin, and no frames. `withGlobalTauri` is off and the prototype is frozen.
- **The main process never parses a PDF.** It links only the protocol crate, and CI's `desktop` job fails if `cargo tree` shows the parser, the renderer or PDFium under `laminapdf-desktop`. It only hashes raw bytes: the first 64 KiB for the fingerprint, and the first and last 64 KiB to notice a change.
- **Release builds have no test code.** The test commands (`debug_kill_engine`, `e2e_queue_pick`, `e2e_interactive`) and the WebdriverIO plugins exist only with the Cargo feature `e2e`, and only Vite's `e2e` mode bundles `e2e/probe/probe.ts`; CI checks the built app and its bundle hold none of them.

Tauri writes `src-tauri/gen/` on every build, and Git ignores it.
