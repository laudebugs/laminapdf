# Resolution: the restart test's engine crashes on an open, after `start`

[Diagnosis](detail.md).

## The fix

A new fake mode, `Mode::DieOnOpen`, exits when asked to open a document. The test opens one after `start` returns, and checks that the open is answered `Lost`, so the crash always follows the start. The supervisor is unchanged.

## How it was checked

The test passed 150 runs of 150 under CPU load on an Apple silicon laptop; `laminapdf-desktop-protocol`'s tests (43) pass.

## Left for later

Four tests still start a `Mode::CrashAfterReady` engine through `start`, which panics if the engine dies first: `a_fourth_crash_within_the_window_should_mark_the_engine_failed`, `a_failed_engine_should_refuse_requests`, `backoff_should_double_with_each_recent_crash` and `a_crash_should_say_how_the_engine_ended`. None has failed in a recorded nightly. They need their engine to crash again and again with nothing asked of it, so an open can't trigger it; the follow-up is [#1119](https://github.com/laudebugs/laminapdf/issues/1119).
