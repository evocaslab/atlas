# evocaslab-atlas-speed: counted benchmarks

Instructions of `layout_themed` (columns orientation) on a synthetic model of 50 and of 200 boxes, counted by
[Gungraun](https://gungraun.github.io/gungraun/latest/html/) on Callgrind, cache simulation off. Time is not measured.
The crate is never published and nothing here sets a limit yet.

Benchmarks: `layout::layout::themed boxes_50` and `boxes_200`. The names key the baselines: do not rename them.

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
