# evocaslab-atlas-speed: counted benchmarks

Instructions of `layout_themed` (columns orientation) on a synthetic model of 25, 50 and 200 boxes, counted by
[Gungraun](https://gungraun.github.io/gungraun/latest/html/) on Callgrind, cache simulation off. Time is not measured.
The crate is never published and nothing here sets a limit yet.

Benchmarks: `layout::layout::themed boxes_25`, `boxes_50` and `boxes_200`. The names key the baselines: do not rename
them. 25 to 50 shows growth on one code path; above 120 boxes the ordering skips its block moves (`BLOCK_MOVE_LIMIT`
in `crates/diagram/src/layout/order.rs`), so 200 measures the other path. There is no `boxes_100`: with the block moves
it counts 111 billion instructions, more than a 30-minute hosted job holds.

## In CI

[speed.yml](../../.github/workflows/speed.yml) runs on every pull request, daily and by hand, on `ubuntu-26.04`. It
counts the base first and then the head in one job: the base of a pull request is its base commit, else the last release
tag. A base without this crate gives "no baseline". [report.py](report.py) writes the table into the job summary and,
where a count grew, the functions that grew (their own instructions, and atlas functions with what they call). The
`speed` artifact keeps Gungraun's summary JSON and the Callgrind files. It is a report: no limit is set and it is not
part of the required `gate` check.

## Measured spread

2026-12-28, commit `88e0255`, one `ubuntu:26.04` container (Valgrind 3.26.0, Rust 1.100.0), 6 GB and 4 CPUs, x86-64,
ten runs of one build:

| Benchmark | Min instructions | Max instructions | Spread |
| --- | --- | --- | --- |
| `boxes_50` | 6 620 104 819 | 6 620 104 819 | 0 |
| `boxes_200` | 13 534 967 524 | 13 534 967 524 | 0 |

At `88e0255` the output and consumer boxes were still marked `unknown`, which the validator rejects; the input was fixed
after these runs, so do not use the absolute numbers. This says nothing about another CPU model, a rebuild on another path or another compiler. One run of both took 86 s to
111 s.

The two sizes take different paths: above 120 boxes the ordering skips its block moves (`BLOCK_MOVE_LIMIT` in
`crates/diagram/src/layout/order.rs`). So the ratio between them does not show how one path grows with the model.

## Run

Linux with Valgrind, and `gungraun-runner` of the same version as `gungraun` in `Cargo.lock`
(`cargo install --locked --version 0.20.1 gungraun-runner`):

```bash
cargo bench -p evocaslab-atlas-speed --bench layout
```

In a container add `-- --allow-aslr=yes`. Ten runs in a stock `ubuntu:26.04`, from the repo root:

```bash
docker run --rm --name atlas-speed-bench --memory=6g --memory-swap=6g --cpus=4 -v "$PWD":/src:ro ubuntu:26.04 /src/crates/speed/run-in-container.sh 10
```
