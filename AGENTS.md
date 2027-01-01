# atlas: instructions for AI agents

Seed repo for the architecture-model tool (name `atlas` for now, R-2611251529-8a7d). Read [README.md](README.md) and [docs/extraction.md](docs/extraction.md).

- General practices live in HQ (`~/dev/hq/practices/`, index `README.md`); this repo's rules win where they differ.
- The code lives here: `crates/atlas` (`evocaslab-atlas`, CLI + library), `crates/diagram` (`evocaslab-atlas-diagram`:
  model, layout, render), `crates/diagram-wasm` (the layout engine the HTML page embeds). Rust rules: no `unwrap` or
  `expect` outside tests, `#[expect]` with a reason instead of `#[allow]`, every public item documented.
- Gate: `just q-check` (prek: fmt, clippy `-D warnings`, test, doc, wasm fingerprint, needs). A change to the wasm
  crate's sources needs `just wasm-build` and the new `crates/diagram/assets/diagram.wasm` in the same commit.
  Where a local build is refused: `git add` the sources, run `just wasm-hosted` (`wasm.yml` builds them on a runner
  from a patch; nothing is pushed first) and commit them with the two files it brings back.
- Test fixtures are synthetic (a made-up library, bookshop and shop); never copy a real project's model, schema or
  names into `tests/`.
