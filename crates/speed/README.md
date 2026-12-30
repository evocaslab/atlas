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

2026-12-29, commit `e8f8b66`, one `ubuntu:26.04` container (Valgrind 3.26.0, Rust 1.100.0, gungraun 0.20.1), 6 GB and
4 CPUs, x86-64, ten runs of one build:

| Benchmark | Min instructions | Max instructions | Spread |
| --- | --- | --- | --- |
| `boxes_25` | 437 773 128 | 437 773 128 | 0 |
| `boxes_50` | 6 633 223 164 | 6 633 223 164 | 0 |
| `boxes_200` | 2 342 409 889 | 2 342 409 889 | 0 |

Two hosted runs of one source gave counts within 101 instructions of each other. This says nothing about another
compiler or C library: the container and the hosted runner differ by up to 0.2 %, so compare only within one job.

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
