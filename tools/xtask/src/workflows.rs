//! Tests of the workflows' job graphs. The two required checks stay complete (todo X7): every
//! job of ci.yml is in `fast-gate`'s `needs`, and every job of full.yml is in `gate`'s, since a
//! job left out of them would not block a merge when it fails. In nightly.yml, `report` needs
//! every job (else that job's failure opens no issue) and `bench` needs every job that doesn't
//! depend on it (why: the comment on nightly.yml's `bench` job). site.yml's production job
//! regenerates the website's roadmap before every build, and runs on every push to main and on
//! a schedule, so the site follows the board without a refresh PR. docs.yml deploys main's docs to
//! next.docs.laminapdf.com and only a release tag's to docs.laminapdf.com (todo P4). The macOS
//! runners' rustup (`.github/actions/isolate-rust-home`) is the Linux runner image's version, so
//! one bump changes both, and no workflow or action but `.github/actions/install-tools` runs
//! install-action, so its pin lives in one place. cli-release.yml publishes
//! only on a CLI tag push with the owner's variable, in the `release` environment, with no stored
//! secret, from GitHub-hosted runners only (todo L4d). Both lanes cancel a superseded run (X9d),
//! and cancel-merged.yml cancels a merged PR's unfinished runs on the merge's push (no workflow
//! uses `pull_request_target`);
//! ci.yml checks Rust on macOS x64 only on pushes to main, and the nightly checks it too (X9a);
//! each job runs on the `changes` flag its gate holds it to (X9b, X9c); and every workflow
//! installs the cargo-nextest and cargo-deny that `doctor.rs` pins.
//!
//! The parsing is line based, not a YAML parser, and assumes the workflows' layout: jobs and
//! triggers are two-space-indented keys under the top-level `jobs:` and `on:`, and a job lists its
//! `needs` on one line, as `[a, b]` or a single id, a trailing comment allowed. A gate whose `needs` is written any other way reads as empty, so every job is
//! reported missing. The module is compiled only for tests (`main.rs`).

#[cfg(test)]
mod dependabot;
#[cfg(test)]
mod desktop_release;
#[cfg(test)]
mod differential;
#[cfg(test)]
mod indexnow;
#[cfg(test)]
mod lockfile;

use std::path::{Path, PathBuf};

/// The `<id>` of a two-space-indented `<id>:` line (a trailing comment allowed), else `None`.
pub(crate) fn job_id(line: &str) -> Option<&str> {
    if !line.starts_with("  ") || line.starts_with("   ") || line.trim_start().starts_with('#') {
        return None;
    }
    let key = line.split(" #").next().unwrap_or_default().trim_end();
    key.strip_suffix(':').map(str::trim)
}

/// Every job of `workflow` with its own lines (the `<id>:` line left out), in order.
pub(crate) fn jobs(workflow: &str) -> Vec<(&str, Vec<&str>)> {
    keys_under(workflow, "jobs")
}

/// The two-space-indented keys under `workflow`'s top-level `<section>:` line (a trailing comment
/// allowed), each with its own lines, in order. The section ends at the next top-level key.
fn keys_under<'a>(workflow: &'a str, section: &str) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut keys: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in section_lines(workflow, section) {
        if let Some(id) = job_id(line) {
            keys.push((id, Vec::new()));
        } else if let Some((_, lines)) = keys.last_mut() {
            lines.push(line);
        }
    }
    keys
}

/// The lines under `workflow`'s top-level `<section>:` line (a trailing comment allowed), up to the
/// next top-level key.
fn section_lines<'a>(workflow: &'a str, section: &str) -> Vec<&'a str> {
    let top_level = |line: &str| !line.is_empty() && !line.starts_with(' ') && !line.starts_with('#');
    let header = format!("{section}:");
    workflow
        .lines()
        .skip_while(|line| !(top_level(line) && line.split(" #").next().unwrap_or_default().trim_end() == header))
        .skip(1)
        .take_while(|line| !top_level(line))
        .collect()
}

/// The lines of `key` under `workflow`'s top-level `section` (empty when there is none).
pub(crate) fn lines_of<'a>(workflow: &'a str, section: &str, key: &str) -> Vec<&'a str> {
    keys_under(workflow, section)
        .into_iter()
        .find(|(id, _)| *id == key)
        .map(|(_, lines)| lines)
        .unwrap_or_default()
}

/// The job ids of a workflow, in order.
fn job_ids(workflow: &str) -> Vec<&str> {
    jobs(workflow).into_iter().map(|(id, _)| id).collect()
}

/// The items of `key: [a, b]` or `key: a` among `lines`. The list may sit on the key's own line,
/// alone on the next, or, as Biome writes a list too long for a line, one item to a line until `]`.
fn flow_list<'a>(lines: &[&'a str], key: &str) -> Vec<&'a str> {
    let prefix = format!("{key}:");
    let Some(at) = lines.iter().position(|l| l.trim().starts_with(&prefix)) else {
        return Vec::new();
    };
    let own = lines
        .get(at)
        .and_then(|l| l.trim().strip_prefix(prefix.as_str()))
        .unwrap_or_default();
    // The value: on the key's line, else on the next; a `[` list that doesn't close there runs on
    // to the line that holds its `]`, one item to a line, as Biome formats a long list.
    let (first, mut next) = if own.trim().is_empty() {
        (lines.get(at + 1).copied(), at + 2)
    } else {
        (Some(own), at + 1)
    };
    let mut parts: Vec<&str> = first.into_iter().collect();
    let opens = |part: &str| part.trim().starts_with('[');
    let closes = |part: &str| part.split(" #").next().unwrap_or_default().contains(']');
    if parts.first().is_some_and(|p| opens(p) && !closes(p)) {
        while let Some(line) = lines.get(next) {
            parts.push(line);
            next += 1;
            if closes(line) {
                break;
            }
        }
    }
    parts
        .into_iter()
        .map(|part| part.split(" #").next().unwrap_or_default().trim())
        .flat_map(|part| part.trim_start_matches('[').trim_end_matches(']').split(','))
        .map(str::trim)
        .filter(|item| !item.is_empty() && !item.starts_with('#'))
        .collect()
}

/// The ids in `job`'s `needs: [a, b]` or `needs: a`, read only from that job's own lines.
pub(crate) fn needs<'a>(workflow: &'a str, job: &str) -> Vec<&'a str> {
    jobs(workflow)
        .into_iter()
        .find(|(id, _)| *id == job)
        .map(|(_, lines)| flow_list(&lines, "needs"))
        .unwrap_or_default()
}

/// The jobs of `workflow` that need `job`, directly or through another job.
fn dependents<'a>(workflow: &'a str, job: &str) -> Vec<&'a str> {
    let ids = job_ids(workflow);
    let mut found: Vec<&str> = Vec::new();
    let mut grew = true;
    while grew {
        grew = false;
        for id in &ids {
            let after = needs(workflow, id).iter().any(|n| *n == job || found.contains(n));
            if *id != job && !found.contains(id) && after {
                found.push(id);
                grew = true;
            }
        }
    }
    found
}

