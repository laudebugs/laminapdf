# The supervisor's restart test failed when its engine died before `start` returned

[Resolution](resolution.md).

## What we saw

The nightly's macOS x64 Rust leg (run 48352947014, 2026-12-09) failed `laminapdf-desktop-protocol`'s `a_crash_should_name_the_crashed_engine_and_still_be_followed_by_a_restart`: `start` returned "the document process restarted" instead of a running supervisor. The test passed on every other leg and on later runs.

## How to reproduce

It needs a slow runner at one moment, so it doesn't reproduce on demand.

## Cause

The test's fake engine (`Mode::CrashAfterReady` in [`fake.rs`](../../../crates/laminapdf-desktop-protocol/src/supervisor/fake.rs)) exited 30 ms after sending `Ready`. On a slow runner, those 30 ms ran out before `start` had installed the engine, and `start` then fails, as `an_engine_that_dies_as_it_starts_should_never_stay_installed` says it may. The supervisor is right; the test assumed its engine crashed after `start` returned.
