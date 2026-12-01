# Resolution: the Linux x86_64 .deb grew past 16 MB again

[Diagnosis](detail.md).

## The fix

Two changes, as the owner chose on 2026-12-01:

- **The engine is smaller.** `cargo xtask desktop-sidecar --release` builds the 16 crates of `COLD_CRATES` (the ops, the model, text layout, the extractor, the interchange formats, the facade, serde, JSON number formatting and the font crates) for size, `opt-level = "s"`, on top of fat LTO. Only the shipped engine takes them, as with fat LTO; the workspace's release profile and the WebAssembly builds are unchanged. About 450 KB gzipped on macOS Arm64.
- **The budget is 17 MB** (warning from 15.3 MB), in `tools/xtask/src/desktop_release.rs`, the desktop plan §4 and the UI plan. Shrinking the engine alone leaves the `.deb` at about 16.25 MB, and the engine will keep growing with the editor's rounds.

## How it was checked

A unit test checks that the shipped engine's `cargo build` carries the link settings and the size settings, and no debug or end-to-end engine does. The sizes are macOS Arm64's; the `.deb`'s fall on the next Desktop release run (dry-run it with `gh workflow run "Desktop release" --ref <branch> -f dry_run=true`).

## Left for later

The ops' serde code, JSON number formatting and the model are about 3.5 MB of the engine, and the engine needs little of the ops' JSON wire forms. Keeping them out of the engine would be worth more than any compiler setting; [#915](https://github.com/laudebugs/laminapdf/issues/915) tracks it. Without it the budget will need to rise again.