/// The jobs of `workflow` missing from `gate`'s `needs`.
fn missing_from<'a>(workflow: &'a str, gate: &str) -> Vec<&'a str> {
    let needed = needs(workflow, gate);
    job_ids(workflow)
        .into_iter()
        .filter(|id| *id != gate && !needed.contains(id))
        .collect()
}

/// The repository's root.
pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A file's text, by its path from the repository root; `None` when it can't be read.
pub(crate) fn repository_file(path: &str) -> Option<String> {
    std::fs::read_to_string(root().join(path)).ok()
}

/// The entries of the repository's directory `dir`, as paths from the root, sorted. Panics when
/// the directory can't be read, so a check over its files never passes having read none.
fn entries(dir: &str) -> Vec<String> {
    let read = std::fs::read_dir(root().join(dir)).unwrap_or_else(|e| panic!("can't read {dir}: {e}"));
    let mut found: Vec<String> = read
        .filter_map(Result::ok)
        .map(|entry| format!("{dir}/{}", entry.file_name().to_string_lossy()))
        .collect();
    found.sort();
    found
}

/// Every workflow file, as a path from the repository root.
pub(crate) fn workflow_files() -> Vec<String> {
    entries(".github/workflows")
        .into_iter()
        .filter(|p| Path::new(p).extension().is_some_and(|e| e == "yml" || e == "yaml"))
        .collect()
}