- Recipes: `<prefix>-<action>` with a group and one comment line ([HQ just-task-runner](https://hq.evocaslab.com/id/P-wndaf/just-task-runner)).

  | Prefix | Group | Area |
  | --- | --- | --- |
  | `q-` | `quality` | gate and its parts: fmt, clippy, test, doc, deny, ommascan |
  | `wasm-` | `wasm` | build and check the committed layout engine |
  | `atlas-` | `atlas` | run the CLI on a workspace |
  | `docs-` | `docs` | the docs site at https://docs.evocaslab.com/atlas/: `docs-site`, `docs-site-check` |
- Docs site: `scripts/docs_site.py` renders `docs/site/` and the pages in `docs/*.md` into `_site/` (deployed by
  `pages.yml`); a change to a command, flag or page updates the site source in the same commit
  (HQ practice `docs-site`). The `docs-site` hook fails on a
  script, inline style, event handler or broken link.
- Backlog: the tasks live in HQ's backlog hub, not in `docs/backlog/` files; see [Tasks live in HQ](#tasks-live-in-hq) below.
- Needs: `needs.yaml` states what the repo needs per context; add a new need in the commit that introduces it, then run `needs lint` and `render` (the README table is generated; never copy a pinned version into it; [HQ needs-by-context](https://hq.evocaslab.com/id/P-thgyd/needs-by-context)).
- Push every commit right away; keep `main` equal to `origin/main`.
- The README is the front door: it starts with how to run the repo and is updated in the same commit as any change to a command, recipe, config key, check or layout; run its Quick start once before landing ([HQ docs-match-code](https://hq.evocaslab.com/id/P-82k2h/docs-match-code#the-readme-is-the-front-door)).
- Change repo files with the Edit and Write tools, never `cat >`, `sed -i` or a heredoc through Bash: the command guard denies them and every denial costs a turn. For a change in many files, Write a script and run it. Reasons: [practices/agent-instructions.md](https://hq.evocaslab.com/id/P-rsbb0/agent-instructions).
- Conformance: edit-rule-present, dev-flow
- Refactoring ([HQ page](https://hq.evocaslab.com/id/P-5yxmr/refactoring-and-smells)): a refactor is its own commit ("refactor: <technique>"), tests and golden files stay byte-identical, and code without a test gets a characterization test first. A real smell the lints do not count is a backlog item here, not a drive-by edit.
- TDD ([HQ page](https://hq.evocaslab.com/id/P-zg25a/tdd)): an item's Done-when lines are the test list; a behaviour change names one test per line in the hand-back. Output of the model, exporters and renderer is pinned by golden files; a changed golden needs a behaviour commit with its own reason.
- Where a local `cargo test` is refused, see tests fail (or regenerate goldens) on a throwaway draft PR: run `cargo test --no-fail-fast` in a step of `check.yml`, print `git diff --binary | gzip | base64` for changed goldens, and add a comment line to `docs/architecture/dev-flow/atlas.yaml` (the pre-push `dev-flow` check asks for it). Close the PR and delete the branch; never merge it.
- Boundaries ([HQ page](https://hq.evocaslab.com/id/P-gjv9z/service-boundaries)): [docs/boundaries.md](docs/boundaries.md) says what a word means in the model vs the renderer; a word with two meanings gets a row there in the commit that adds it. The two stay one workspace until a reason from the HQ page holds.

## Dev flow

Repo kind: **tooling** (a CLI and libraries; no deployed service). Flow: [HQ practices/dev-flow.md](https://hq.evocaslab.com/id/P-d3vf1/dev-flow);
the model is `docs/architecture/dev-flow` (Atlas; `evocaslab-atlas validate docs/architecture/dev-flow`).

| Tier | Where | What runs |
| --- | --- | --- |
| T0 commit | prek hooks (`.pre-commit-config.yaml`) | whitespace, YAML/JSON, REUSE, gitleaks, zizmor, `dossier`, fmt, clippy, doc, wasm fingerprint and import kinds, `page-a11y` (golden pages), needs, no-backlog-files, `dev-flow` (`tierline check`) |
| T1 push | `just q-check`, the pre-push hook | the same hooks on all files, plus `cargo test` (pre-push stage), before hand-back |
| T2 landing | `check.yml` on a pull request, required check `gate` | the same hooks on a runner; no browser or e2e layer exists. The `action` job runs `action.yml` on Linux and Windows (not required; macOS is T4). `autofix.yml` commits formatter changes to an own pull request, runs the gate on that commit merged with the base branch and reports it as the status `gate` |
| T3 main | `check.yml` on push to main | the same gate again; nothing heavier to add |
| T4 nightly | `nightly.yml`, daily at 02:13 UTC and by hand | the same hooks, then `gitleaks-history` over the whole git history; a second job runs `just q-deny` (cargo-deny). `nightly-macos.yml`, daily at 03:17 UTC, by hand and before a release, runs the `action` job on macOS; its `verdict` job says NOT RUN when no runner came |

- A red T4 blocks the next release tag, never a landing. `just q-ommascan` stays manual.
- `speed.yml` (pull requests, daily at 03:43 UTC and by hand) reports the layout's instruction counts against the base
  ([crates/speed](crates/speed/README.md)). It is no tier: it sets no limit and blocks neither a landing nor a release.
- Environments: none. A tag `vX.Y.Z` runs `release.yml`, which first waits for `nightly-macos.yml` to pass on the tag (no runner: rerun the failed jobs), then creates a GitHub release with that version's `CHANGELOG.md` section as its notes (it fails if there is none) and adds the
  `evocaslab-atlas` binary archives for seven targets (the org's rust-cli-release workflow); nothing goes to a registry. `just release <version> [push]` runs the release checks and `just q-check`, then tags; it
  pushes the tag only with `push` (HQ's `just repos-release … --apply` passes it). The tag is pushed only on the maintainer's word. No smoke recipe.
- Changelog: every user-visible change adds its entry under `## [Unreleased]` in `CHANGELOG.md` in the same commit; the
  release section is cut from it at the tag. Internal-only changes are not listed.
- A refusal at commit or landing is fixed at its cause on the branch, then run again. Never `--no-verify` or `SKIP=`,
  never a hand-written push to main; a weakened gate needs a `Gate-change:` line.
- WIP is committed and pushed to the work branch too. An unlanded or WIP branch merges `origin/main` first, then
  continues, and lands only by the dev flow.

## Tasks live in HQ

This repo keeps no `docs/backlog/B-*.md` files: its tasks live in HQ's backlog (`backlog_repo.source = hub`,
exported at `b39e45cc49fc6fc4a389b400862be0b13c9bdff2`). Pick, claim, note, file and close them with the `hq` MCP (`backlog_next`,
`backlog_file`, `backlog_done`) or `hq backlog`; the `no-backlog-files` hook refuses an item file. The old
text of an item: `git show b39e45cc49fc6fc4a389b400862be0b13c9bdff2:docs/backlog/<id>.md`. Practice:
[tasks-in-hq](https://hq.evocaslab.com/id/P-s0srp/tasks-in-hq).
