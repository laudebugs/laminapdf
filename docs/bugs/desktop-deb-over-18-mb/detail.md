# The desktop release's dry run failed: both Linux .debs grew past 18 MB

[Resolution](resolution.md). The earlier times: [over 16 MB](../desktop-deb-over-budget/detail.md), [over 16 MB again](../desktop-deb-over-budget-again/detail.md).

## What we saw

The Desktop release's dry run on [#1155](https://github.com/laudebugs/laminapdf/pull/1155) (run 50168505843) failed at `cargo xtask desktop-release sizes` on both Linux jobs, and the dry run on [#1156](https://github.com/laudebugs/laminapdf/pull/1156) failed the same way:

| Installer | Bytes | Over 18 MB by |
| --- | ---: | ---: |
| arm64 `.deb` | 18,265,914 | 265,914 |
| amd64 `.deb` | 18,967,064 | 967,064 |

No dry run had built the app since 2 December, when the budget rose to 18 MB, so the growth since then shows all at once.

## Cause

The engine grew with the editor's work, as the [second record](../desktop-deb-over-budget-again/resolution.md#left-for-later) said it would. These runs didn't measure the engine crate by crate, so this record doesn't say which crates grew.
