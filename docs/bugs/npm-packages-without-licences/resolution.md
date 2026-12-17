# Resolution: npm-pack puts the licences and the wasm notices in every tarball, and checks them

`cargo xtask publish npm-pack` copies the root's `LICENSE-MIT` and `LICENSE-APACHE` into each package of the fixed group before packing; the copies are git-ignored, and each package lists both in its `files`. It then writes `@laminapdf/wasm`'s `THIRD_PARTY_NOTICES.md` with cargo-about, configured in `packages/wasm/about/`. The notices hold one section for each crate the modules are built from, for the `wasm32-unknown-unknown` target only: `laminapdf-wasm` with every module's features, `laminapdf-render-wasm` and `laminapdf-tiff-wasm`.

After packing each package, npm-pack lists its tarball and fails unless both licences are at the package's top level and, for `@laminapdf/wasm` and `@laminapdf/render-pdfium`, unless the notices are there too. A package that drops them from `files` can't be released.

The release lane's `pack-npm` job installs cargo-about at the version `doctor.rs` pins.

## Tests

- `publish.rs`' `check_legal_*` tests: a tarball with both licences passes; one without a licence, or with a licence only in a subfolder, fails and names it; the wasm package needs its notices.
- `cargo xtask publish npm-pack` run locally: all six tarballs hold both licences; `wasm` and `render-pdfium` hold their notices. The wasm notices list 159 crates under the three crates built.

## Left for later

The crates on crates.io ship no licence text either: `cargo package` takes a file from outside the crate only through `license-file`, and that field names a single licence. That is its own change.