/// Every local action's `action.yml`, as a path from the repository root.
pub(crate) fn action_files() -> Vec<String> {
    entries(".github/actions")
        .into_iter()
        .map(|dir| format!("{dir}/action.yml"))
        .filter(|p| repository_file(p).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CI: &str = include_str!("../../../.github/workflows/ci.yml");
    const FULL: &str = include_str!("../../../.github/workflows/full.yml");
    const CODEQL: &str = include_str!("../../../.github/workflows/codeql.yml");
    const NIGHTLY: &str = include_str!("../../../.github/workflows/nightly.yml");
    const SITE: &str = include_str!("../../../.github/workflows/site.yml");
    const DOCS: &str = include_str!("../../../.github/workflows/docs.yml");
    const CLI_RELEASE: &str = include_str!("../../../.github/workflows/cli-release.yml");
    const WEB_DEPLOY: &str = include_str!("../../../.github/workflows/web-deploy.yml");
    const CLI_TRAIN: &str = include_str!("../../release/cli-release-train.yml");
    const CANCEL_MERGED: &str = include_str!("../../../.github/workflows/cancel-merged.yml");
    const UPDATE_E2E: &str = include_str!("../../../.github/workflows/desktop-update-e2e.yml");
    const UPDATE_BUILDS: &str = include_str!("../../../.github/actions/desktop-update-builds/action.yml");

    /// The steps of `text` (a workflow or an action) that call a local action
    /// (`uses: $/.github/actions/…`) with no `name:`, by their `uses:` line. GitHub labels such a
    /// step with the repository, the action's path and the commit's SHA, which says little.
    fn unnamed_local_steps(text: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().collect();
        let indent = |l: &str| l.len() - l.trim_start().len();
        let mut found = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let Some(first) = line.trim_start().strip_prefix("- ") else {
                continue;
            };
            if !first.split(' ').next().is_some_and(|key| key.ends_with(':')) {
                continue;
            }
            let keys = indent(line) + 2;
            let mut step = vec![first.to_owned()];
            for next in &lines[i + 1..] {
                if !next.trim().is_empty() && indent(next) < keys {
                    break;
                }
                if indent(next) == keys {
                    step.push(next.trim().to_owned());
                }
            }
            let uses = step.iter().find(|k| k.starts_with("uses: $/.github/actions/"));
            if let Some(uses) = uses
                && !step.iter().any(|k| k.starts_with("name:"))
            {
                found.push(uses.clone());
            }
        }
        found
    }

    /// Every step that calls a local action has a name, so the run's log says what it does. The
    /// release workflows are covered too: their reviewed copies in tools/release must match them.
    #[test]
    fn every_local_action_step_should_have_a_name() {
        let mut unnamed: Vec<String> = Vec::new();
        for path in workflow_files().into_iter().chain(action_files()) {
            let text = repository_file(&path).unwrap_or_else(|| panic!("can't read {path}"));
            unnamed.extend(
                unnamed_local_steps(&text)
                    .into_iter()
                    .map(|uses| format!("{path}: {uses}")),
            );
        }
        assert_eq!(unnamed, Vec::<String>::new());
    }

    #[test]
    fn unnamed_local_steps_should_find_a_step_without_a_name_whatever_its_first_key() {
        let text = "steps:\n      - uses: $/.github/actions/a\n      - if: x\n        uses: $/.github/actions/b\n      - name: C\n        uses: $/.github/actions/c\n      - uses: actions/checkout@v7\n";
        assert_eq!(
            unnamed_local_steps(text),
            ["uses: $/.github/actions/a", "uses: $/.github/actions/b"]
        );
    }

    #[test]
    fn fast_gate_should_need_every_ci_job() {
        assert_eq!(missing_from(CI, "fast-gate"), Vec::<&str>::new());
    }

    #[test]
    fn gate_should_need_every_full_lane_job() {
        assert_eq!(missing_from(FULL, "gate"), Vec::<&str>::new());
    }

    #[test]
    fn nightly_report_should_need_every_nightly_job() {
        assert_eq!(missing_from(NIGHTLY, "report"), Vec::<&str>::new());
    }

    /// The proof record reads the round trip's counts, so both new jobs must reach `report`,
    /// and `roundtrip`'s minutes of work never run beside the benchmarks.
    #[test]
    fn nightly_report_should_need_proof_and_roundtrip_and_bench_roundtrip() {
        let report = needs(NIGHTLY, "report");
        assert!(
            report.contains(&"proof")
                && report.contains(&"roundtrip")
                && needs(NIGHTLY, "bench").contains(&"roundtrip"),
            "report needs {report:?}, bench needs {:?}",
            needs(NIGHTLY, "bench")
        );
    }

    /// The proof record calls a night full only when every target in `FUZZ_TARGETS` ran, so the
    /// matrix must list them all (`extract` was missing once).
    #[test]
    fn nightly_fuzz_matrix_should_list_exactly_the_fuzz_targets() {
        let matrix = flow_list(&lines_of(NIGHTLY, "jobs", "fuzz"), "target");
        assert_eq!(matrix, crate::harness::FUZZ_TARGETS);
    }

    /// The proof record calls a night full when every fuzz target ran `nightly::FUZZ_SECONDS`, so
    /// the workflow's default budget (both triggers' inputs and the env fallback) must be that.
    #[test]
    fn nightly_fuzz_seconds_default_should_be_the_full_budget() {
        let full = crate::nightly::FUZZ_SECONDS.to_string();
        let defaults: Vec<&str> = NIGHTLY
            .split("fuzz-seconds:")
            .skip(1)
            .filter_map(|section| section.lines().find_map(|l| l.trim().strip_prefix("default: ")))
            .map(|v| v.trim_matches('"'))
            .collect();
        let fallback = format!("FUZZ_SECONDS: ${{{{ inputs.fuzz-seconds || '{full}' }}}}");
        assert!(
            defaults.len() == 2 && defaults.iter().all(|d| *d == full) && NIGHTLY.contains(&fallback),
            "fuzz-seconds defaults {defaults:?}, expected {full} and the env fallback {fallback:?}"
        );
    }

    /// `bench` needs every job but those that need it (`pdf-runtimes`, `report`).
    #[test]
    fn nightly_bench_should_need_every_job_that_does_not_depend_on_it() {
        let after = dependents(NIGHTLY, "bench");
        let missing: Vec<&str> = missing_from(NIGHTLY, "bench")
            .into_iter()
            .filter(|id| !after.contains(id))
            .collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    /// A job that hits its `timeout-minutes` ends `cancelled` but still fails the run, so
    /// `report` must count `cancelled` results too, and skip only a run someone cancelled.
    #[test]
    fn nightly_report_should_treat_a_timed_out_job_as_a_failure() {
        let lines = jobs(NIGHTLY)
            .into_iter()
            .find(|(id, _)| *id == "report")
            .map(|(_, lines)| lines)
            .unwrap_or_default();
        assert!(!lines.is_empty(), "nightly.yml has no `report` job");
        let condition: String = lines
            .iter()
            .skip_while(|l| !l.trim_start().starts_with("if:"))
            .take_while(|l| !l.trim_start().starts_with("runs-on:"))
            .flat_map(|l| l.split_whitespace())
            .collect::<Vec<_>>()
            .join(" ");
        for part in [
            "!cancelled()",
            "contains(needs.*.result, 'failure')",
            "contains(needs.*.result, 'cancelled')",
        ] {
            assert!(condition.contains(part), "report's `if` lacks {part}: {condition}");
        }
    }

    /// The roadmap (`cargo xtask progress`) and How we test's figures (`cargo xtask proof
    /// snapshot`) are regenerated by each production build, so the site shows the board as it is
    /// on main and the newest full night. They read main's history (`git log`), bench-data's
    /// `history.jsonl` and the open pull requests, which claim the todos in progress.
    #[test]
    fn site_production_should_refresh_the_roadmap_and_the_test_figures_before_building() {
        let lines = lines_of(SITE, "jobs", "production");
        assert!(!lines.is_empty(), "site.yml has no `production` job");
        let at = |want: &str| lines.iter().position(|l| l.trim() == want);
        let refresh = at("run: cargo xtask progress");
        let proof = at("run: cargo xtask proof snapshot");
        let build = at("run: pnpm --filter @laminapdf/site build");
        assert!(refresh.is_some(), "production never runs `cargo xtask progress`");
        assert!(proof.is_some(), "production never runs `cargo xtask proof snapshot`");
        assert!(build.is_some(), "production never builds the site");
        assert!(
            refresh < build,
            "production builds the site before refreshing the roadmap"
        );
        assert!(
            proof < build,
            "production builds the site before refreshing How we test's figures"
        );
        for want in ["fetch-depth: 0", "pull-requests: read", "GH_TOKEN: ${{ github.token }}"] {
            assert!(at(want).is_some(), "production lacks `{want}`");
        }
    }

    /// Any merge can move a todo, whatever files it touches, so every push to main deploys; a
    /// schedule picks up the pull requests opened since, whose todos are now in progress.
    #[test]
    fn site_should_deploy_on_every_push_to_main_and_on_a_schedule() {
        let push = lines_of(SITE, "on", "push");
        assert!(!push.is_empty(), "site.yml doesn't run on push");
        let paths: Vec<&str> = push.iter().copied().filter(|l| l.trim().starts_with("paths")).collect();
        assert_eq!(paths, Vec::<&str>::new(), "site.yml's push trigger is filtered by path");
        assert!(lines_of(SITE, "on", "schedule").iter().any(|l| l.contains("cron:")));
    }

    /// Only the reader's release build is indexable: the job that builds a web-v tag sets
    /// `LAMINA_PDF_ENV=production`; staging and the previews build without it, so they send
    /// `X-Robots-Tag: noindex` (apps/web/plugins/search.ts, ADR 0011 §1).
    #[test]
    fn web_deploy_should_build_only_the_release_as_production() {
        let production_builds: Vec<&str> = jobs(WEB_DEPLOY)
            .into_iter()
            .filter(|(_, lines)| lines.iter().any(|l| l.trim() == "LAMINA_PDF_ENV: production"))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            production_builds,
            ["production-checks"],
            "only the release build may be indexed"
        );
    }

    /// main's docs go to next.docs.laminapdf.com as unreleased (no `LAMINA_PDF_ENV=production`, so
    /// noindex and the notice); docs.laminapdf.com gets only a release tag's, built as production,
    /// when the release lane calls with the tag (or by hand with one). Only that build is indexed.
    /// The released docs' sitemap dates each page by its last commit, which needs the whole history:
    /// the production build refuses a shallow checkout (apps/docs/plugins/sitemap.mjs), so the
    /// job that makes it checks out everything.
    #[test]
    fn docs_production_should_check_out_the_whole_history() {
        let production = lines_of(DOCS, "jobs", "production");
        assert!(
            production.iter().any(|l| l.trim() == "fetch-depth: 0"),
            "docs.yml's production job checks out a shallow history"
        );
    }

    #[test]
    fn docs_should_deploy_main_to_next_and_only_release_tags_to_production() {
        let next = lines_of(DOCS, "jobs", "next");
        let production = lines_of(DOCS, "jobs", "production");
        assert!(
            !next.is_empty() && !production.is_empty(),
            "docs.yml lacks a `next` or `production` job"
        );
        let has = |lines: &[&str], want: &str| lines.iter().any(|l| l.trim() == want);
        // A deploy, and a dry run of the same Worker for the `dry-run` input.
        let deploys = |lines: &[&str], args: &str| {
            let command = format!("pnpm exec wrangler deploy {args} ");
            lines.iter().any(|l| {
                let l = l.trim();
                l.starts_with(&command) && !l.ends_with("--dry-run")
            }) && has(lines, &format!("pnpm exec wrangler deploy {args} --dry-run"))
        };
        assert!(
            has(
                &next,
                "if: ${{ github.ref == 'refs/heads/main' && (github.event_name == 'push' || (github.event_name == 'workflow_dispatch' && inputs.tag == '')) }}"
            ),
            "next must run on pushes to main"
        );
        assert!(deploys(&next, "--env next"), "next must deploy the next Worker");
        assert!(
            has(&production, "if: ${{ inputs.tag != '' }}"),
            "production must run only with a tag"
        );
        assert!(
            has(&production, "ref: refs/tags/${{ inputs.tag }}"),
            "production must build the tag"
        );
        assert!(
            deploys(&production, "--env=\"\""),
            "production must deploy the top-level Worker"
        );
        let production_builds: Vec<&str> = jobs(DOCS)
            .into_iter()
            .filter(|(_, lines)| has(lines, "LAMINA_PDF_ENV: production"))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            production_builds,
            ["production"],
            "only the release build may be indexed"
        );
        let call = lines_of(DOCS, "on", "workflow_call");
        assert!(
            has(&call, "tag:") && has(&call, "dry-run:"),
            "the release lane can't call docs.yml with a tag, or as a dry run"
        );
        assert!(
            has(&lines_of(DOCS, "on", "workflow_dispatch"), "dry-run:"),
            "a manual run can't be a dry run"
        );
        assert!(
            !DOCS.contains("X-Robots-Tag"),
            "the build marks noindex; the workflow shouldn't"
        );
    }

    /// The reader's previews (todo C4d) keep a PR's code away from the Cloudflare secrets: the job
    /// that holds them checks out only the default branch and installs nothing, and the jobs that
    /// build or test the PR's code never see them.
    #[test]
    fn web_deploy_should_keep_the_prs_code_away_from_the_secrets() {
        let deploy = lines_of(WEB_DEPLOY, "jobs", "preview-deploy");
        assert!(!deploy.is_empty(), "web-deploy.yml lacks a preview-deploy job");
        let count = |want: &str| deploy.iter().filter(|l| l.contains(want)).count();
        assert_eq!(
            (
                count("uses: actions/checkout@"),
                count("ref: ${{ github.event.repository.default_branch }}")
            ),
            (1, 1),
            "preview-deploy may check out only the default branch"
        );
        assert!(
            !deploy.iter().any(|l| l.contains("node-pnpm") || l.contains("pnpm ")),
            "preview-deploy must not install or run the PR's packages"
        );
        // A local action loads from the workspace, where a PR job may have left its checkout.
        assert!(
            !deploy.iter().any(|l| l.contains("uses: ./")),
            "preview-deploy must not use a local action"
        );
        for job in ["preview-build", "preview-smoke"] {
            assert!(
                !lines_of(WEB_DEPLOY, "jobs", job).iter().any(|l| l.contains("secrets.")),
                "{job} runs the PR's code and must not see the secrets"
            );
        }
    }

    /// A local action loads from the job's workspace, so each of web-deploy.yml's jobs checks out
    /// before its first one: on a clean runner it would be missing, and on a used one it would be
    /// whatever an earlier job left there.
    #[test]
    fn web_deploy_jobs_should_check_out_before_their_first_local_action() {
        for (job, lines) in jobs(WEB_DEPLOY) {
            let first = |want: &str| lines.iter().position(|l| l.contains(want));
            if let Some(local) = first("uses: ./") {
                let checkout = first("uses: actions/checkout@");
                assert!(
                    checkout.is_some_and(|checkout| checkout < local),
                    "{job} uses a local action before checking out"
                );
            }
        }
    }

    /// Only a `web-v*` tag push deploys production, after its checks, in the `production`
    /// environment, and a release that doesn't pass its smoke test is rolled back. Only that job
    /// deploys the top-level Worker; staging deploys only main.
    #[test]
    fn web_deploy_should_deploy_production_only_from_web_v_tags_after_its_checks() {
        let has = |lines: &[&str], want: &str| lines.iter().any(|l| l.trim() == want);
        let tag_push = "if: ${{ github.event_name == 'push' && startsWith(github.ref, 'refs/tags/web-v') }}";
        for job in ["production-checks", "production"] {
            assert!(
                has(&lines_of(WEB_DEPLOY, "jobs", job), tag_push),
                "{job} must run only on a web-v* tag push"
            );
        }
        assert_eq!(needs(WEB_DEPLOY, "production"), ["production-checks"]);
        // A tag ships only a version apps/web/package.json allows, and shows it (todo C7e).
        let checks = lines_of(WEB_DEPLOY, "jobs", "production-checks").join("\n");
        assert!(checks.contains("run: cargo xtask web check-tag \"$TAG\""));
        assert!(checks.contains("run: LAMINA_PDF_WEB_VERSION=\"${TAG#web-v}\" cargo xtask web build"));
        // The e2e suite checks Settings › About against the same version the build was given.
        assert!(checks.contains("run: LAMINA_PDF_WEB_VERSION=\"${TAG#web-v}\" pnpm --filter @laminapdf/web run e2e"));
        let production = lines_of(WEB_DEPLOY, "jobs", "production");
        let release = production.join("\n");
        assert!(
            release.contains("if: steps.smoke.outcome == 'success'")
                && release.contains("--verify-tag --title \"Web reader $TAG\" --notes-file \"$RUNNER_TEMP/notes.md\""),
            "production makes the GitHub release only after its smoke test passes"
        );
        assert!(has(&production, "environment: production"));
        assert!(
            has(
                &production,
                "if: always() && steps.deploy.outcome == 'success' && steps.smoke.outcome != 'success'"
            ),
            "production must roll back whenever its smoke test didn't pass"
        );
        let deploys = |args: &str| -> Vec<&str> {
            let command = format!("pnpm exec wrangler deploy {args} ");
            jobs(WEB_DEPLOY)
                .into_iter()
                .filter(|(_, lines)| lines.iter().any(|l| l.trim().starts_with(&command)))
                .map(|(id, _)| id)
                .collect()
        };
        assert_eq!(deploys("--env=\"\""), ["production"]);
        assert_eq!(deploys("--env staging"), ["staging"]);
        assert!(
            has(
                &lines_of(WEB_DEPLOY, "jobs", "staging"),
                "if: ${{ github.ref == 'refs/heads/main' && (github.event_name == 'push' || github.event_name == 'workflow_dispatch') }}"
            ),
            "staging must deploy only main"
        );
    }

    /// Publishing the CLI (the GitHub release, npm and the Homebrew tap) takes every one of the
    /// owner's switches in each publish job: the repository variable, a `laminapdf-cli-v*` tag
    /// push (never a dispatch or a pull request), every build passed, and the `release`
    /// environment. Only the GitHub release and npm ask for an OIDC token, and the only secrets
    /// read are the release bot's, in the job that pushes the formula to the tap.
    #[test]
    fn cli_release_should_publish_only_on_a_tag_push_with_the_owners_variable() {
        let has = |lines: &[&str], want: &str| lines.iter().any(|l| l.trim() == want);
        let gate = "needs.global.result == 'success' && needs.build.result == 'success' && github.event_name == 'push' && startsWith(github.ref, 'refs/tags/laminapdf-cli-v') && vars.LAMINA_PDF_PUBLISH_CLI == 'true' }}";
        for (job, condition) in [
            ("publish", format!("if: ${{{{ {gate}")),
            ("publish-npm", format!("if: ${{{{ {gate}")),
            (
                "publish-homebrew",
                format!("if: ${{{{ needs.publish.result == 'success' && {gate}"),
            ),
        ] {
            let lines = lines_of(CLI_RELEASE, "jobs", job);
            assert!(
                has(&lines, &condition),
                "{job} must need every build, the tag push and LAMINA_PDF_PUBLISH_CLI"
            );
            assert!(
                has(&lines, "environment: release"),
                "{job} must run in the release environment"
            );
        }
        let with_oidc: Vec<&str> = jobs(CLI_RELEASE)
            .into_iter()
            .filter(|(_, lines)| has(lines, "id-token: write"))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            with_oidc,
            ["publish", "publish-npm"],
            "only the GitHub release and npm may ask for an OIDC token"
        );
        for (id, lines) in jobs(CLI_RELEASE) {
            for line in lines.iter().filter(|l| l.contains("secrets.")) {
                assert!(
                    id == "publish-homebrew"
                        && (line.contains("secrets.RELEASE_APP_ID")
                            || line.contains("secrets.RELEASE_APP_PRIVATE_KEY")),
                    "{id} reads a secret: {line}; only publish-homebrew may, and only the release bot's"
                );
            }
        }
        assert!(
            has(&lines_of(CLI_RELEASE, "on", "push"), "tags: [\"laminapdf-cli-v*\"]"),
            "only CLI tags may trigger a push run"
        );
    }

    /// Every target dist-workspace.toml lists is built: a release is all eight or nothing.
    #[test]
    fn cli_release_should_build_every_target_dist_lists() {
        let dist = include_str!("../../../dist-workspace.toml");
        let list = dist
            .split("targets = [")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .unwrap_or_default();
        let targets: Vec<&str> = list
            .lines()
            .filter_map(|l| {
                let entry = l.trim().trim_end_matches(',');
                entry.strip_prefix('"').and_then(|t| t.strip_suffix('"'))
            })
            .collect();
        assert_eq!(targets.len(), 8, "dist-workspace.toml lists {targets:?}");
        let build = lines_of(CLI_RELEASE, "jobs", "build");
        for target in targets {
            assert!(
                build.iter().any(|l| l.contains(&format!("target: {target},"))),
                "the build matrix has no {target}"
            );
        }
    }

    /// A dispatch builds everything as a dry run, pull requests only plan, and every job runs on
    /// a GitHub-hosted runner (no workflow uses a self-hosted one).
    #[test]
    fn cli_release_should_plan_on_pull_requests_and_build_on_a_dry_run_dispatch() {
        let dispatch = lines_of(CLI_RELEASE, "on", "workflow_dispatch");
        let dry_run = dispatch.iter().position(|l| l.trim() == "dry-run:");
        assert!(dry_run.is_some(), "the dispatch has no dry-run input");
        assert!(
            dispatch
                .iter()
                .skip(dry_run.unwrap_or_default())
                .any(|l| l.trim() == "default: true"),
            "dry-run must default to true"
        );
        let paths = lines_of(CLI_RELEASE, "on", "pull_request");
        for want in ["- crates/laminapdf-cli/**", "- dist-workspace.toml"] {
            assert!(
                paths.iter().any(|l| l.trim() == want),
                "pull requests don't plan on `{want}`"
            );
        }
        for (id, lines) in jobs(CLI_RELEASE) {
            let runs_on = lines.iter().find_map(|l| l.trim().strip_prefix("runs-on: "));
            assert!(
                runs_on.is_some_and(|r| !r.contains("self-hosted")),
                "{id} must run on a GitHub-hosted runner"
            );
            if id != "plan" {
                assert!(
                    lines.iter().any(|l| l.trim().starts_with("needs: ")),
                    "{id} must wait for plan"
                );
            }
        }
    }

    /// The owner installs the train from tools/release: never merge a partial installation.
    #[test]
    fn installed_cli_release_train_should_match_the_reviewed_file() {
        assert!(
            repository_file(".github/workflows/cli-release-train.yml").is_some_and(|installed| installed == CLI_TRAIN),
            "the owner must install tools/release/cli-release-train.yml as .github/workflows/cli-release-train.yml before merge"
        );
    }

    /// Only a successful release lane from a v<version> tag push in this repository starts a CLI
    /// release, the kill switch stops it, nothing from the repository runs, and only the release
    /// bot's token (whose push starts cli-release.yml) creates the tag.
    #[test]
    fn cli_release_train_should_tag_only_a_successful_releases_commit_through_the_bot() {
        let trigger = lines_of(CLI_TRAIN, "on", "workflow_run").join("\n");
        for condition in ["workflows: [Release]", "types: [completed]"] {
            assert!(trigger.contains(condition), "missing trigger {condition}");
        }
        let job = lines_of(CLI_TRAIN, "jobs", "tag").join("\n");
        for part in [
            "vars.CLI_RELEASE_TRAIN != 'off'",
            "github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main'",
            "github.event.workflow_run.head_repository.full_name == github.repository",
            "github.event.workflow_run.event == 'push'",
            "github.event.workflow_run.conclusion == 'success'",
            r#"select(.workflowName == "Release" and .event == "push""#,
            r#"(.headBranch | test("^v[0-9]+\\.[0-9]+\\.[0-9]+(-[0-9A-Za-z.]+)?$"))"#,
            r#"tagged=$(gh api "repos/$GH_REPO/commits/$version_tag" --jq .sha)"#,
            r#"echo "tag=laminapdf-cli-$version_tag" >> "$GITHUB_OUTPUT""#,
            "GH_TOKEN: ${{ steps.bot.outputs.token }}",
            r#"--raw-field ref="refs/tags/$TAG" --raw-field sha="$SHA""#,
            r#"elif grep -q "HTTP 404" <<< "$answer"; then"#,
            "if: steps.existing.outputs.exists == 'false' && github.event_name == 'workflow_dispatch' && !inputs.tag",
        ] {
            assert!(job.contains(part), "the CLI release train lacks {part}");
        }
        assert!(
            !job.contains("actions/checkout"),
            "the train runs nothing from the repository"
        );
        assert!(
            !CLI_TRAIN.lines().any(|line| line.trim() == "contents: write"),
            "the train's own token stays read-only"
        );
        let pushes =
            "if: steps.existing.outputs.exists == 'false' && (github.event_name == 'workflow_run' || inputs.tag)";
        assert_eq!(
            job.matches(pushes).count(),
            2,
            "the bot's token and the tag both wait for a missing tag and a push"
        );
    }

    /// The value of `key` among the lines of `workflow`'s top-level `section:` block.
    fn top_level_value(workflow: &str, section: &str, key: &str) -> Option<String> {
        pinned(&section_lines(workflow, section).join("\n"), key).map(str::to_owned)
    }

    /// Todos X9d, X13: a newer push to a PR cancels the older run; on main the running run
    /// finishes, and only the newest of the pushes waiting for it runs.
    #[test]
    fn both_lanes_should_cancel_a_superseded_run_on_a_pull_request_only() {
        let only_prs = "${{ github.event_name == 'pull_request' }}".to_owned();
        let values: Vec<_> = [CI, FULL]
            .iter()
            .map(|workflow| top_level_value(workflow, "concurrency", "cancel-in-progress:"))
            .collect();
        assert_eq!(values, [Some(only_prs.clone()), Some(only_prs)]);
    }

    /// The merge's push to main cancels the merged PR's unfinished runs: its own branch's, from its
    /// own repository, started before the merge. It runs none of the PR's code, puts no event field
    /// in its script, and its token may cancel runs and read the PR, nothing more.
    #[test]
    fn a_merged_prs_unfinished_runs_should_be_cancelled_on_the_merges_push() {
        let trigger = lines_of(CANCEL_MERGED, "on", "push").join("\n");
        assert!(
            trigger.contains("branches: [main]"),
            "the workflow runs on pushes to main"
        );
        let job = lines_of(CANCEL_MERGED, "jobs", "cancel").join("\n");
        for part in [
            "shell: bash",
            "select(.merge_commit_sha == $sha)",
            r#"-f event=pull_request -f branch="$head_ref""#,
            r#".status != "completed""#,
            ".head_repository.full_name == $pr[0].head.repo.full_name",
            ".created_at < $pr[0].merged_at",
            "actions/runs/$run/cancel",
        ] {
            assert!(job.contains(part), "the cancel job lacks {part}");
        }
        assert!(!CANCEL_MERGED.contains("actions/checkout"), "no code is checked out");
        let script = job.split_once("run: |").map_or("", |(_, script)| script);
        assert!(
            !script.contains("${{"),
            "event fields reach the script only through environment variables"
        );
        assert_eq!(
            section_lines(CANCEL_MERGED, "permissions")
                .iter()
                .map(|line| line.trim())
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .collect::<Vec<_>>(),
            ["actions: write", "contents: read", "pull-requests: read"],
            "the token may cancel runs and read the merged PR, nothing more"
        );
    }

    /// The desktop update test (`desktop-update-e2e.yml`): its pull request job, which forks' code runs, names no
    /// secret and no environment, and its build action reads none; only the staging job runs in
    /// `desktop-staging`, never on a pull request, whose only secrets are the staging bucket's token and the account ID.
    #[test]
    fn the_update_tests_pull_request_job_should_hold_no_secret() {
        let ids = job_ids(UPDATE_E2E);
        assert_eq!(ids, ["local", "staging"]);
        let job = |id: &str| {
            jobs(UPDATE_E2E)
                .into_iter()
                .find(|(job, _)| *job == id)
                .map(|(_, lines)| lines.join("\n"))
                .unwrap_or_default()
        };
        let local = job("local");
        assert!(local.contains("if: ${{ github.event_name == 'pull_request' }}"));
        // The job's own lines, and every local action it uses (the build action among them).
        let actions: Vec<String> = local
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_prefix("- uses: $/")
                    .or_else(|| line.trim().strip_prefix("uses: $/"))
            })
            .map(|path| repository_file(&format!("{path}/action.yml")).unwrap_or_else(|| panic!("{path}/action.yml")))
            .collect();
        assert!(
            actions.iter().any(|action| action == UPDATE_BUILDS),
            "the job builds with desktop-update-builds"
        );
        for forbidden in ["secrets.", "environment:"] {
            assert!(!local.contains(forbidden), "the pull request job names {forbidden}");
            assert!(
                actions.iter().all(|action| !action.contains(forbidden)),
                "a local action the pull request job uses names {forbidden}"
            );
        }
        let staging = job("staging");
        assert!(staging.contains("if: ${{ github.event_name != 'pull_request'"));
        assert!(staging.contains("environment: desktop-staging"));
        assert!(
            staging.contains("max-parallel: 1"),
            "staging legs share the channel's manifest"
        );
        // The names the job reads after `secrets.`, never their values.
        let names: Vec<&str> = staging
            .split("secrets.")
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next())
            .collect();
        // Exactly these: the staging bucket's token, its S3 Access Key ID, and the account.
        let allowed = [
            "CLOUDFLARE_STAGING_R2_TOKEN",
            "STAGING_R2_ACCESS_KEY_ID",
            "CLOUDFLARE_ACCOUNT_ID",
        ];
        let unexpected = names.iter().filter(|name| !allowed.contains(name)).count();
        assert_eq!(unexpected, 0, "the staging job reads another secret");
        let read = allowed.iter().filter(|name| names.contains(name)).count();
        assert_eq!(read, allowed.len(), "the staging job lacks one of its secrets");
    }

    /// GitHub blocks `pull_request_target` by default in public repositories from December 2, 2026,
    /// and it runs with a writable token for any fork's PR: no workflow uses it.
    #[test]
    fn no_workflow_should_trigger_on_pull_request_target() {
        // Any form: `on: pull_request_target`, `on: [push, pull_request_target]` or a key under `on:`.
        let triggers = |text: &str| {
            text.lines()
                .map(|line| line.split('#').next().unwrap_or_default())
                .any(|code| code.contains("pull_request_target"))
        };
        let using: Vec<String> = workflow_files()
            .into_iter()
            .filter(|path| triggers(&repository_file(path).unwrap_or_default()))
            .collect();
        assert!(
            using.is_empty(),
            "these workflows trigger on pull_request_target: {using:?}"
        );
    }

    #[test]
    fn top_level_value_should_read_only_its_own_block() {
        let workflow = "concurrency:\n  group: x\n  # cancel-in-progress: false\n  cancel-in-progress: true # why\njobs:\n  a:\n    cancel-in-progress: false\n";
        assert_eq!(
            top_level_value(workflow, "concurrency", "cancel-in-progress:"),
            Some("true".to_owned())
        );
    }

    /// The native Rust legs of ci.yml's `changes` job, as JSON objects.
    fn rust_legs(workflow: &str) -> Vec<serde_json::Value> {
        legs_in_step(workflow, "Choose the native Rust legs")
    }

    /// The `legs='[ … ]'` list of the `changes` job's step named `step`.
    fn legs_in_step(workflow: &str, step: &str) -> Vec<serde_json::Value> {
        let lines = lines_of(workflow, "jobs", "changes");
        let named = lines
            .iter()
            .position(|l| l.trim() == format!("- name: {step}"))
            .unwrap_or(lines.len());
        let start = lines
            .iter()
            .skip(named)
            .position(|l| l.trim() == "legs='[")
            .map_or(lines.len(), |n| named + n);
        let end = lines
            .iter()
            .skip(start)
            .position(|l| l.trim() == "]'")
            .map_or(start, |n| start + n);
        let json = format!("[{}]", lines.get(start + 1..end).unwrap_or_default().join("\n"));
        serde_json::from_str(&json).unwrap_or_default()
    }

    fn platform(leg: &serde_json::Value) -> &str {
        leg.get("platform")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
    }

    /// Todos X9a, X13: five native Rust legs on every run; macOS x64 runs only in the nightly.
    #[test]
    fn ci_should_list_every_native_rust_leg_but_macos_x64() {
        let legs = rust_legs(CI);
        let platforms: Vec<&str> = legs.iter().map(platform).collect();
        assert_eq!(
            platforms,
            [
                "linux-x64",
                "linux-arm64",
                "macos-arm64",
                "windows-x64",
                "windows-arm64"
            ]
        );
    }

    /// Todo X9a: the `rust` matrix is the `changes` job's list.
    #[test]
    fn the_rust_matrix_should_read_the_changes_jobs_list() {
        assert!(
            lines_of(CI, "jobs", "rust")
                .iter()
                .any(|l| l.trim() == "include: ${{ fromJSON(needs.changes.outputs.rust-legs) }}")
        );
    }

    /// Todo X10b: the desktop job runs the `changes` job's legs, and each leg saves its pass under
    /// the name that job looks up: `desktop-passed-<key>-<os>`.
    #[test]
    fn each_desktop_leg_should_save_its_pass_where_the_changes_job_looks() {
        let changes = lines_of(FULL, "jobs", "changes");
        let looks_up = changes.iter().any(|l| l.contains(r#"key="desktop-passed-$KEY-""#))
            && changes
                .iter()
                .any(|l| l.contains(r#"--arg prefix "desktop-passed-$KEY-""#));
        let lines = lines_of(FULL, "jobs", "desktop");
        let saves = lines
            .iter()
            .any(|l| l.trim() == "include: ${{ fromJSON(needs.changes.outputs.desktop-legs) }}")
            && lines
                .iter()
                .any(|l| l.contains("desktop-passed-$(cargo xtask desktop-key)-$OS"))
            && lines.iter().any(|l| l.trim() == "key: ${{ steps.passed.outputs.key }}");
        assert_eq!([looks_up, saves], [true; 2]);
    }

    /// The fast lane's macOS Arm64 Rust leg runs the render goldens on the `render` flag, so a PR
    /// waits for no extra Mac, and the full lane has no Mac job of its own but the desktop leg.
    #[test]
    fn the_render_goldens_should_be_a_step_of_the_macos_arm64_rust_leg() {
        let rust = lines_of(CI, "jobs", "rust");
        let guarded =
            "if: ${{ !cancelled() && matrix.platform == 'macos-arm64' && needs.changes.outputs.render == 'true' }}";
        assert_eq!(
            [
                rust.iter().any(|l| l.trim() == "cargo xtask render-golden"),
                rust.iter()
                    .filter(|l| l.trim().trim_start_matches("- ") == guarded)
                    .count()
                    == 2,
                !FULL.contains("render-golden"),
            ],
            [true; 3]
        );
    }

    /// Todo X10c: the schedule analyses every language `cargo xtask changes` can name,
    /// and the matrix is the `changes` job's list.
    #[test]
    fn codeql_should_analyse_every_language_on_main_and_the_changed_ones_on_a_pr() {
        let changes = lines_of(CODEQL, "jobs", "changes");
        let all = changes
            .iter()
            .find_map(|l| l.split("echo 'codeql=").nth(1)?.split('\'').next())
            .and_then(|list| serde_json::from_str::<Vec<String>>(list).ok());
        let matrix = lines_of(CODEQL, "jobs", "analyze")
            .iter()
            .any(|l| l.trim() == "language: ${{ fromJSON(needs.changes.outputs.languages) }}");
        assert_eq!(
            (all, matrix),
            (Some(crate::changes::CODEQL_LANGUAGES.map(String::from).to_vec()), true)
        );
    }

    /// Todo X9a: the nightly checks Rust on macOS x64, after the benchmarks, and reports it.
    #[test]
    fn nightly_should_check_rust_on_macos_x64_after_the_benchmarks() {
        let job = lines_of(NIGHTLY, "jobs", "rust-macos-x64");
        assert_eq!(
            [
                job.iter().any(|l| l.trim() == "runs-on: macos-15-intel"),
                job.iter().any(|l| l.trim() == "- run: cargo xtask check rust"),
                needs(NIGHTLY, "rust-macos-x64") == ["bench"],
                needs(NIGHTLY, "report").contains(&"rust-macos-x64"),
            ],
            [true; 4]
        );
    }

    /// Todo X14b: pull requests' Rust legs skip advisories, which the nightly checks once a day and
    /// reports through `report`.
    #[test]
    fn advisories_should_run_in_the_nightly_and_not_on_pull_requests() {
        let skip = format!("{}: \"1\"", crate::SKIP_ADVISORIES_ENV);
        let pull_request_legs_skip = lines_of(CI, "jobs", "rust").iter().any(|l| l.trim() == skip);
        let nightly_checks = lines_of(NIGHTLY, "jobs", "advisories")
            .iter()
            .any(|l| l.trim() == "- run: cargo xtask deny advisories");
        assert_eq!(
            [
                pull_request_legs_skip,
                nightly_checks,
                needs(NIGHTLY, "report").contains(&"advisories")
            ],
            [true; 3]
        );
    }

    #[test]
    fn rust_legs_should_read_nothing_from_a_workflow_without_the_list() {
        assert_eq!(
            rust_legs("jobs:\n  changes:\n    steps: []\n"),
            Vec::<serde_json::Value>::new()
        );
    }

    /// Todo X12: the runtime matrix comes from the `changes` job, which lists the three browsers
    /// and the server leg, and each leg passes its suites to `pdf-runtimes`.
    #[test]
    fn pdf_runtimes_should_take_its_legs_and_suites_from_the_changes_job() {
        let groups: Vec<String> = legs_in_step(CI, "Choose the runtime legs")
            .iter()
            .filter_map(|leg| leg.get("group").and_then(serde_json::Value::as_str).map(str::to_owned))
            .collect();
        let job = lines_of(CI, "jobs", "pdf-runtimes");
        assert_eq!(
            (
                groups,
                job.iter()
                    .any(|l| l.trim() == "include: ${{ fromJSON(needs.changes.outputs.runtime-legs) }}"),
                job.iter()
                    .filter(|l| l.trim() == "SUITES: ${{ matrix.suites }}")
                    .count(),
            ),
            (
                ["chromium", "firefox", "webkit", "servers"].map(String::from).to_vec(),
                true,
                3
            )
        );
    }

    /// The `changes` outputs a job's `if` names (`code`, `rust`, `ts`, …), in order.
    fn flags_of(workflow: &str, job: &str) -> Vec<String> {
        let lines = lines_of(workflow, "jobs", job);
        lines
            .iter()
            .filter(|l| l.trim_start().starts_with("if:"))
            .take(1)
            .flat_map(|l| l.split("needs.changes.outputs.").skip(1))
            .map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect()
            })
            .collect()
    }

    /// The flag `gate` holds each job of `workflow` to, read from its shell: the `case` lines
    /// (`a | b) needed=$FLAG ;;`, or none for `needed=true`), then its default (a `*)` line, or
    /// `needed=$FLAG` before the `case`).
    fn gate_flag(workflow: &str, gate: &str, job: &str) -> Option<String> {
        let lines = lines_of(workflow, "jobs", gate);
        let flag_of = |line: &str| {
            // `$DESKTOP_E2E` holds the job to the `desktop-e2e` output.
            line.split("needed=$").nth(1).map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .map(|c| if c == '_' { '-' } else { c.to_ascii_lowercase() })
                    .collect::<String>()
            })
        };
        // A job listed with `needed=true` (the lockfile check, todo X11) runs on no flag.
        let listed = lines.iter().find_map(|l| {
            let (jobs, _) = l.trim().split_once(") needed=")?;
            jobs.split('|').any(|j| j.trim() == job).then(|| flag_of(l))
        });
        let default = lines
            .iter()
            .find(|l| l.trim().starts_with("*) needed=$"))
            .or_else(|| lines.iter().find(|l| l.trim().starts_with("needed=$")))
            .and_then(|l| flag_of(l));
        listed.unwrap_or(default)
    }

    /// Todos X9b, X9c: every job a gate needs runs on the one flag that gate holds it to, so a
    /// job added on one flag and left to the gate's default fails here.
    #[test]
    fn every_job_should_run_on_the_flag_its_gate_holds_it_to() {
        let mut wrong: Vec<String> = Vec::new();
        for (workflow, gate) in [(CI, "fast-gate"), (FULL, "gate")] {
            for job in needs(workflow, gate).into_iter().filter(|j| *j != "changes") {
                let expected: Vec<String> = gate_flag(workflow, gate, job).into_iter().collect();
                if flags_of(workflow, job) != expected {
                    wrong.push(format!(
                        "{gate}: {job} runs on {:?}, held to {expected:?}",
                        flags_of(workflow, job)
                    ));
                }
            }
        }
        assert_eq!(wrong, Vec::<String>::new());
    }

    #[test]
    fn gate_flag_should_hold_an_always_needed_job_to_no_flag() {
        let workflow = "jobs:\n  g:\n    steps:\n      - run: |\n          case \"$job\" in\n            lockfile) needed=true ;;\n            *) needed=$TS ;;\n          esac\n";
        assert_eq!(gate_flag(workflow, "g", "lockfile"), None);
    }

    #[test]
    fn gate_flag_should_prefer_a_case_line_over_the_default() {
        let workflow = "jobs:\n  g:\n    steps:\n      - run: |\n          needed=$CODE\n          case \"$job\" in\n            a | b) needed=$RUST ;;\n          esac\n";
        assert_eq!(
            [gate_flag(workflow, "g", "b"), gate_flag(workflow, "g", "c")],
            [Some("rust".to_owned()), Some("code".to_owned())]
        );
    }

    #[test]
    fn gate_flag_should_read_an_underscore_as_the_outputs_hyphen() {
        let workflow = "jobs:\n  g:\n    steps:\n      - run: |\n          needed=$CODE\n          case \"$job\" in\n            e) needed=$DESKTOP_E2E ;;\n          esac\n";
        assert_eq!(gate_flag(workflow, "g", "e"), Some("desktop-e2e".to_owned()));
    }

    /// Every workflow installs the cargo-nextest and cargo-deny that doctor.rs pins.
    #[test]
    fn every_workflow_should_install_the_pinned_nextest_and_deny() {
        let pins = [
            ("cargo-nextest@", crate::doctor::CARGO_NEXTEST_VERSION),
            ("cargo-deny@", crate::doctor::CARGO_DENY_VERSION),
        ];
        let mut off: Vec<String> = Vec::new();
        for path in workflow_files() {
            let text = repository_file(&path).unwrap_or_default();
            for (tool, version) in pins {
                for found in text.split(tool).skip(1) {
                    let found: String = found.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                    if found != version {
                        off.push(format!("{path}: {tool}{found}, want {version}"));
                    }
                }
            }
        }
        assert_eq!(off, Vec::<String>::new());
    }

    #[test]
    fn keys_under_should_stop_at_the_next_top_level_key() {
        let workflow = "name: x\non: # triggers\n  push:\n    branches: [main]\n  # a comment\n  schedule:\n    - cron: \"0 1 * * *\"\npermissions:\n  contents: read\n";
        let ids: Vec<&str> = keys_under(workflow, "on").into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["push", "schedule"]);
        assert_eq!(
            lines_of(workflow, "on", "push"),
            ["    branches: [main]", "  # a comment"]
        );
    }

    /// The value after `key` on the first line that starts with it, without indentation, a
    /// trailing ` #` comment or quotes.
    fn pinned<'a>(file: &'a str, key: &str) -> Option<&'a str> {
        file.lines()
            .find_map(|l| l.trim_start().strip_prefix(key))
            .map(|v| v.split(" #").next().unwrap_or_default().trim().trim_matches('"'))
    }

    #[test]
    fn pinned_should_drop_quotes_and_a_trailing_comment() {
        let file = "env:\n  # V: old\n  V: \"1.2.3\" # why\n";
        assert_eq!(pinned(file, "V:"), Some("1.2.3"));
    }

    #[test]
    fn isolate_rust_home_should_install_the_linux_runner_images_rustup() {
        const ACTION: &str = include_str!("../../../.github/actions/isolate-rust-home/action.yml");
        const IMAGE: &str = include_str!("../../../tools/ci-runner/linux/Dockerfile");
        let image = pinned(IMAGE, "ARG RUSTUP_VERSION=");
        assert!(
            image.is_some(),
            "the Linux runner's Dockerfile has no `ARG RUSTUP_VERSION=`"
        );
        assert_eq!(pinned(ACTION, "RUSTUP_VERSION:"), image);
    }

    /// One pin for install-action, in `.github/actions/install-tools`.
    #[test]
    fn install_action_should_run_only_through_install_tools() {
        let actions = action_files().into_iter().filter(|p| !p.contains("/install-tools/"));
        let mut direct: Vec<String> = Vec::new();
        for path in workflow_files().into_iter().chain(actions) {
            let text = repository_file(&path).unwrap_or_default();
            for (i, line) in text.lines().enumerate() {
                if !line.trim_start().starts_with('#') && line.contains("taiki-e/install-action") {
                    direct.push(format!("{path}:{}", i + 1));
                }
            }
        }
        assert_eq!(
            direct,
            Vec::<String>::new(),
            "use ./.github/actions/install-tools instead"
        );
    }

    #[test]
    fn needs_should_read_a_single_job_id() {
        let workflow = "on:\n  push:\njobs:\n  a:\n    run: x\n  b:\n    needs: a\n";
        assert_eq!(needs(workflow, "b"), ["a"]);
    }

    #[test]
    fn needs_should_read_a_list_biome_moved_to_the_next_line() {
        let workflow = "jobs:\n  report:\n    needs:\n      [build, test]\n    runs-on: x\n";
        assert_eq!(needs(workflow, "report"), ["build", "test"]);
    }

    #[test]
    fn needs_should_ignore_a_trailing_comment() {
        let workflow =
            "on:\n  push:\njobs:\n  a:\n    run: x\n  b:\n    needs: a # why\n  c:\n    needs: [a, b] # why\n";
        assert_eq!(needs(workflow, "b"), ["a"]);
        assert_eq!(needs(workflow, "c"), ["a", "b"]);
    }

    #[test]
    fn dependents_should_follow_needs_through_other_jobs() {
        let workflow =
            "on:\n  push:\njobs:\n  a:\n    run: x\n  b:\n    needs: a\n  c:\n    needs: [b]\n  d:\n    run: y\n";
        assert_eq!(dependents(workflow, "a"), ["b", "c"]);
    }

    #[test]
    fn missing_from_should_report_a_job_left_out_of_the_gate() {
        let workflow = "on:\n  push:\njobs:\n  a:\n    run: x\n  b:\n    run: y\n  g:\n    needs: [a]\n";
        assert_eq!(missing_from(workflow, "g"), ["b"]);
    }

    #[test]
    fn job_ids_should_read_a_job_with_a_trailing_comment_and_skip_comment_lines() {
        let workflow = "on:\n  push:\njobs:\n  # note:\n  a: # first\n    run: x\n";
        assert_eq!(job_ids(workflow), ["a"]);
    }

    #[test]
    fn needs_should_not_read_the_next_jobs_needs() {
        let workflow = "on:\n  push:\njobs:\n  a:\n    run: w\n  g:\n    run: x\n  b:\n    needs: [a]\n";
        assert_eq!(needs(workflow, "g"), Vec::<&str>::new());
    }

    #[test]
    fn job_ids_should_ignore_keys_outside_jobs() {
        let workflow = "on:\n  push:\n  pull_request:\njobs:\n  a:\n    steps:\n";
        assert_eq!(job_ids(workflow), ["a"]);
    }
}
