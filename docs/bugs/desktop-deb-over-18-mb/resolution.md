# Resolution: the installer budget is 20 MB

[Diagnosis](detail.md).

## The fix

The owner chose to raise the budget rather than shrink the engine first (2026-12-18). The budget is now 20 MB, with a warning from 18 MB, in `tools/xtask/src/desktop_release.rs`, the desktop plan §4, the UI plan and the desktop release guideline. The amd64 `.deb` has about 1 MB of headroom.

The `sizes` messages and the job summary now take the figure from `BUDGET`, so the next change to the budget is one number.

## Tests

`the_budget_should_fail_at_20_mb_and_warn_from_18` checks both edges of the warning and the failure.

## Left for later

Shrinking the engine, chiefly by keeping the ops' JSON wire forms out of it, is [#915](https://github.com/laudebugs/laminapdf/issues/915). Without that, the budget will need to rise again as the engine grows. The nightly failed for eight nights in a row without an issue being filed. Unlike the main nightly, the Desktop release files no issue when it fails, and it should.
