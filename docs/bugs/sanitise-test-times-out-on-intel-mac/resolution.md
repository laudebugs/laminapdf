# Resolution: the 400,000-element sanitise test gets five minutes

[Diagnosis](detail.md).

## The fix

[`.config/nextest.toml`](../../../.config/nextest.toml) gives this one test a limit of five 60 s periods, with a comment giving its timings. Every other test keeps the 120 s limit, and ADR 0018's rule that nextest's timeouts catch hangs still holds: a hang in this test is killed at five minutes.

## How it was checked

The test passed under `NEXTEST_PROFILE=ci` in 139.6 s on an Apple silicon laptop, past the old limit and inside the new one.
