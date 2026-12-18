# Plan: desktop PDF reader (`apps/desktop`)

- **Status:** Draft
- **Date:** 2026-10-28
- **Builds on:** [architecture plan](architecture.md) Round D (ADRs 0008, 0014; spike `desktop-ipc`) and the [architecture research report](../research/architecture/app-and-package-architecture.md) (Tauri and distribution sections, [desktop notes](../research/architecture/notes/desktop-shell.md))
- **Depends on:** [web-app.md](web-app.md) Rounds C2–C4 (`laminapdf-render`, `@laminapdf/viewer`, `@laminapdf/ui`, `Platform` adapter)
- **UI/UX:** [ui-ux.md](ui-ux.md) (layout, modes, command registry; native menus in D4b are generated from it)
- **Roadmap:** [roadmap.md](roadmap.md)

## 1. Goal

A native **PDF reader for macOS, Windows and Linux** built with Tauri 2. It reuses the web reader's UI packages, links the Rust core natively (no WASM), opens very large files via memory mapping, and updates itself from a Cloudflare Worker backed by R2. It has feature parity with the [web reader](web-app.md) plus what only a desktop app can do well: file associations, multi-window and tabs, native menus, in-place file watching, native printing and giant files. It is the second shell of the [editor](full-editor.md).

## 2. Scope and non-goals

**In scope (Rounds D1–D7)**

- Everything in the web reader's scope ([web-app §2](web-app.md#2-scope-and-non-goals)).
- File associations for `.pdf`, "Open with", drag onto the dock/taskbar icon, single-instance forwarding of paths.
- Recent files (OS recent documents plus an in-app list), reopen last session.
- Multiple windows and tabs, tab drag between windows.
- Native menus (macOS app menu, Windows/Linux menu bar) with the shared shortcut map.
- Large files (1 GB+) via positioned reads (no mmap in the main process: a file truncated by another app would crash it); parsing and rendering in a sandboxed child process.
- File watching: reload when the file changes on disk.
- Printing through a native path (decided by a print spike).
- Auto-update via the `apps/updates` Worker + R2 with stable/beta/nightly channels, staged rollout and kill switch.
- Signing and notarisation; packages: dmg (macOS, universal or per-arch), MSI and NSIS (Windows), AppImage and deb (Linux), rpm if cheap.
- Opt-in crash reporting.

**Non-goals (for now)**

