# Git workflow

How changes get from an idea to `main`. The short version: **one worktree, one branch and one PR per piece of work, always branched from an up-to-date `main`.**

**MUST**/**SHOULD** are rules. *Recommendation* marks advice.

## 1. Repository setup: a bare clone with worktrees

We keep the repository as a **bare clone** and check out each branch in its own [worktree](https://git-scm.com/docs/git-worktree). Several pieces of work (yours, or parallel agents') can then be in progress at once without stashing, switching branches or rebuilding over each other's files.

```
lamina.git/                  # bare repository (no working files of its own)
├── main/                    # worktree for main: read-only reference, used to update main
├── docs-code-organization/  # worktree for branch docs/code-organization
└── feat-xref-repair/        # worktree for branch feat/xref-repair
```

One-time setup (if you don't already have it):

```sh
git clone --bare git@github.com:laudebugs/laminapdf.git lamina.git
cd lamina.git
# A bare clone has no remote-tracking refspec; add one so `git fetch` updates origin/*.
git config remote.origin.fetch '+refs/heads/*:refs/remotes/origin/*'
git fetch origin
git worktree add main main
```

## 2. Starting work

- **MUST:** start every piece of work in a **new worktree off up-to-date `main`**. Never commit in the `main` worktree, and never reuse another task's worktree.

```sh
cd lamina.git                                   # the bare repo
git -C main pull --ff-only origin main          # bring main up to date
git worktree add -b <type>/<desc> <type>-<desc> main
cd <type>-<desc>
```

  For example: `git worktree add -b feat/xref-repair feat-xref-repair main`. Name the folder after the branch, with `/` replaced by `-`.
- **MUST NOT:** use `git stash` to move work between worktrees. The stash (`refs/stash`) is shared by every worktree of the repository (refs under `refs/` are shared, except `refs/bisect/*`, `refs/worktree/*` and `refs/rewritten/*`; pseudo-refs such as `HEAD` are per worktree; [git-worktree](https://git-scm.com/docs/git-worktree#_refs)), so you'd pop someone else's changes, or they'd pop yours. Commit work-in-progress on your branch instead (`git commit -m "wip: …"`, squash later).
- Git won't check out the same branch in two worktrees, and that's a feature. Don't override it with `--force`.
- Dependencies and build output (`node_modules/`, `target/`) are per worktree. Run `pnpm install` / `cargo build` in a new worktree. *Recommendation:* set a shared `CARGO_TARGET_DIR` only if disk space hurts, and accept that builds then lock against each other.

### Pick work from the todo board

The [todo board](../todos/README.md) is the work queue. A todo is one pull request of work; its folder is its state: `ready/` → `ongoing/` → `done/`.

- **MUST:** every PR implements exactly one todo, except the exempt PRs below. Pick a todo from `ready/` whose **Depends on** todos are all in `done/` (the "Can start now" list that `cargo xtask todos` prints). If no todo fits, write one from [`TEMPLATE.md`](../todos/TEMPLATE.md) in its own small PR (a board-only PR), then claim it like any other.
- **MUST:** claim the todo before starting, by opening its work PR at once. Its first commit `git mv`s the todo from `ready/` to `ongoing/`, sets **Status** to `ongoing`, updates the links to it and runs `cargo xtask todos`; push it with `[skip ci]` in the commit message, open the PR (a draft is fine) and fill in the todo's **PR** field, all before writing any of the work. The claim changes only the board, so CI has nothing to check yet; the work's first push runs CI as usual. The open PR is the claim: before picking a todo, check the open PRs (`gh pr list`) as well as the board, because only the open PR shows the claim. Nothing is merged to claim, so no claim commit ever lands on `main`, and claims don't make other PRs conflict.
- **MUST:** before the work PR merges, `git mv` the todo from `ongoing/` to `done/` in that PR, set **Status** to `done`, tick its tasks and acceptance criteria (the review and CI items too, in the last review-fix commit, since the merge waits for every check to pass), update the links to it, tick the matching to-dos in its plan, and run `cargo xtask todos`. Anything in its **Post-merge checks** is ticked in a follow-up PR (or noted in the done todo) once it has run.
- **MUST:** if work stops without merging, close the PR; the todo is still in `ready/` on `main`. If what's left is worth recording, add a note to the todo in a board-only PR.
- **Exempt PRs** (no todo needed): Dependabot and other bot PRs, CI and repository-maintenance fixes (e.g. a broken runner, a flaky job), typo/link fixes, bug fixes recorded in [`docs/bugs/`](../bugs/README.md) (the bug's folder is their record; [bug triage](bug-triage.md)), changes to the todo board itself (writing, splitting or reordering todos), and refreshes of the website's progress snapshot. The live site needs no such PR, since its production deploy regenerates the snapshot before each build. To refresh the committed file, which previews and local builds show, fetch `main`, run `cargo xtask progress` from any checkout (it reads the todo files from `origin/main`), and merge the new `apps/site/src/data/progress.json` in a PR of its own. The website's test figures (`apps/site/src/data/proof.json`) are exempt the same way: production regenerates them with `cargo xtask proof snapshot`, which reads `history.jsonl` from `origin/bench-data`, and a PR of its own refreshes the committed file. A refresh of the docs site's benchmark numbers (`apps/docs/src/data/benchmarks.json`, written by `cargo xtask benchmarks` on an idle machine; [`apps/docs/README.md`](../../apps/docs/README.md) has the steps) is exempt the same way.
- **The board is built, never committed:** `cargo xtask todos` builds it from the todo files, reading only the explicit links in each **Depends on** field (comma-separated `[ID](path)` links, or `None`). It prints "Can start now" and the ongoing todos, writes the whole board, with what each todo blocks, to `target/todos/board.md`, and points each **Depends on** link at its todo's current folder. It also checks that **Status** matches the folder, every dependency exists, there are no cycles, and no `done` todo depends on an unfinished one. Todo files have no **Blocks** row, and [`docs/todos/README.md`](../todos/README.md) lists no todos. Derived lists like these would change in every PR that moves a todo, so each merge would make the other open PRs conflict. `cargo xtask check` runs `cargo xtask todos --check`, which fails on a **Depends on** link to an old folder, a **Blocks** row, or a link from that README to a todo file. Both docs checks read only tracked files (what GitHub shows), so `git add` a new todo before running them.
- **Links:** moving a todo changes its path, so update every link to it in the same commit (find them with `git grep -n "<file-name>"`). `cargo xtask docs-links` (part of `cargo xtask check`) fails on any you miss and suggests the todo's new folder. Two PRs can still conflict on one line that links to both their todos, such as a plan's **Todos:** line or a shared dependant's **Depends on**: keep both sides' link changes, then run `cargo xtask todos`.

## 3. Branches

- **MUST:** name branches `<type>/<short-description>`, in kebab-case, where `<type>` is a Conventional Commit type: `feat/xref-repair`, `fix/flate-predictor-bounds`, `docs/code-organization`, `spike/uniffi-ios`.
- **MUST:** branches are short-lived. Rebase onto `origin/main` (`git fetch origin && git rebase origin/main`) instead of merging `main` into your branch.
- **MUST NOT:** push directly to `main`. Every change goes through a pull request.

## 4. Commits

- **MUST:** follow [Conventional Commits 1.0](https://www.conventionalcommits.org/en/v1.0.0/): `type(scope): summary`.
  - Types: `feat`, `fix`, `docs`, `refactor`, `test`, `perf`, `build`, `ci`, `chore`, `spike`.
  - Scope: the crate, package, app or doc area, without the `laminapdf-`/`@laminapdf/` prefix: `feat(core): …`, `fix(wasm): …`, `docs(guidelines): …`.
  - Summary: imperative mood, lowercase, no trailing period, about 72 characters at most.
  - Breaking changes: `feat(core)!: …` and/or a `BREAKING CHANGE:` footer.
- **SHOULD:** each commit builds and passes tests. The body explains *why*, and links issues (`Refs #42`, `Fixes #42`).
- Commits made with an AI agent end with the attribution trailer the agent is configured with (e.g. `Co-Authored-By: …`).

## 5. Pull requests

- **MUST:** one PR per todo, which also claims it (see [§2](#pick-work-from-the-todo-board)); a PR does one thing (a feature, a fix, a doc set). If you find an unrelated problem, open an issue or a separate PR from a new worktree.
- **SHOULD:** keep PRs reviewable: as a rule of thumb, under ~400 changed lines of code, excluding fixtures, lockfiles and generated files. Split large work into a stack of PRs, each mergeable on its own.
- **MUST:** the PR title is a Conventional Commit line (it becomes the squash-merge commit). The description has a **Summary**, a list of **what changed**, **sources/decisions** it relies on (research chapter, ADR, spec section) and a **Test plan**: the commands you ran and what you checked by hand.
- **MUST:** update docs in the same PR. That covers the folder `README.md` index for new docs, `CLAUDE.md` and the file of [`docs/agents/`](../agents/README.md) it names if commands, layout or an API change, and an ADR if the PR makes a significant decision.
- **MUST:** CI is green before merge: format, lint, typecheck, tests and the portability/`unsafe` checks from [`rust.md`](rust.md) and [`typescript.md`](typescript.md) (fast lane, `ci.yml`, with its required `fast-gate` check), and the full lane's required `gate` check (`full.yml`). On a docs-only PR both pass without running their suites; any other change runs them. The docs allowlist, what the suites run and how long they take are in [ADR 0018 §2](../decisions/0018-test-strategy.md#2-ci-lanes)'s implementation note. PR lanes never retry a failed test.
- **MUST:** a PR that changes what a live differential compares runs that differential locally with `--sample` (e.g. `cargo xtask differential --live --xmp --sample 40`) and commits any exception it needs, each with its reason. The full lane runs the same sample on such a PR. A new differential lands with its exceptions file and its sampled step in `full.yml`'s `live-differentials` job; `workflows::differential` checks both.

## 6. Review

- **MUST:** review every PR with `/code-review`, following the [review and merge process](#7-review-and-merge-process) below; that process is the review (branch protection requires no separate approval). Findings and fixes are recorded in commit messages, not PR comments. Fix findings with new commits during review so the reviewer can see what changed, then squash on merge.
- **SHOULD:** reviewers check in this order: correctness and safety (panics, unbounded allocation, `unsafe`), API surface (what became public), boundaries (does core now depend on an edge?), tests (does a test fail without the change?), then docs and style. Anything a tool can enforce is left to the tool.
- **SHOULD:** a regression test for a review finding should fail on the pre-fix code (the spike's `regressions.test.ts` practice).
- **MUST:** merge with **squash merge** by default (the PR title becomes the commit on `main`). Use a rebase merge when every commit in the PR is meaningful on its own. `main`'s branch protection requires linear history, so merge commits are rejected (PR #1 was merged with one before that rule).

## 7. Review and merge process

- **MUST:** after opening a PR, run `/code-review` on it **without** `--comment`: `/code-review high <PR#>`. Non-trivial PRs use effort **high**. Findings are not posted as PR comments.
- **MUST:** load the `write-readable-code` skill before writing or refactoring non-trivial code, in any language, next to the language's own skill.
- **MUST:** when a PR changes code, run that skill's readability review next to `/code-review`: give the diff to a fresh subagent with the skill and none of your own reasoning. Fix its findings in new commits, recorded and counted with the code-review findings. Keep a readability fix in a commit apart from a change of behaviour; a bug found on the way is its own change with its own test. The guidelines win where the skill disagrees with them. Trivial PRs (see the last bullet) skip it.
- **MUST:** draft prose people read with the `/writing` skill. That covers the docs site (pages, guides, `docs/errors/` pages), project documents (plans, ADRs, todos, guidelines, READMEs), PR descriptions, and doc comments longer than one line.
- **MUST:** when a PR adds or changes such prose, run `/writing-review` on it after opening the PR (so the description is included), next to `/code-review`. Fix its findings in new commits, recorded the same way as code-review findings. Writing findings count apart from code findings: after more than 6 of them, run `/writing-review` once more on the fixed prose. Trivial PRs (see the last bullet) skip it.
- **MUST:** the guideline wins when a writing finding conflicts with it (for example a term a guideline fixes, or a heading the todo template requires); say so in the commit message. If the skill's rule looks better, change the guideline in its own PR (CLAUDE.md's rule for any skill-and-guideline disagreement).
- **SHOULD:** the maintainer installs these skills (`write-readable-code`, `/writing`, `/writing-review`) in their own Claude configuration, not in this repository. A session without them says so in the PR description, and the reviewer checks the code against [maintainability](maintainability.md) and the prose against the [writing style](../design/paper/design-language.md#9-writing-style) section of the design language instead.
- **MUST:** fix the findings in new commits. Each fix commit's message lists the findings it addresses and how each was fixed (or why one won't be fixed), so the review is recorded in the history.
- **MUST:** if the first review found **more than 6** issues, run a second, low-effort review after the fixes are pushed (`/code-review low <PR#>`) and record its findings and fixes the same way.
- **SHOULD:** for large diffs, run the review as several scoped passes (by path) so no file is skipped; a pass whose diff was truncated doesn't count.
- **SHOULD:** on a PR that changes the reader, try the change on the preview URL that the **Web reader** workflow comments on the PR ([apps/web/DEPLOY.md](../../apps/web/DEPLOY.md)).
- **MUST:** merge once every finding is fixed or explained in a commit message and CI is green: after the first review's fixes if it found 6 issues or fewer, otherwise after the second review's fixes; and, where the PR needed `/writing-review`, after its fixes (and the second `/writing-review`'s, if it found more than 6). Run `cargo xtask ci` locally before merging. Squash-merge (see §6) with `gh pr merge <PR#> --squash --delete-branch --body "<summary>"`. The `--body` is required: GitHub's default squash body lists every commit message, the claim commit's `[skip ci]` among them, and a `[skip ci]` in the squash commit skips every workflow on `main`. This deletes the remote branch; the local branch is still checked out in its worktree, so Git can't delete it yet, and §8 removes both.
- Trivial PRs (a typo, a link, a one-line config change) need only a single `/code-review low <PR#>`.

## 8. After merge: clean up

```sh
cd lamina.git
gh pr view <type>/<desc> --json state -q .state   # must print MERGED before you delete anything
git worktree remove <type>-<desc>        # first: a branch checked out in a worktree can't be deleted; refuses on uncommitted changes
git branch -D <type>/<desc>              # -D: after a squash or rebase merge Git can't see the branch as merged, so -d refuses
git push origin --delete <type>/<desc>   # only if --delete-branch didn't already delete it
git worktree prune                       # clears entries for folders deleted by hand
git -C main pull --ff-only origin main
```

- **MUST:** remove the worktree once its PR is merged or abandoned. `git worktree list` should show only live work.

## References

- [git-worktree documentation](https://git-scm.com/docs/git-worktree) (`add -b`, `remove`, `prune`, shared vs per-worktree refs)
- [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/)
- GitHub Docs: [About pull request merges](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/incorporating-changes-from-a-pull-request/about-pull-request-merges)
