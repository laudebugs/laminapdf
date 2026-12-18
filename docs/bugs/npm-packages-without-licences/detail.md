# The npm packages shipped without their licence texts

The 0.9.0 npm packages declare `MIT OR Apache-2.0` in `package.json` but ship neither licence's text ([#1138](https://github.com/laudebugs/laminapdf/issues/1138)). Both licences ask that the text travel with the code, and licence checkers flag a package without it.

## What the user saw

`npm pack` of each package at 0.9.0:

- `@laminapdf/viewer`, `wasm`, `render`, `render-hayro` and `sdk` had no LICENSE or NOTICE file.
- `@laminapdf/render-pdfium` had only `THIRD_PARTY_NOTICES.md`, PDFium's.
- `@laminapdf/wasm`'s `.wasm` modules came with no notices for the Rust crates compiled into them.

## Reproduce it

`cargo xtask publish npm-pack`, then `tar -tzf` any tarball in `target/xtask/npm-packs/`.

## Cause

Each package's `files` named only what it builds (`dist`, and the sdk's `docs` and `schemas`). npm and pnpm add a file named exactly `LICENSE` without being asked, but the repository's licences are `LICENSE-MIT` and `LICENSE-APACHE` at its root, outside every package. Nothing wrote notices for the wasm modules: cargo-about ran for the CLI's archives and the desktop app only.
