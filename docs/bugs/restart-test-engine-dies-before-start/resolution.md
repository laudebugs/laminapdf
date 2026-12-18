# Resolution: the restart test's engine crashes on an open, after `start`

[Diagnosis](detail.md).

## The fix

A new fake mode, `Mode::DieOnOpen`, exits when asked to open a document. The test opens one after `start` returns, and checks that the open is answered `Lost`, so the crash always follows the start. The supervisor is unchanged.

## How it was checked

The test passed 150 runs of 150 under CPU load on an Apple silicon laptop; `laminapdf-desktop-protocol`'s tests (43) pass.

## The other crash tests (#1119)

Four tests still started a `Mode::CrashAfterReady` engine through the tests' `start` helper, which panics if the engine dies before `Supervisor::start` returns. They are `a_fourth_crash_within_the_window_should_mark_the_engine_failed`, `a_failed_engine_should_refuse_requests`, `backoff_should_double_with_each_recent_crash` and `a_crash_should_say_how_the_engine_ended`. They need their engine to crash again and again with nothing asked of it, so an open can't trigger the crash.

The fake now has a held spawner, `FakeSpawner::held`, whose engines in `CrashAfterReady` and `PanicAfterReady` wait for `release()` before their 30 ms begin. While they wait they send a heartbeat every 20 ms, as a healthy engine does, so the supervisor's watchdog doesn't kill them first. The tests' `start` and `crashes` helpers release the held engine once `Supervisor::start` has returned, so the first engine always dies only after the supervisor has installed it, however slow the machine. Later engines, started by restarts, find the gate open. The supervisor is unchanged, and `FakeSpawner::new`, which the desktop app's tests use, keeps the old behaviour.

`a_held_engine_should_crash_only_once_released` checks the guarantee: no crash while held for twice the heartbeat timeout after `start` returns, then a crash once released. Without the heartbeats it fails: the watchdog kills the held engine. The gate removes the race by construction, so the fix doesn't rest on seeing it fail, which it never did here: under 16 busy processes, the four tests passed 40 runs of 40 both before and after the change.

## Left for later

Under plain `cargo test`, which runs every test in one process, `crash.rs`' `a_panic_should_be_summarised_with_its_message_location_and_frames` fails: its process-wide panic hook catches the panic `supervisor/tests.rs` raises on purpose in an owner's handler. nextest, which CI and `cargo xtask test` use, runs each test in its own process, so CI is unaffected.
