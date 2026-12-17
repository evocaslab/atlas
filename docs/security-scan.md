# Security scan record

Recipe: `just q-ommascan` (the `ommascan` binary on `PATH`, `OMMASCAN_RULES` set to ommascan's `rules/` directory; Semgrep
through `uvx`). It runs `ommascan scan static .` and fails on medium and above.

| Date | Ommascan | Result |
| --- | --- | --- |
| 2026-11-24 | `main` build, Semgrep, osv, gitleaks | Clean: 0 active findings, 1 suppressed inline. |

Finding recorded:

- `agent-pipe-to-shell` at `needs.yaml:9`: the `fix:` text for `uv` is the official installer one-liner. It is a hint
  string shown to a person, never run by a script. Suppressed inline with a reason (`# omma:ignore`).

Not covered: DAST (this repo has no web app yet) and the CI workflows (an ommascan step in `check.yml` waits until a
release of the tool can be installed there).
