# The nightly desktop release failed: both Linux .debs grew past 18 MB

[Resolution](resolution.md). The earlier times: [over 16 MB](../desktop-deb-over-budget/detail.md), [over 16 MB again](../desktop-deb-over-budget-again/detail.md).

## What we saw

The scheduled Desktop release has failed at `cargo xtask desktop-release sizes` since 6 December: on the amd64 job every night from then on, and on the arm64 job from 8 December. Since 14 December the nightly has skipped its builds, because nothing the app is built from changed, so the dry runs on [#1155](https://github.com/laudebugs/laminapdf/pull/1155) and [#1156](https://github.com/laudebugs/laminapdf/pull/1156) were the next to fail.

| Build | amd64 `.deb` | arm64 `.deb` |
| --- | ---: | ---: |
| Nightly, 2026-12-05 | 17,339,792 | 16,682,232 |
| Nightly, 2026-12-06 | 18,603,366 (over) | 17,907,506 |
| Nightly, 2026-12-08 | 18,946,400 (over) | 18,233,012 (over) |
| Nightly, 2026-12-13 | 18,966,474 (over) | 18,261,678 (over) |
| Dry run on #1155, 2026-12-17 | 18,967,064 (over) | 18,265,914 (over) |

## Cause

Most of the growth came in one night. Between the 5 and 6 December nightlies, Edit mode came to the desktop app: its reads in the engine ([#1004](https://github.com/laudebugs/laminapdf/pull/1004)), the mode in the window ([#1008](https://github.com/laudebugs/laminapdf/pull/1008)), pictures from the OS ([#1010](https://github.com/laudebugs/laminapdf/pull/1010)) and the computer's fonts for added text ([#1011](https://github.com/laudebugs/laminapdf/pull/1011)). Together they added about 1.26 MB to the amd64 `.deb`. Later merges added another 0.36 MB by 13 December.

These runs didn't measure the engine crate by crate, so this record doesn't split the growth between the engine and the app.
