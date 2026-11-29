---
id: B-261129-ci-rust-cache
status: todo
requested: 2026-11-29
area: tooling
size: s
priority: -5
request: R-2611290034-f95d
---

# CI gate builds the Rust workspace from scratch on every run

`.github/workflows/check.yml` runs the prek gate, now with cargo fmt, clippy, test and doc, without a cargo cache;
the timeout is 30 minutes. Add a pinned cache action (full commit SHA) keyed on `Cargo.lock` and
`rust-toolchain.toml`, and measure the run time before and after.

**Done when.** Two runs on the same lock file show the second one faster, numbers in the item's commit.