- Flathub and Snap. The Mac App Store is in scope as a second way to install on macOS (D8). The Microsoft Store is in scope as a second install option on Windows, planned as D10.
- Editing and save (arrives with [full-editor.md](full-editor.md) rounds).
- Mobile (Tauri mobile vs UniFFI is an [architecture open question](architecture.md#8-open-questions-for-the-team)).
- Electron. It is the documented fallback for Linux if WebKitGTK fails ([architecture §6](architecture.md#6-risks)), not a plan.

## 3. Users and use cases

| User | Use case |
| --- | --- |
| Everyday users | Default PDF app that opens instantly from Finder/Explorer/Files |
| Power users | Many documents in tabs and windows, huge manuals, keyboard-driven |
| Offline and air-gapped users | A reader that never needs the network (updates can be disabled) |
| Organisations | Signed installers, MSI for managed deployment, update channels they can pin |

## 4. Requirements

### Functional

1. **Open** from file association, argv, drag-drop, menu, recent files; `single-instance` forwards to the running app; macOS `RunEvent::Opened` handled.
2. **Parity** with the web reader UI (shared `@laminapdf/ui`); differences go through `Platform` capability flags, never `if (isTauri)`.
3. **Native core**: `src-tauri` links `crates/*` by path. Parse and render in a child process; a crash shows "document process restarted" and reloads the document.
4. **Tiles** reach the webview over the transport chosen by the `desktop-ipc` spike (Channel with raw RGBA, `ipc::Response`, or `lamina://tile/...` custom scheme).
5. **Windows and tabs**: new window, new tab, move tab to window, restore session.
6. **Menus**: File (Open, Open Recent, Close, Print, Export copy), Edit (Copy, Find), View (zoom, sidebars, page layout), Window, Help; all with native accelerators.
7. **Printing**: native print dialog with page range, scaling, and duplex where the OS provides it.
8. **Updates**: check at start and every 24 h on the user's channel; download in background; install on quit or restart; signature verified; a setting disables updates; managed installs can pin a channel via config/registry/MDM.
9. **Crash reporting**: off by default; asks once after the first crash; reports contain stack, OS, version, renderer backend, never document content, file names or paths.

### Non-functional targets and release gates

**Release gates** (owner decision, 2026-10-29): cold start and installer size. A miss blocks the beta ([D7c](../todos/ongoing/D7c-desktop-beta-release.md) on Windows and Linux, [D7g](../todos/ready/D7g-macos-joins-the-desktop-beta.md) on macOS); the other rows are recommended targets.

| Metric | Target |
| --- | --- |
| Cold start, mid-range machine | Launch → window built and shown < 300 ms; launch → the window's first command within 75 ms of the floor build, measured in the same session (macOS, Windows, Linux; owner decision 2026-11-11, [ADR 0008 §4](../decisions/0008-desktop-shell.md#4-tiles-lossless-webp-over-the-lamina-scheme-512-px-single-threaded), because Tauri and the webview alone take over 300 ms; earlier < 300 ms to the first command, from the [product research](../research/product/pdf-app-product-and-ux.md#a-phased-roadmap-that-fits-the-existing-rounds), and before that ≤ 1 s) |
| First page of a 1 GB PDF | ≤ 1.5 s after open |
| Idle memory with one 10-page document | ≤ 150 MB |
| Installer size | < 20 MB per platform, PDFium native included (owner decision 2026-10-29: < 15 MB, was ≤ 40 MB; raised to 20 MB on 2026-12-18, warning from 18 MB, when the desktop release's dry run measured the Linux `.deb`s at 18,265,914 bytes on Arm64 and 18,967,064 on x86_64; shrinking the engine is [#915](https://github.com/laudebugs/laminapdf/issues/915); raised to 18 MB on 2026-12-02 for content editing in the engine, so the Sanitise dialog removes hidden content ([#938](https://github.com/laudebugs/laminapdf/issues/938)): it took the stripped macOS Arm64 engine from 7,236,192 to 8,701,168 bytes and the gzipped one from 3,307,134 to 4,039,124 (+731,990), with the nightly's x86_64 `.deb` at 16,152,878 bytes on 2026-12-01, so about 16.9 MB with it, warning from 16.2 MB; raised to 17 MB on 2026-12-01, when the nightly's x86_64 `.deb` measured 15,777,972, 15,997,564, 16,137,208 and 16,703,530 bytes on 2026-11-27 to 11-30, as the engine kept growing; the release engine now also builds the crates no page waits on for size (`opt-level = "s"`, `cargo xtask desktop-sidecar`), which took the stripped macOS Arm64 engine from 7,948,936 to 7,058,496 bytes; raised to 16 MB on 2026-11-15 by the owner for D7d's on-computer minidump reader in the engine: the Linux `.deb`s measured 15,215,220 bytes on Arm64 and 15,777,608 on x86_64 before D7d's trim, against 14,049,126 and 14,580,770 on main; after the trim the x86_64 `.deb` measured 15,329,646 bytes and the Arm64 one 14,808,726, the x86_64 one still over 15 MB; on 2026-11-20 engine growth since the 2026-11-18 nightly (15,872,046 bytes) had taken the x86_64 `.deb` to 16,278,410 bytes and the Arm64 one to 15,690,364, so the release engine now links with fat LTO in one codegen unit (`cargo xtask desktop-sidecar`), which took the stripped macOS Arm64 engine from 9,173,472 to 6,195,968 bytes; Linux and Windows are not yet measured, and fat LTO may save less on ELF). The gate covers the `.dmg`, the NSIS and MSI installers, the `.deb` and the `.rpm`. The Linux AppImage, about 90 MB because it carries GTK and WebKitGTK, is reported in every release run with no gate (owner decision 2026-11-15, [#651](https://github.com/laudebugs/laminapdf/issues/651)) |
| Supported OS | macOS 13+, Windows 11 (versions in Microsoft servicing), Ubuntu 22.04+ and supported Fedora releases (x64 and arm64 where Tauri supports it). Windows 10 22H2 is best-effort only: not tested in CI, no fixes for Windows 10-only bugs (end of support 14 October 2025, [Microsoft lifecycle](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-home-and-pro)) |
| Update rollout | Configurable 1% → 10% → 50% → 100%, kill switch effective within 60 s |

### Security

- Webview CSP and Tauri capabilities restricted to the commands the UI needs; no `shell` or broad `fs` access from the webview.
- Child process with minimal privileges; OS sandboxing where available (macOS App Sandbox for the helper, Windows job objects/AppContainer, Linux seccomp/landlock) — scope decided in ADR 0008.
- Updater private key and signing identities held in a secret manager or HSM with a rotation runbook (ADR 0014).
- PDF JavaScript is never executed in the reader.

## 5. Design summary

Architecture details are in [architecture.md](architecture.md) and the report; the desktop app adds:

- **Layout**: `apps/desktop` is a pnpm package (frontend: `@laminapdf/ui` + desktop `Platform` adapter) with `src-tauri/` as a Cargo workspace member ([code organisation §1](../guidelines/code-organization.md#1-top-level-layout)).
- **Process model** (ADR 0008): Tauri main process (windows, menus, updater, file I/O only: positioned reads and file watching) → one sandboxed engine process per window or per N documents that does all parsing and rendering of untrusted files with the core crates + `laminapdf-render` (native PDFium via `pdfium-render`). Tiles of 256–512 px.
- **Platform adapter**: `canWriteInPlace: true`, `canWatchFiles: true`, `hasNativePrint: true`, `multiWindow: true`.
- **Distribution** (ADR 0014): GitHub Actions + tauri-action matrix → R2 `releases/{version}/{target}-{arch}/` with `.sig` files → channel manifests in R2/KV → `apps/updates` Worker at `updates.laminapdf.com/{channel}/{target}/{arch}/{current_version}` returning 204 or 200 JSON; downloads from `downloads.laminapdf.com` (R2 custom domain). Rollout percentage from a hash of an anonymous install ID. The updater URL only substitutes `{{target}}`, `{{arch}}` and `{{current_version}}`, so the app sends the ID in a custom request header (`Lamina-Install-Id`) set with the updater plugin's `UpdaterBuilder::header` in Rust or `check({ headers })` in JS ([Tauri updater plugin](https://v2.tauri.app/plugin/updater/)). The ID is a random UUID created on first run, stored only in the app's config, resettable in settings and never linked to crash reports; the Worker hashes it with the release version to pick a bucket and does not log it. A request without the header is served only releases at 100% rollout. ADR 0014 and the privacy page describe this.
- **Crash reports** (recommendation): an opt-in endpoint on the same Worker storing scrubbed minidumps/panic reports in R2 with 30-day retention, rather than a third-party SaaS. Alternative: self-hosted or SaaS Sentry. Decided in D7.

## 6. Rounds

Architecture Round D is delivered as rounds D1–D7, each split into todos (one PR each). D1 starts once C2c and C3b merge (the viewer core it measures); D2 needs C4a. The exact gates are in each todo's **Depends on**.

**Todos.** Each round is split into one or more todo files, one per pull request, on the [todo board](../todos/README.md) (`ready/` → `ongoing/` → `done/`). Each round below links its todos, and each todo lists its dependencies, including the cross-plan ones on web rounds C2–C4, C6 and C7. The links point into `ready/`; update them when a todo moves.

### D1. IPC and print spikes

**Todos:** [D1a](../todos/done/D1a-desktop-ipc-spike.md), [D1b](../todos/done/D1b-desktop-print-spike.md)

**Deliverable:** `spikes/desktop-ipc/` measuring Channel vs `ipc::Response` vs `lamina://` scheme for 256/512 px tiles on macOS, Windows and Linux, and whether WKWebView/WebView2/WebKitGTK honour COOP/COEP; `spikes/desktop-print/` comparing `window.print()` with native print paths per OS.
**Accepted when:** both READMEs report numbers per OS and recommend a tile transport and a print path.

**Result (`desktop-ipc`):** [spikes/desktop-ipc/README.md](../../spikes/desktop-ipc/README.md): lossless WebP tiles of 512 px over the `lamina://` scheme, raw RGBA on the same scheme as the fallback; cross-origin isolation only in WebView2, so the desktop app stays single-threaded; Linux without a GPU driver needs `WEBKIT_DISABLE_DMABUF_RENDERER=1`; Tauri's own dependencies need an MPL-2.0 exception (granted 2026-11-09, `deny.toml`).

**Result (`desktop-print`):** [spikes/desktop-print/README.md](../../spikes/desktop-print/README.md): D4c prints Lamina PDF's own rasters, rendered by the engine, through each OS's print API (AppKit, GDI, GTK) with the OS dialog; no webview print path ships, even as a fallback (WebView2 printed every page on US Letter, WebKitGTK split each page across two sheets, `window.print()` does nothing in WKWebView); PDFium's vector printing on Windows was the most faithful but needs a sandboxed print helper.

### D2. Shell and native core

**Todos:** [D2a](../todos/done/D2a-adr-0008-and-desktop-scaffold.md), [D2b](../todos/done/D2b-engine-process.md), [D2c](../todos/done/D2c-engine-sandbox.md), [D2d](../todos/done/D2d-tile-transport-and-first-document.md), [D2e](../todos/done/D2e-desktop-e2e-webdriverio.md)

**Deliverable:** ADR 0008; `apps/desktop` with Tauri 2, desktop `Platform` adapter, engine child process, tile transport, single window opening one file.
**Accepted when:** the reader end-to-end scenarios run against the desktop build with WebdriverIO and `@wdio/tauri-service` on Windows, Linux and macOS, through the service's embedded WebDriver server (`tauri-plugin-wdio-webdriver`, compiled into test builds only behind a Cargo feature; D2e chose it over `tauri-driver` on Windows and Linux once the service embedded it everywhere) ([Tauri WebDriver docs](https://v2.tauri.app/develop/tests/webdriver/)); the C-round Playwright suite keeps running against the web build on all three OSes (Playwright drives browsers, not Tauri webviews); killing the engine process restarts it and the document reloads; a 1 GB fixture opens within target. If the macOS embedded driver proves unreliable, macOS falls back to the web-build Playwright run plus a recorded manual smoke checklist, and ADR 0008 records the gap.

### D3. Files

**Todos:** [D3a](../todos/done/D3a-open-from-os.md), [D3b](../todos/done/D3b-recent-files-and-file-watching.md), [D3c](../todos/done/D3c-windows-replace-while-open.md)

**Deliverable:** file associations, argv and `RunEvent::Opened`, single-instance forwarding, recent files (OS and in-app), file watching with reload, drag-drop onto window and icon.
**Accepted when:** double-clicking a PDF opens it in the running instance on each OS; editing the file externally reloads it keeping the page position.

### D4. Windows, tabs, menus and printing

**Todos:** [D4a](../todos/done/D4a-windows-tabs-and-session-restore.md), [D4d](../todos/done/D4d-session-restore.md), [D4e](../todos/done/D4e-tab-drag-between-windows.md), [D4f](../todos/done/D4f-restore-notice-and-missing-marks.md), [D4b](../todos/done/D4b-native-menus.md), [D4c](../todos/done/D4c-native-printing.md)

**Deliverable:** multi-window, tabs with drag between windows, session restore, native menus and accelerators, native printing per the D1 result.
**Accepted when:** menu items and shortcuts match the shared map (test); a 50-page document prints with page ranges on each OS (manual check recorded).

### D5. Update service

**Todos:** [D5a](../todos/done/D5a-update-worker-and-adr-0014.md), [D5b](../todos/done/D5b-updater-in-app.md), [D5c](../todos/done/D5c-desktop-update-e2e.md)

**Deliverable:** ADR 0014; `apps/updates` Worker (channels, staged rollout, kill switch, 60 s cache) with tests; R2 layout and channel manifests; updater plugin wired in the app with settings.
**Accepted when:** Worker unit tests cover 204/200, rollout bucketing from the `Lamina-Install-Id` header (present, absent, malformed) and kill switch; a test asserts the install ID never reaches logs; an app on `0.0.1` updates to `0.0.2` on each OS from a staging channel; a tampered bundle is rejected (D5c).

### D6. Signing, packaging and release pipeline

**Todos:** [D6a](../todos/done/D6a-signing-runbook-and-owner-setup.md), [D6b](../todos/done/D6b-release-workflow-and-linux-packages.md), [D6c](../todos/done/D6c-macos-signing-and-notarisation.md), [D6e](../todos/ready/D6e-macos-signed-release-checks.md), [D6d](../todos/done/D6d-windows-signing.md)

**Deliverable:** release workflow (tauri-action matrix) producing artefacts signed with the owner's identities as publisher: dmg (Developer ID + notarisation + stapling), MSI and NSIS (Azure Artifact Signing if the owner is eligible as an individual, otherwise an OV certificate in a cloud HSM), AppImage and deb (rpm optional); uploads to R2 with attestations; manifests updated per channel.
**Accepted when:** Gatekeeper and `debsig`/AppImage signature checks pass on clean VMs; on Windows the Authenticode signature is valid and the owner is shown as publisher. SmartScreen may warn on the first downloads with either path, since no certificate (OV, EV or Artifact Signing) gets instant reputation ([Microsoft](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation), checked 2026-11-12 by D6a); the prompt names the owner as publisher, a warning is acceptable for early releases, and the release notes document how reputation builds up; release artifacts carry GitHub attestations; a nightly channel build publishes automatically (nightlies are built in a separate `desktop-nightly` environment, are not OS-code-signed, and form their own install line: switching to beta or stable means reinstalling; see [D6b](../todos/done/D6b-release-workflow-and-linux-packages.md)).

### D7. Crash reporting and beta

**Todos:** [D7a](../todos/done/D7a-crash-reporting.md), [D7b](../todos/done/D7b-settings-renderer-switch-and-download-page.md), [D7c](../todos/ongoing/D7c-desktop-beta-release.md), [D7g](../todos/ready/D7g-macos-joins-the-desktop-beta.md), [D7d](../todos/done/D7d-native-crash-minidumps-and-symbols.md), [D7e](../todos/done/D7e-crash-recovered-tab-choice.md), [D7f](../todos/done/D7f-windows-native-crash-capture.md)

**Deliverable:** opt-in crash and panic reporting to the chosen backend; settings page (updates, channel, crash reports, renderer backend switch for Linux); download page at `laminapdf.com/download`, on the website (`apps/site`, [website plan](website.md)); `desktop v0.1` beta on the beta channel, for Windows and Linux first and macOS after ([D7g](../todos/ready/D7g-macos-joins-the-desktop-beta.md)).
**Accepted when:** a forced crash produces a scrubbed report only after consent (test asserts no paths or content); beta installs and auto-updates for at least one release cycle on Windows and Linux (D7c), then on macOS (D7g). The milestone's exit needs all three.

Owner decision 2026-11-24: the beta ships on Windows and Linux first and macOS follows, because Apple has not enabled notarisation on the owner's team ([D6e](../todos/ready/D6e-macos-signed-release-checks.md)). The Mac App Store track (D8) is unaffected: the store needs no notarisation.

### D8. Mac App Store

**Todos:** [D8a](../todos/done/D8a-mac-app-store-plan.md), [D8b](../todos/done/D8b-app-sandbox-readiness.md), [D8c](../todos/done/D8c-app-store-build-and-upload.md), [D8d](../todos/ongoing/D8d-app-store-listing-and-first-review.md)

**Deliverable:** a second way to install the desktop reader on a Mac: the Mac App Store, beside the direct download ([ADR 0014 §11](../decisions/0014-desktop-distribution.md#11-the-mac-app-store-build)). The store build is the same app in App Sandbox with no updater. Files reach it through the open and save panels, Finder, drag and drop, and security-scoped bookmarks for recent files and session restore. The store updates it. The release workflow builds it as a universal `.pkg` signed for the store and uploads it to App Store Connect; the owner submits each release for review.
**Accepted when:** the store build passes App Review and installs from the store on a clean Mac; every reader feature works in it (open, recent files, session restore, print, save a copy, drag and drop); its own code makes no request (its web view needs the outgoing-connections entitlement; the engine caps its descriptors to stay off the network), and its crash reports come through macOS; and the direct download behaves exactly as before.

### D9. Reader parity with the web app

**Todos:** [D9a](../todos/done/D9a-desktop-theme-and-view-settings.md), [D9b](../todos/done/D9b-desktop-focus-mode.md), [D9c](../todos/done/D9c-desktop-find-in-document.md), [D9d](../todos/done/D9d-desktop-sidebar-and-outline.md), [D9e](../todos/done/D9e-desktop-reader-mode.md), [D9f](../todos/done/D9f-desktop-back-and-forward.md), [D9g](../todos/done/D9g-desktop-network-activity-panel.md), [D9h](../todos/done/D9h-viewer-two-page-and-continuous-layouts.md)

**Deliverable:** the reader features the web reader has and the desktop's native menus list but cannot run, because the webview registers no handler for their commands ([#793](https://github.com/laudebugs/laminapdf/issues/793)): theme, accent colour and page appearance (D9a), focus mode (D9b), find (D9c), the sidebar and outline (D9d), reader mode (D9e), Back and Forward (D9f) and the network activity panel (D9g). Page layout (D9h) is the exception: the web reader has no handler for it either, so it is a new viewer feature for both apps. They ship as updates after the first Mac App Store release, which lists none of them.
**Not a beta gate:** D9 does not gate the desktop beta ([D7c](../todos/ongoing/D7c-desktop-beta-release.md), [D7g](../todos/ready/D7g-macos-joins-the-desktop-beta.md)); D7g's release notes list these gaps as known issues.
**Accepted when:** each of the View, Find, Go and Privacy menu items that D9a to D9g name (Theme, Accent, Page appearance, Focus mode, Find, Find Next, Find Previous, Toggle sidebar, Reader mode, Back, Forward, Network activity) is enabled and works in the real app on macOS, Windows and Linux, in the direct build and the store build, and Page layout does once D9h lands. Each has a test that its command is available (`use-native-menus.test.ts`) and a browser check from the user's side. The web and the desktop share one implementation of each feature's interface, and the desktop adds only its storage and engine reads.

### D10. Microsoft Store

**Todos:** [D10a](../todos/ready/D10a-microsoft-store-plan.md); the submission and the listing todos follow from D10a.

**Deliverable:** a second way to install the desktop reader on Windows, beside the signed NSIS and MSI downloads. The owner chose on 2026-12-08 to submit the existing signed installer from an individual Partner Center account; D10a writes the rules into ADR 0014.
**Accepted when:** D10a's ADR section is merged and the build and listing todos are written. D10a sets the acceptance for shipping to the Store.

## 7. Risks

| Risk | Mitigation |
| --- | --- |
| Linux WebKitGTK blank windows, slow canvas, NVIDIA/Wayland issues | Canvas2D only, no GPU dependency; renderer switch; documented env workarounds; Electron-on-Linux fallback ([architecture §6](architecture.md#6-risks)) |
| IPC throughput too low for smooth zoom | D1 spike before D2; compressed tiles via custom scheme as alternative |
| Windows signing eligibility (Artifact Signing region rules) | The owner signs personally as the publisher (decided 2026-10-28, [architecture §8](architecture.md#8-open-questions-for-the-team) Q5). Artifact Signing's public-trust individual eligibility is US/Canada only: the owner checks eligibility before D6; otherwise an OV certificate in a cloud HSM |
| Losing the updater key strands users | HSM/secret-manager custody, offline backup, rotation runbook in ADR 0014 |
| Faithful printing needs per-OS code | Dedicated spike; ship `window.print()` raster path first if native lags |
| Sandbox restrictions block file access or IPC | Prototype sandbox in D2 per OS; document what is enforced. *Result (D2c):* the pipes, threads and PDFium work under every OS's sandbox; what each one enforces, its gaps and the OS versions it needs are in [ADR 0008 §5](../decisions/0008-desktop-shell.md#5-sandboxing-per-os). The engine can't open font files, so the main process serves it the system's fonts on request |

## 8. Open questions

1. Mac App Store, Microsoft Store, Flathub: in scope, and when? *Mac App Store answered 2026-11-19 (owner):* in scope as a second install option on macOS, round D8 ([ADR 0014 §11](../decisions/0014-desktop-distribution.md#11-the-mac-app-store-build)). *Microsoft Store answered 2026-12-08 (owner):* in scope, by submitting the existing signed installer from an individual Partner Center account, as round D10 ([D10a](../todos/ready/D10a-microsoft-store-plan.md)); Flathub and Snap stay open.
2. Crash backend: own Worker + R2, or Sentry (self-hosted or SaaS)? *Answered by D7a:* the update Worker's `POST /crash` and a private R2 bucket, with reports built and scrubbed on the computer and sent only with consent ([ADR 0014 §10](../decisions/0014-desktop-distribution.md#10-crash-reports)).
3. One engine process per window, or a shared pool with per-document isolation? *Answered by D2b:* one per window; an engine uses 11–12 MiB with a small document, and D4a measured about 14 MiB per extra window with up to 20 documents ([ADR 0008 §2](../decisions/0008-desktop-shell.md#2-process-model-a-main-process-that-owns-files-and-a-sandboxed-engine-per-window)).
4. Default channel for new installs: stable only, or beta during 0.x? *Answered 2026-11-12 (owner):* an install follows the channel of the build it came from; the download page offers stable once a stable release exists, and Settings switches between stable and beta ([ADR 0014 §1](../decisions/0014-desktop-distribution.md#1-channels)).
5. Do we register as the default PDF handler on install (opt-in prompt) or leave it to the user? *Answered by D3a:* the installers register Lamina PDF as able to open PDFs and leave the default to the user ([ADR 0008 §10](../decisions/0008-desktop-shell.md#10-opening-files-from-the-os)); an opt-in prompt, if wanted, comes with the settings (D7b).

## 9. To-dos

Each round's todos (one per PR, with dependencies) are linked from [§6](#6-rounds) and on the [todo board](../todos/README.md); this checklist is the summary.

Ticked by the PR that completes them.

### D1. IPC and print spikes

- [x] Build `spikes/desktop-ipc` with three tile transports and a scroll benchmark
- [x] Measure throughput and latency for 256 and 512 px tiles on macOS, Windows, Linux (x64)
- [x] Check `crossOriginIsolated` under COOP/COEP in each webview
- [x] Build `spikes/desktop-print` comparing `window.print()` and native print paths per OS
- [x] Write both results with recommendations for ADR 0008

### D2. Shell and native core

- [x] Write ADR 0008 (Tauri 2, process model, tile transport, Linux fallback)
- [x] Create `apps/desktop` and `src-tauri` as a workspace member depending on `crates/*` by path
- [x] Implement the desktop `Platform` adapter and capability flags
- [x] Implement the engine child process with restart on crash, sandboxed on each OS ([D2c](../todos/done/D2c-engine-sandbox.md): Seatbelt and a memory watchdog, a job with a restricted Low-integrity token, seccomp-bpf and Landlock; system fonts served by the main process; ADR 0008 §5)
- [x] Implement a positioned-read `ByteSource` (no mmap in the main process; see [D2b](../todos/done/D2b-engine-process.md) and ADR 0008 §2)
- [x] Implement the chosen tile transport ([D2d](../todos/done/D2d-tile-transport-and-first-document.md))
- [x] Port the reader end-to-end scenarios to WebdriverIO (`@wdio/tauri-service`) with the embedded WebDriver plugin (test builds only) on all three OSes; run in CI on three OSes ([D2e](../todos/done/D2e-desktop-e2e-webdriverio.md))
- [x] Record the per-OS test strategy and any macOS gap in ADR 0008 (§8: no gap; macOS passed 50 runs in a row)

### D3. Files

- [x] Register `.pdf` file associations in the bundle config for all three OSes ([D3a](../todos/done/D3a-open-from-os.md): an alternate handler, never the default; ADR 0008 §10)
- [x] Handle argv, `RunEvent::Opened` and single-instance forwarding ([D3a](../todos/done/D3a-open-from-os.md), with drops on the window)
- [x] Recent files: OS recent documents and an in-app list with "clear" ([D3b](../todos/done/D3b-recent-files-and-file-watching.md); ADR 0008 §11)
- [x] Watch open files and reload preserving position ([D3b](../todos/done/D3b-recent-files-and-file-watching.md): the folder watched, a change reloaded once it settles)
- [x] Integration tests for open-from-OS on each platform ([D3a](../todos/done/D3a-open-from-os.md): a second launch and a cold start with a path; [D3b](../todos/done/D3b-recent-files-and-file-watching.md): a file written in place, an atomic save, a deletion, the recent list across a restart; all on three OSes)
- [x] Windows apps can replace an open PDF with a classic rename ([D3c](../todos/done/D3c-windows-replace-while-open.md))

### D4. Windows, tabs, menus and printing

- [x] Multi-window and tabs ([D4a](../todos/done/D4a-windows-tabs-and-session-restore.md))
- [x] Drag a tab to a new window or another window's strip ([D4e](../todos/done/D4e-tab-drag-between-windows.md))
- [x] Session restore ([D4d](../todos/done/D4d-session-restore.md))
- [x] The restore notice and missing files marked in the tab strip ([D4f](../todos/done/D4f-restore-notice-and-missing-marks.md))
- [x] Native menus and accelerators generated from the shared shortcut map ([D4b](../todos/done/D4b-native-menus.md))
- [x] Implement printing per the D1 recommendation
- [ ] Record a manual print check per OS in the PR

### D5. Update service

- [x] Write ADR 0014 (channels, rollout, signing identities with the owner as publisher, key custody and rotation) ([ADR 0014](../decisions/0014-desktop-distribution.md), D5a)
- [x] Create `apps/updates` Worker: `/{channel}/{target}/{arch}/{current_version}` → 204 or 200 JSON
- [x] Implement rollout bucketing by install-ID hash (from the `Lamina-Install-Id` request header), kill switch, 60 s cache (one 30 s cache layer)
- [x] Define the R2 layout and channel manifest schema; tests for every branch
- [x] Wire the Tauri updater plugin with settings (channel, disable, check now, reset install ID); send the install ID header via `UpdaterBuilder::header` (D5b)
- [x] End-to-end update test on a staging channel on three OSes; tampered bundle rejected (D5c)

### D6. Signing, packaging and release pipeline

- [x] Release workflow with tauri-action matrix (macOS arm64/x64, Windows x64/arm64, Linux x64/arm64) (the Tauri CLI itself, [D6b](../todos/done/D6b-release-workflow-and-linux-packages.md))
- [x] Apple Developer ID signing, notarisation and stapling (built by [D6c](../todos/done/D6c-macos-signing-and-notarisation.md); the first signed run is [D6e](../todos/ready/D6e-macos-signed-release-checks.md), waiting on Apple)
- [x] Owner confirms Windows Artifact Signing individual eligibility (US/Canada only); otherwise obtain an OV certificate in a cloud HSM (confirmed eligible 2026-11-12, [D6a](../todos/done/D6a-signing-runbook-and-owner-setup.md))
- [x] Windows signing via `signCommand` (Artifact Signing or the OV certificate); MSI and NSIS outputs ([D6d](../todos/done/D6d-windows-signing.md))
- [x] Linux AppImage (updater) and deb; rpm if the matrix allows (all three, signed; [D6b](../todos/done/D6b-release-workflow-and-linux-packages.md))
- [x] Upload to R2 with `.sig` files and GitHub attestations; update channel manifests ([D6b](../todos/done/D6b-release-workflow-and-linux-packages.md))
- [ ] Verify installs on clean VMs (Gatekeeper, Windows signature and publisher, SmartScreen behaviour recorded, Linux signature checks)

### D7. Crash reporting and beta

- [x] Decide the crash backend (record in ADR 0014 or a short ADR) ([D7a](../todos/done/D7a-crash-reporting.md): ADR 0014 §10)
- [x] Implement opt-in crash/panic capture with scrubbing; test that no paths or content leak ([D7a](../todos/done/D7a-crash-reporting.md); native crashes from minidumps: [D7d](../todos/done/D7d-native-crash-minidumps-and-symbols.md))
- [x] Native crash minidumps processed on the computer, and debug symbols ([D7d](../todos/done/D7d-native-crash-minidumps-and-symbols.md))
- [x] Choose which tabs to reopen after an unexpected quit, S08 ([D7e](../todos/done/D7e-crash-recovered-tab-choice.md))
- [x] Settings page: updates, channel, crash reports, renderer backend switch ([D7b](../todos/done/D7b-settings-renderer-switch-and-download-page.md))
- [x] Download page on the website (`laminapdf.com/download`) with per-OS links from R2 ([D7b](../todos/done/D7b-settings-renderer-switch-and-download-page.md))
- [ ] Ship `desktop v0.1` on the beta channel for Windows and Linux and complete one auto-update cycle ([D7c](../todos/ongoing/D7c-desktop-beta-release.md))
- [ ] Add the macOS build to the beta channel and complete the update cycle on macOS ([D7g](../todos/ready/D7g-macos-joins-the-desktop-beta.md), after D6e)

### D8. Mac App Store

- [x] Decide the channel and its rules: amend ADR 0008 and 0014 ([D8a](../todos/done/D8a-mac-app-store-plan.md))
- [x] Ready the app for App Sandbox: entitlements, security-scoped bookmarks, the engine in the app's sandbox ([D8b](../todos/done/D8b-app-sandbox-readiness.md))
- [ ] The store build without the updater, signed for the store, packaged and uploaded by the release workflow ([D8c](../todos/done/D8c-app-store-build-and-upload.md) wrote and checked the workflow, and the build and ad-hoc package run on every pull request; the first real upload waits on the owner's Apple setup, [D8d](../todos/ongoing/D8d-app-store-listing-and-first-review.md))
- [ ] The store listing, privacy label and first review ([D8d](../todos/ongoing/D8d-app-store-listing-and-first-review.md))

### D9. Reader parity with the web app

- [x] Theme, accent colour and page appearance, with a Settings section, kept in the preferences, and the View menu's choices ticked ([D9a](../todos/done/D9a-desktop-theme-and-view-settings.md))
- [x] Focus mode ([D9b](../todos/done/D9b-desktop-focus-mode.md))
- [x] Find in document: the engine's text read and search, the find bar, highlights and the count ([D9c](../todos/done/D9c-desktop-find-in-document.md))
- [x] A sidebar with thumbnails and the outline, shared with the web reader ([D9d](../todos/done/D9d-desktop-sidebar-and-outline.md))
- [x] Reader mode: the engine's reflow read, the shared column and its settings, ticked in Tools ▸ Reader mode ([D9e](../todos/done/D9e-desktop-reader-mode.md))
- [x] Back and Forward through the reading history ([D9f](../todos/done/D9f-desktop-back-and-forward.md))
- [x] The network activity panel ([D9g](../todos/done/D9g-desktop-network-activity-panel.md))
- [x] Two-page and continuous page layouts in the viewer, and the Page layout menu on both apps ([D9h](../todos/done/D9h-viewer-two-page-and-continuous-layouts.md))

### D10. Microsoft Store

- [ ] Decide the channel and its rules: amend ADR 0014 ([D10a](../todos/ready/D10a-microsoft-store-plan.md))
- [ ] The installer's Store submission: stable versioned URL, updater off, upload (written by D10a)
- [ ] The Store listing and first certification (written by D10a)
