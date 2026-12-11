# Plan: share compiled Rust between CI runs through sccache on Cloudflare R2

- **Status:** Done (2026-11-15). The trial (X8a) didn't meet §5's rule, so X8b removed the compile cache ([§2.2](#22-the-trials-results-x8b)); the waits (§8) are done
- **Date:** 2026-11-12
- **Asked for by:** the project owner (2026-11-12): "look at caching for our tests, so as to speed up the pipeline", then "cache the rust builds without turborepo", with the cache on Cloudflare R2.
- **Changes:** [ADR 0018 §2](../decisions/0018-test-strategy.md#2-ci-lanes) (a CI compile cache, and what may never use it; reversed 2026-11-15)
- **Builds on:** the fast and full lanes ([X4](../todos/done/X4-full-lane-gate.md), [X7](../todos/done/X7-fast-lane-gate.md)), the hosted runners ([X6](../todos/done/X6-windows-ci.md)), and the shared setup actions in `.github/actions/`
- **Todos:** [§7](#7-todos) (the compile cache), [§8](#8-the-waits) (the waits), [§8.2](#82-desktop-legs-and-codeql-by-what-changed-x10) (desktop legs and CodeQL) and [§8.3](#83-browser-suites-by-the-dependency-graph-x12) (browser suites)

## 1. Goal

Every pull request recompiles all 24 of the workspace's own crates on six Rust legs, because the Rust cache we restore today holds only third-party crates. Compiling takes two to five times as long as running the 4,221 Rust tests, and a Rust-cache miss adds nine minutes to the macOS x64 leg. This plan adds a compile cache under the compiler: sccache looks each `rustc` call up by its inputs in a bucket on Cloudflare R2, so a PR recompiles only the crates its change reaches. Pushes to `main` fill the compile cache, pull requests only read it, and nothing that is published, deployed or gates a release is ever built from it.

## 2. What we measured (2026-11-12)

Wall-clock time in CI goes to waiting first and compiling second. A survey of recent runs of `ci.yml` and `full.yml` found:

| Where the time goes | Typical cost |
| --- | --- |
| Waiting for a macOS runner | 10–59 min per job |
| Waiting for `main`'s previous CI run (the `concurrency` group queues pushes to `main` one at a time) | up to 43 min |
| Compiling in `cargo xtask check rust`, Rust cache hit | 1.5 min (Linux x64) to 4.3 min (macOS x64) |
| Compiling in `cargo xtask check rust`, Rust cache missed | 9.2 min (macOS x64) |
| Running the Rust tests | 50 s (Linux x64) to 1.8 min (macOS x64) |
| Saving the Rust cache on `main` | 1–3 min per leg |
| TypeScript typecheck and tests | 2–4 min, never on the critical path |

The waits have their own todos (§8). The rest of this plan takes the compiling. The Rust cache (`Swatinem/rust-cache`, through `actions-rust-lang/setup-rust-toolchain`) saves `~/.cargo` and the dependencies in `target/`, never the workspace's crates. Its key hashes `Cargo.lock`, and it falls back to an older lockfile's entry when the lockfile changes, so a PR always recompiles our crates and sometimes some dependencies too.

### 2.1 The trial's baseline (X8a)

Before the compile cache, the first two trial legs of `ci.yml`'s `rust` job took these medians, in minutes, over the five latest PR runs and five latest pushes to `main` in which `cargo xtask check rust` finished on both legs (PR runs 43233720085, 43216833241, 43216820936, 43216814987 and 43216808235; pushes 43220612637, 43213213416, 43189752514, 43184922825 and 43176803902). The step's time comes from the job's step timings. The test time is nextest's summary plus the doc tests' run time. Compiling is the rest, so it includes fmt, the maintainability check and cargo-deny, about half a minute together, and rustdoc compiling the doc tests.

| Leg | Runs | Rust cache | `check rust` | Tests | Compiling | of which clippy | of which test builds |
| --- | --- | --- | --- | --- | --- | --- | --- |
| macOS x64 | 5 PRs | hit (2 exact, 3 an older key) | 15.0 | 2.1 | **12.9** | 3.6 | 5.6 |
| macOS x64 | 5 pushes | missed in 3 | 28.9 | 2.0 | 26.9 | 7.9 | 8.6 |
| Linux x64 | 5 PRs | hit (1 exact, 4 an older key) | 4.7 | 0.9 | 3.9 | 1.3 | 1.4 |
| Linux x64 | 5 pushes | missed in all 5 | 7.8 | 0.7 | 7.1 | 2.8 | 2.4 |

Until 2026-11-12, §5's rule kept the compile cache if this macOS x64 PR median fell to 8.6 minutes or less. The macOS figures are noisy: compiling took 8.4 to 26.7 minutes on PR runs, and four of the five PR runs started within seconds of each other and waited 50 to 120 minutes for a Mac. Pushes to `main` mostly found no Rust cache at all, so their figures are cold builds and don't compare with the PR rows.

The trial's PR measurement moved to macOS Arm64 on 2026-11-12, because [X9a](../todos/done/X9a-macos-x64-rust-off-prs.md), from §8, will run Rust on macOS x64 only on pushes to `main` and in the nightly. The macOS Arm64 leg had no compile cache before then. Its medians, in minutes, over PR runs of 2026-11-12 by how they restored the Rust cache, and the five pushes to `main` before the change (runs 43257452966, 43254655568, 43220612637, 43213213416 and 43189752514):

| Leg | Runs | Rust cache | `check rust` | Tests | Compiling | of which clippy | of which test builds |
| --- | --- | --- | --- | --- | --- | --- | --- |
| macOS Arm64 | 5 PRs | hit, exact key | 7.0 | 1.1 | **5.92** | 1.5 | 2.8 |
| macOS Arm64 | 32 PRs | missed | 12.3 | 1.0 | **11.36** | 4.3 | 3.8 |
| macOS Arm64 | 5 pushes | missed in all 5 | 13.4 | 1.0 | 12.6 | 5.2 | 4.3 |

The exact-key PR runs are 43257042096, 43216833241, 43199525601, 43169313504 and 43143748953. Of the 49 PR runs that day, 5 restored the Rust cache by its exact key, 12 by an older key, and 32 found none. The repository's Actions cache sits at its 10 GB limit, and each push to `main` saves about 1 GB of Rust cache per leg, so GitHub evicts entries before the next run reads them. A missed Rust cache is the common case on this leg, and it is where the compile cache can do most, since it also holds the third-party crates.

### 2.2 The trial's results (X8b)

X8b measured every `ci.yml` pull-request run from 2026-11-11 21:13Z to 2026-11-15 19:09Z: 993 runs with 1,134 successful Rust jobs. The API returns no older runs. Compiling is measured as in §2.1. A job counts as "after" when its log prints `Compile cache: READ_ONLY`: Linux x64 and macOS x64 from #507 (2026-11-12 18:04Z), macOS Arm64 from #513 (20:18Z). Every job on those legs from then on had the compile cache, Dependabot's included. The Rust-cache state is rust-cache's own log line: `full match: true` (exact), `full match: false` (partial), `No cache found.` (miss). Linux Arm64, which never had the compile cache, is the control, split at 2026-11-12 20:31Z.

Median compile minutes, before → after (runs):

| Leg | Exact | Partial | Miss |
| --- | --- | --- | --- |
| macOS Arm64 | 5.83 (9) → 6.22 (49), +7 % | 6.35 (20) → 7.48 (71), +18 % | 11.04 (57) → 10.26 (107), −7 % |
| Linux x64 | 3.31 (28) → 3.69 (60), +11 % | 3.84 (38) → 4.27 (93), +11 % | 9.07 (43) → 5.75 (137), −37 % |
| Linux Arm64 (control) | 4.42 (51) → 6.19 (85), +40 % | 4.62 (60) → 5.91 (117), +28 % | 8.97 (28) → 10.34 (81), +15 % |

On macOS Arm64, the leg §5's rule reads, compiling fell by 7 % on a Rust-cache miss and grew on both kinds of hit. The rule's bars were 3.95 minutes for exact hits and 7.57 for misses; the medians after are 6.22 and 10.26. Clippy, the part §6 doubted, went from 1.42 to 1.51 minutes on exact hits and 4.34 to 3.79 on misses; the test builds stayed about the same. Linux x64 shows what the compile cache can do on a miss, 37 % off, with clippy at 3.71 → 2.43 minutes, but nothing on a hit.

The codebase grew over the same days: test time went from about 1.0 to 1.6 minutes on every leg (4,221 tests, then about 5,200), and the control compiled 15 to 40 % slower. Even against the control, macOS Arm64 did only about a fifth better, short of a third; and the rule reads the raw numbers. The "before" window is short (from 2026-11-11, where the API stops), with 9 exact-hit runs. Every macOS Arm64 job ran on runner image 20261103.629. sccache's hit rates went to the job summaries, which no API returns, so they weren't collected.

## 3. Choices

### 3.1 sccache, not Turborepo or Nx

Turborepo and Nx cache whole tasks: they skip a `test` when none of its declared inputs changed. Their Cargo support is experimental, and [ADR 0015 §5](../decisions/0015-monorepo-layout-and-tooling.md#decision) already rejected them at the root until a measured need. Our need is compile time, which a compiler cache addresses directly. sccache ([mozilla/sccache](https://github.com/mozilla/sccache), Apache-2.0, 0.19.0 on 2026-10-24) wraps `rustc` through `RUSTC_WRAPPER`, hashes each call's sources, flags, dependencies, environment and compiler, and returns the stored output on a hit. It needs no change to the crates or to `cargo xtask`.

### 3.2 R2, not the GitHub Actions cache

sccache can also store into the GitHub Actions cache, which needs no account. That cache holds 10 GB per repository, shared with the Rust caches of every leg, and GitHub evicts the least recently used entries when it overflows, so two caches there would push each other out. R2 has no such limit, charges nothing for downloads, and sits in the Cloudflare account that already hosts the sites ([ADR 0011](../decisions/0011-cloudflare-topology-and-privacy.md)). sccache's S3 backend reaches R2 with `SCCACHE_ENDPOINT=https://<account>.r2.cloudflarestorage.com` and `SCCACHE_REGION=auto` ([sccache's S3 docs](https://github.com/mozilla/sccache/blob/main/docs/S3.md)).

### 3.3 Keep the Rust cache during the trial

sccache can't cache any crate that calls the linker ([sccache's README](https://github.com/mozilla/sccache/blob/main/README.md)): binaries, test harnesses (`--test`), integration tests, examples, `cdylib`s such as the WebAssembly modules, proc-macros and build scripts. Doc tests aren't cached either. The Rust cache keeps those for dependencies, so the trial keeps it and adds sccache beside it. Only X8b's measurements decide whether the Rust cache can go, which would save its 1–3 minute save step on `main`.

### 3.4 What to expect

The gain is smaller than "compiling stops". sccache reaches the 22 library crates in each build of `check rust`: clippy (if it caches `clippy-driver`, §6), the cross-target and wasm32 checks, and the libraries that tests link. It never reaches the test harnesses, which are a large share of the compile minutes. Its keys include each dependency's compiled output, so a PR that changes `laminapdf-syntax` or `laminapdf-cos` misses on nearly every crate above them. The trial measures the result; this plan sets no number in advance beyond the rule in §5.

## 4. Design

This section and §6 describe the compile cache as the trial ran it; X8b removed it (§2.2, §5).

### 4.1 One setup action

A composite action, `.github/actions/rust-compile-cache`, sets the compile cache up in a job that builds Rust. It runs after the toolchain step, because the Rust cache hashes every `RUST*` variable into its key: a `RUSTC_WRAPPER` set earlier would change the key, and runs without the compile cache (fork and Dependabot PRs) would stop matching `main`'s saves.

1. It installs sccache through `.github/actions/install-tools`, at the version pinned in `tools/xtask/src/doctor.rs`.
2. In one step, with the R2 credentials in that step's `env` only, it starts the sccache server (`sccache --start-server`) with the bucket, the endpoint, `SCCACHE_REGION=auto`, the key prefix `rust/v1/` (bumped to empty the compile cache), `SCCACHE_IDLE_TIMEOUT=0`, and `SCCACHE_S3_RW_MODE` set to `READ_WRITE` on a push to `main` and `READ_ONLY` everywhere else. The server keeps the credentials, so no later step, build script or proc-macro can read them.
3. It then exports only `RUSTC_WRAPPER=sccache` and `SCCACHE_IGNORE_SERVER_IO_ERROR=1`, so a build falls back to plain `rustc` when sccache's server fails.
4. Without credentials it prints a notice and exports nothing, so fork PRs and a repository without the bucket build as they do today.

Like `.github/actions/cloudflare-secrets`, the action takes the secrets as inputs, because a composite action can't read the `secrets` context. A `stats` input adds the reporting: the job's last step runs the action again with `stats: true`, which writes `sccache --show-stats` (hits, misses, and the reasons calls weren't cacheable) into the job summary.

### 4.2 Two tokens, and only `main` holds the one that writes

The owner creates two R2 API tokens scoped to the one bucket. A token that can only read goes in repository secrets and in Dependabot secrets, where every same-repository PR job can use it. The token that can write goes in a GitHub environment, `rust-compile-cache`, whose deployment rule allows only `main`. A PR job runs on `refs/pull/<n>/merge`, so the environment refuses it, even when the PR edits a workflow. A job picks its token with `environment: ${{ <push to main> && 'rust-compile-cache' || '' }}`. The read-only mode in §4.1 keeps a PR from trying to write, the read-only token makes sure it can't, and sccache itself drops to reading when its start-up test write fails.

### 4.3 What never uses the compile cache

Nothing that is published, deployed or gates a release is built from the compile cache, because a poisoned entry would otherwise reach users or wave a release through. These workflows keep compiling from scratch:

- `release.yml`, `cli-release.yml` and `release-train.yml`;
- `web-deploy.yml`, `web-release-train.yml`, `docs.yml` and `site.yml`;
- `nightly.yml`, because the release guard trusts a green nightly, `release.yml` calls it through `workflow_call`, and a version-only release skips that rerun.

A test in `tools/xtask/src/workflows.rs` fails if one of them uses the action, following `uses: ./.github/workflows/*.yml` from each. The rustdoc that `ci.yml` uploads on `main`, which the docs site links to, is built by a leg that uses the compile cache; it is checked output, not a release artefact, and stays there.

### 4.4 Size and cost

The bucket gets a lifecycle rule that deletes objects 30 days after upload. A dropped entry that is still used is uploaded again by the next push to `main`, and anything poisoned ages out on the same clock. The compile cache should hold 10–20 GB across the OS and target combinations, under $0.30 a month past R2's free 10 GB.

Requests cost more than storage. While the Rust cache stays, sccache sees only the 22 library crates in each build, about a hundred reads per leg. Without the Rust cache, each leg would also look up about 650 dependencies in each of its builds. At about 30 pipeline runs a day across nine Rust jobs, that comes to about 30 million reads a month, near $7 a month past the free 10 million at $0.36 per million; writes happen only on `main` misses and stay within the free million. X8b records the real counts before dropping the Rust cache.

## 5. Rollout

The trial (X8a) runs the compile cache on the Rust legs where compiling costs most and least, macOS x64 and Linux x64 in `ci.yml`, and since 2026-11-12 on macOS Arm64, whose PR runs the rule below reads. For PR runs and pushes to `main`, five of each (on macOS Arm64, five PR runs in each Rust-cache state, however many runs that takes; a state with fewer than five by X8b's start doesn't count toward the rule), it records the hits, misses and non-cacheable calls from `sccache --show-stats`, the minutes of each step against the five runs of each kind before the patch, and the crates each PR touched. Then X8b decides:

- **Keep and spread** if the compile minutes of `cargo xtask check rust` on macOS Arm64 PR runs fall by a third or more in at least one Rust-cache state, compared within that state (exact-key hits to 3.95 minutes or less, misses to 7.57 or less, against §2.1's 5.92 and 11.36), and grow in neither. Until 2026-11-12 the rule read macOS x64 PR runs with a Rust-cache hit (8.6 minutes); [X9a](../todos/done/X9a-macos-x64-rust-off-prs.md) takes that leg off pull requests. The compile cache then goes to every Rust job in `ci.yml` and `full.yml`, and X8b tries one leg without the Rust cache.
- **Remove** otherwise. X8b then takes the action and the secrets out and records the numbers here, so nobody tries the same thing without new evidence.

**Decision (2026-11-15, X8b): remove.** On macOS Arm64 compiling fell by 7 % on a miss and grew on both kinds of hit (§2.2), and the owner chose to follow the rule. [X8b](../todos/done/X8b-rust-compile-cache-everywhere.md) removed the action, the sccache pin, the workflow checks and the legs' environment. Trying again would need new evidence: for instance a leg whose Rust cache misses most of the time, as Linux x64 showed, measured against a control.

Each todo's PR carries its workflow edits with the action, the pin, the tests and the docs. If the agent's GitHub access can't push workflow files, the PR gives them as a patch for the owner to commit.

## 6. Risks

- **Clippy.** Cargo runs our crates as `sccache clippy-driver rustc …`, and sccache's docs don't say whether it caches those calls. If it doesn't, clippy, the largest compile in `check rust`, gains nothing. The trial's stats will show it.
- **An empty environment.** GitHub's docs don't say what an `environment:` expression that evaluates to empty does; it is a common pattern that runs the job with no environment. The first PR run shows it. If GitHub rejects it, a second environment, `rust-compile-cache-read`, holds the read token with no branch rule.
- **A server that restarts.** If sccache's server stops partway through a job, the next `rustc` call starts a new one without the credentials, and with `SCCACHE_IGNORE_SERVER_IO_ERROR=1` it should compile without the compile cache. The trial checks the job summary for this.
- **Deployment entries.** A job with an environment records a deployment, so each push to `main` adds a few to the repository's deployments list. If that list becomes noise, X8b moves the writes to one job.
- **A wrong hit.** sccache's keys include the compiler, the target, the flags, each dependency's output and the `CARGO_*` environment, and the runners build at the same paths on every run of an OS. A false hit would fail a test or build that passes from scratch; `rust/v1/` → `rust/v2/` empties the compile cache in one commit.
- **Windows on Arm64.** X8b checks that install-action has an sccache build for `aarch64-pc-windows-msvc` before spreading to that leg.

## 7. Todos

- [x] The setup action, the sccache pin, the workflow checks, ADR 0018's amendment and a trial on two legs ([X8a](../todos/done/X8a-rust-compile-cache-trial.md))
- [x] Spread it to every Rust job of the fast and full lanes, or remove it, from the trial's numbers: removed ([X8b](../todos/done/X8b-rust-compile-cache-everywhere.md), §2.2)

## 8. The waits

The waits in §2 cost more than compiling. macOS jobs on PRs waited 27 to 120 minutes for a runner in §2.1's baseline, against about 13 minutes of compiling, and pushes to `main` waited up to 43 minutes for the run before them. Four todos take them, in one PR at the owner's request:

- [x] Rust on macOS x64 only on pushes to `main` and in the nightly, not on PRs: the leg that waits longest for a runner and finishes last. A break only macOS x64 shows then appears after the merge, and the macOS Arm64 leg still runs on every PR, so the owner accepted the risk (2026-11-12). X8b's PR measurements move to macOS Arm64 first ([X9a](../todos/done/X9a-macos-x64-rust-off-prs.md))
- [x] The render goldens, which need a Mac, only when a PR changes what they draw ([X9b](../todos/done/X9b-render-goldens-when-rendering-changes.md))
- [x] More of `cargo xtask changes`'s path flags, to skip whole groups of jobs a PR can't affect ([X9c](../todos/done/X9c-skip-jobs-by-changed-paths.md))
- [x] A newer push to `main` cancels the older CI run on `main` ([X9d](../todos/done/X9d-cancel-superseded-main-runs.md))

### 8.1 Which jobs a pull request's paths reach (X9c)

`cargo xtask changes` gives each group of jobs a flag, and a pull request skips a group when no changed path can affect it; pushes to `main` run everything. A path counts when in doubt. Every flag is false on a docs-only change.

| Jobs | Flag | Skipped when every changed path is under | Notes |
| --- | --- | --- | --- |
| `ci.yml`'s `rust` legs and `msrv-and-spike`; `full.yml`'s `fuzz` | `rust` | `apps/web/`, `apps/docs/`, `apps/site/`, `apps/gallery/`, `packages/`, but not `packages/sdk/` or any package's `src/` | Rust tests read the SDK's schemas and test files; `check maintainability` scans package sources for todo IDs |
| `ci.yml`'s `wasm`, `semver`, `typescript` | `ts` | `fuzz/`, `spikes/`, `tools/`, `.github/workflows/`, but not `tools/xtask/`, `tools/cli-release/`, `tools/fonts/`, any file Biome lints, or the two lanes' workflows | The crates and fixtures always count: the WebAssembly, the docs site and the examples' goldens come from them |
| The render goldens, a step of `ci.yml`'s macOS Arm64 `rust` leg | `render` (X9b) | Runs only when a path is under the crates, the example and render goldens, the corpus, `tools/render/`, `tools/xtask/`, the manifests and toolchain, or `ci.yml` | It needs a Mac; every render input is also a `rust` one, so the leg is always there |
| `full.yml`'s `desktop` (build and e2e, one job per OS since 2026-11-16) | `desktop-run` (X10a, X10b) | Runs only when a path is among the desktop's inputs (`changes/desktop.rs`: the crates and packages the app builds, found from the dependency graph, plus a fixed list) and at least one leg hasn't yet passed on those inputs | §8.2 |
| `ci.yml`'s `pdf-runtimes` legs | `runtimes`, `runtime-legs` (X12) | `ts`, and a leg runs only when the paths reach one of its suites (`changes/suites.rs`, from the dependency graph) | §8.3 |
| `codeql.yml`'s `analyze` legs | `codeql` (X10c) | A language runs only when a path is in it | §8.2 |
| `full.yml`'s `check-linux`, `check-windows`, `suites` | `code` | Docs only | The checks run the whole `cargo xtask check`; the suites read both Rust and the TypeScript tests' capability tags, so `rust` or `ts` would always equal `code` |

A change only to `apps/web/` runs none of `ci.yml`'s native Rust legs; `check-linux` and `check-windows` still run, since they check everything. A change only to a crate runs both groups. `fast-gate` and `gate` check each job against its flag, and `tools/xtask/src/workflows.rs` checks that each job's `if` names the flag its gate expects. The risk is a Rust test that starts reading a file under `apps/` or `packages/`: the `rust` flag would miss it until the next push to `main`.

Turborepo for the TypeScript packages stays as ADR 0015 left it, to revisit once TypeScript time shows on the critical path.

### 8.2 Desktop legs and CodeQL by what changed (X10)

The desktop jobs and CodeQL ran more than a pull request's changes needed. The owner asked for both to run only when their inputs change (2026-11-12), and kept the macOS desktop legs on pull requests. Three todos, in one PR, since the owner asked for them together:

- [x] The `desktop` flag counted every crate and package, so a CLI-only change built and tested the app on three systems. `cargo xtask changes` now works out which crates the app, its engine and its WebAssembly reach through path dependencies (`cargo metadata --no-deps`), and the packages `apps/desktop` reaches through `workspace:` dependencies. A fixed list adds the manifests, toolchains, the fixtures the scenarios open, `tools/xtask` (whose tasks the jobs run, wasm-opt's pin included) and the workflow ([X10a](../todos/done/X10a-desktop-inputs-from-the-graph.md)). `laminapdf-cli`, `laminapdf-layout-onnx`, `packages/cli`, `packages/layout-heron` and `packages/site-kit` fall outside it.
- [x] A rerun of the full lane ran every desktop leg again, though nothing the app reads had changed. `cargo xtask desktop-key` is a digest of every input file's contents at `HEAD`. Each passing leg saves an empty Actions cache entry, `desktop-passed-<key>-<os>` (`<key>-<build|e2e>-<os>` until the two jobs merged on 2026-11-16), and the `changes` job leaves out each leg with an entry saved by the same PR or by `main` ([X10b](../todos/done/X10b-reuse-desktop-legs-that-passed.md)). Pushes to `main` run every leg, so they save entries that a PR reuses when its inputs match `main`'s. A PR can only fool its own gate this way, since its entries are visible to no other ref. An evicted entry runs the leg again. Every path is canonicalised before the dependency walk, so each OS computes the same key.
- [x] CodeQL analysed four languages on every pull request, a docs-only one included. `cargo xtask changes` now lists the languages a PR's paths are in, and `codeql.yml` analyses only those; the weekly schedule analyses all four ([X10c](../todos/done/X10c-codeql-by-changed-language.md)); pushes to `main` no longer run it (2026-11-16). A script under `docs/` counts as docs, so CodeQL analyses it only in the weekly scan of `main`, and code scanning may warn on a PR that a skipped language's analysis is missing.

### 8.3 Browser suites by the dependency graph (X12)

The owner asked for CI to stop building and testing apps a pull request can't change (2026-11-15): "we don't need to build a website if nothing the website has changed", with "a graph or something" to tell. The fast lane's runtime legs are where that costs most. Each of Chromium, Firefox and WebKit runs the SDK's examples, nine packages' browser tests, and the reader's, the docs site's and the website's builds and e2e suites, whatever the pull request changed. On `main`'s run 43751465593 those legs took 16, 12 and 40 minutes. WebKit, on a macOS runner, was the lane's slowest job. A change to the CLI's code reaches none of those suites, and a change to the website's copy reaches one.

`cargo xtask changes` already walks two graphs for the desktop app (§8.2): the crates reached through path dependencies, and the packages reached through `workspace:` dependencies. X12 moves that walk into `changes/graph.rs` and gives each browser suite its inputs from it:

| Suite | Runs | Starts from | Also reads |
| --- | --- | --- | --- |
| `examples` | the SDK's example suite: every browser leg and the server leg (Deno, Bun, workerd, Node 22 and 26) | `packages/sdk/` | — |
| `render-pdfium`, `render-hayro`, `viewer`, `tokens`, `fonts`, `icons`, `ui`, `site-kit` | the package's browser tests | its package | — |
| `web` | the reader's typecheck, build, size budget and e2e suite | `apps/web/` | `docs/capabilities/matrix.json` (the capability page) |
| `docs` | the docs site's browser tests, build and e2e suite | `apps/docs/` | `crates/laminapdf/examples/`, `packages/viewer/examples/`, `docs/errors/`, `CHANGELOG.md`, `apps/site/src/pages/` (the shared header links each page) |
| `site` | the website's build and e2e suite | `apps/site/` | `crates/laminapdf/examples/hello.rs`, `packages/sdk/examples/hello.ts`, `packages/sdk/package.json`, `crates/laminapdf-cli/README.md`, `apps/docs/src/content/docs/install.mdx`, `deny.toml` |

A suite whose packages reach `packages/wasm/` or `packages/render-hayro/` reads the WebAssembly too, so it also counts the crates `wasm::MODULES` reach. Every suite counts what every leg uses: the manifests and lockfiles, the toolchain, `fixtures/`, `tools/xtask/` and `ci.yml` with its actions. A suite's own extra inputs count even when they are docs by [`is_docs`](../../tools/xtask/src/changes.rs), since the docs site builds pages from `docs/errors/` and `CHANGELOG.md`, and the reader bundles `docs/capabilities/matrix.json`. A pull request with docs only still runs no leg (`ts=false`), and `docs.yml`'s preview builds the site for it.

The `changes` job prints `runtime-legs`, the runtime matrix with only the legs some suite needs, each with its list. The server leg runs only for `examples`. `cargo xtask pdf-runtimes --suites` runs the listed suites alone, and with no list every suite, as the nightly and release lanes do. Pushes to `main` run every leg and every suite. `fast-gate` expects the runtime job when `runtimes` is true: `ts` is, and `runtime-legs` isn't empty.

The reader's deploy flag (`web`, which `web-deploy.yml` reads) comes from the `web` suite's inputs too, in place of the list of places the reader can't depend on (`OUTSIDE_WEB`). So does the daily reader release (`cargo xtask web next-release`), which asked the same question: a change to the CLI no longer releases the reader. The release reads a past commit's paths against today's graph.

A test holds `docs.yml`'s and `site.yml`'s path filters to their suites' graph inputs. It found seven gaps: `docs.yml` lacked `CHANGELOG.md` (the changelog page), `packages/viewer/examples/` (shown on its pages), `packages/icons/` (it listed only the SVG files) and `packages/test-utils/`, and `site.yml` lacked `packages/test-utils/`, `packages/render/` and `packages/icons/`, the last of which the website reaches through `@laminapdf/site-kit`.

What this leaves out:

- `wasm`, `typescript` and `semver` stay on `ts`. Together they take about 12 minutes, on Linux.
- Turborepo's and Nx's "affected" commands see only the pnpm graph. They miss the crates the WebAssembly is built from and the files a site reads outside its packages, and would add a tool for a walk xtask already makes.
- The risk is the one X10a took: a file a suite reads that no graph or list names skips that suite on a pull request, until the next push to `main` runs it. When unsure, a path counts.

Expected savings, per pull request:

| A pull request that changes | Before X12 | With X12 |
| --- | --- | --- |
| `crates/laminapdf-cli/src/` | every leg, every suite | no leg |
| the website's copy (`apps/site/src/data/`) | every leg, every suite | `site` in each browser |
| `packages/ui/` | every leg, every suite | `ui` and `web` in each browser |
| a core crate | every leg, every suite | every suite that reads the WebAssembly: `examples`, `render-hayro`, `viewer`, `web`, `docs` |

- [x] The browser suites and the reader's deploy flag from the dependency graph ([X12](../todos/done/X12-browser-suites-from-the-graph.md))

## 9. The December audit (X13–X14)

A read-only audit of 400 runs each of `ci.yml` and `full.yml`, 2026-12-03 to 12-09, measured:

- A green first-attempt pull request run of `ci.yml` took 56 minutes at the median and 117 at the 90th percentile, against ADR 0018's budget of about 10 for the fast lane.
- The two lanes used 385 Mac-hours: 265 on pull requests and 120 on pushes to `main`, 50 of them in runs later cancelled.
- Of 59 pushes to `main`, `ci.yml` finished green 11 times and the full lane 5 times; the rest were cancelled by a newer push. The fuzz run finished on 8.
- Flakes on code that had passed its PR: WebKit 11 of 33 runs, Firefox 7, Chromium 3, Linux desktop 3 of 16.
- WebKit waited 8.5 minutes for a Mac at the median, 76 at the 90th percentile.
- The Actions cache held 12.1 GB against its 10 GB cap, and the Rust cache missed in 72 of 143 green pull request jobs.

[X13](../todos/done/X13-ci-quick-wins.md) made the changes that needed no new code: `Check (Linux ARM64)` removed, `Check (Windows x64)` cut to the docs and TypeScript checks, macOS x64 Rust left to the nightly, `main`'s runs no longer cancelled, and the desktop fixtures cached by their generator. The rest are todos:

| Todo | Change | Expected gain |
| --- | --- | --- |
| [X14a](../todos/done/X14a-flaky-reader-e2e.md) | Fix the reader e2e tests that fail by design | Most of about 30 Mac-hours a week of failed WebKit jobs |
| [X14b](../todos/done/X14b-advisories-daily.md) | Advisories in a daily job | No pull request fails on a crate it didn't touch |
| [X14c](../todos/ready/X14c-trim-slow-e2e.md) | The slowest e2e tests in one browser or below e2e | About 2 minutes a browser leg |
| [X14d](../todos/ready/X14d-desktop-prebuild.md) | Desktop legs' shared inputs built once on Linux | About 25 Mac-hours a week |
| [X14e](../todos/ready/X14e-rust-static-checks-once.md) | Host-independent Rust checks once; Arm64 legs to `main` | About 7 minutes a macOS Rust leg |
| [X14f](../todos/ready/X14f-parallel-e2e-files.md) | E2e files two at a time | About 12 minutes off WebKit |
| [X14g](../todos/ready/X14g-one-test-binary-per-crate.md) | One integration test binary per crate | 3 to 8 minutes a Rust leg |
| [X14h](../todos/ready/X14h-desktop-spec-groups.md) | Desktop e2e in groups | A driver death fails one group, not all 42 specs |
| [X14i](../todos/ready/X14i-coverage-nightly.md) | Coverage, nightly | Gaps ranked by data |
| [X14j](../todos/done/X14j-remaining-reader-e2e-flakes.md) | The reader e2e flakes X14a left | The rest of the failed WebKit and Firefox jobs |

X14a (2026-12-10): the reader's e2e suite waits for events through one helper and polls rather than sleeps (ADR 0018 §4). The flakes it chased:

- Firefox's leftover `waitForEvent` timeouts (#1077): fixed by the helper.
- The phone's comment sheet shrank under a Close press (#1090): an app bug, fixed.
- `protect`'s Sidebar press, which closed the rail that the file's `/UseOutlines` was opening.
- `comments-panel`'s status count, which included the Status select's own option.
- `comment`'s drags that started while a menu was still leaving.

Left for [X14j](../todos/done/X14j-remaining-reader-e2e-flakes.md): the rest of #1090 (a press while a WebKit menu enters can be lost), #1076, #1095, and the flakes in `forms-behaviour`, `sanitise`, `organise-documents`, `forms-design` and `form-data` that X14a couldn't reproduce locally.

X14j (2026-12-11): three of the flakes were app bugs, each fixed with its own test. Most of the rest were tests that acted before the page had caught up, and two never reproduced. Most reproduced only with two browsers running at once, as on a CI runner.

- `forms-behaviour` (WebKit, 14 runs in 20): an edit to another field remounts the page, and the refocus that followed put a formatted field's stored value over what was being typed. A refusal that arrived after the remount lost the typed text. Both were app bugs, fixed in the form layer ([form-typing-lost-on-remount](../bugs/form-typing-lost-on-remount/detail.md)).
- `sanitise`: Export… chosen before the editing code had loaded never offered to sanitise first, an app bug ([export-misses-sanitise-offer](../bugs/export-misses-sanitise-offer/detail.md)). The palette test pressed Enter before Sanitise document… was listed. A rare axe target-size failure didn't recur in 40 runs, so its cause is unknown; `serious()` now names the neighbour a failed check blames.
- `comment`'s polyline (#1095): on a first visit the reader could take its own first install for an update. It then offered "A new version… Reload" over the bottom of the page, where the clicks landed. An app bug, fixed in `AppUpdates` ([update-offered-on-first-visit](../bugs/update-offered-on-first-visit/detail.md)).
- `forms-design` (Firefox, 20 failures in the week): choosing a tool closes the inspector, and the page widens a moment later. The test measured and drew before that. The finger test measured a handle before the inspector came in, and the delete test read the focus before it reached the list. "ends a drag that loses the window" (WebKit) didn't fail in 40 runs after these fixes.
- `existing-content` (Firefox, resize and restack): the corner handle was taken before it followed the typed move, so the drag moved the picture; picks after an edit came before the page's objects were read again. #1076's own case, `content-edit`'s resize (Chromium, and WebKit once U9f merged), read the inspector's W once, when the history named the step and before the objects were read back; it now waits for the field to follow.
- `organise-documents` (Firefox) and `form-data` (WebKit and Firefox) passed 40 runs each, and failed in none of the week's 345 Firefox CI logs. Their causes are unknown.
- The rest of #1090 is the test's. A phone's menu is a sheet that rises over 200 ms, and a menu runs the item a mouse is released over. The test pressed 90 ms after opening it, so it released over the item that had risen under it. A finger's press stays with its item, and no one taps that fast: the test keeps its wait for the sheet to rest, now saying why.

Each file passed 20 runs in a row in its failing browser with `--retry 0`. Found on the way and filed: WebKit often fails `open-fonts` (#1111), and traps in WebAssembly building 1,000 pages (#1110).

X14b (2026-12-10): pull requests' Rust legs run cargo-deny's bans, licences and sources checks; advisories run once a day in the nightly's `advisories` job, whose failure opens the nightly issue. `cargo xtask check rust` run locally and the release lane still check all four.

Not to cut: the render goldens on macOS Arm64 (6 failures no other job produced), `Rust (macos-arm64)` and one Windows leg on pull requests, the desktop e2e on all three systems, the fuzz smoke on pull requests (it caught a `redact` crash before merge), the suites, and retrying a failed test only once.

