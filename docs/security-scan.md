# Security scan record

Recipe: `just q-ommascan` (the `ommascan` binary on `PATH`, `OMMASCAN_RULES` set to ommascan's `rules/` directory; Semgrep
through `uvx`). It runs `ommascan scan static .` and fails on medium and above.

| Date | Ommascan | Result |
| --- | --- | --- |
| 2026-11-24 | `main` build, Semgrep, osv, gitleaks | Clean: 0 active findings, 1 suppressed inline. |
| 2027-01-02 | HQ's public-readiness check, `public` preset | 5 medium findings: 2 fixed, 3 suppressed inline. After that, none. |

Findings recorded:

- `rust-fs-dynamic-path` (3) in `crates/diagram/src/diff.rs`: a model file names the files to embed, and paths outside
  its folder are read too. Kept by design, suppressed inline; [SECURITY.md](../SECURITY.md#model-files-and-local-files)
  says to render only trusted models.
- `shell-predictable-tmp` (2) in `crates/speed/run-in-container.sh`: fixed with `mktemp -d`.

- `agent-pipe-to-shell` at `needs.yaml:9`: the `fix:` text for `uv` is the official installer one-liner. It is a hint
  string shown to a person, never run by a script. Suppressed inline with a reason (`# omma:ignore`).

Not covered: DAST (this repo has no web app yet) and the CI workflows (an ommascan step in `check.yml` waits until a
release of the tool can be installed there).
