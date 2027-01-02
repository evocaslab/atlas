#!/usr/bin/env bash
# Run the benchmarks N times (default 10) in a stock ubuntu:26.04 container and print min, max and spread of the
# instruction counts. It installs packages, so run it only in a throwaway container with the repo at /src (the
# command is in this folder's README.md).
set -euo pipefail

runs="${1:-10}"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -qq -y --no-install-recommends ca-certificates gcc libc6-dbg libc6-dev rustup valgrind >/dev/null

cd /src
work="$(mktemp -d)"
export CARGO_TARGET_DIR="${work}/target" CARGO_BUILD_JOBS=4 GUNGRAUN_COLOR=never
export PATH="${HOME}/.cargo/bin:${PATH}"
rustup toolchain install --profile minimal "$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)"
version="$(sed -n '/^name = "gungraun"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)"
cargo install --locked --quiet --version "${version}" gungraun-runner
valgrind --version

bench=(cargo bench --locked -p evocaslab-atlas-speed --bench layout)
"${bench[@]}" --no-run
for run in $(seq "${runs}"); do
    echo "== run ${run}"
    "${bench[@]}" -- --allow-aslr=yes 2>&1 | tee -a "${work}/runs.log"
done

echo "== instructions over ${runs} runs"
awk '
    /^layout::/ { name = $2; sub(/:.*/, "", name) }
    /Instructions:/ {
        split($2, now, "|")
        v = now[1] + 0
        if (!(name in n) || v < min[name]) min[name] = v
        if (v > max[name]) max[name] = v
        n[name]++
    }
    END {
        for (name in n)
            printf "%s: runs %d, min %d, max %d, spread %d (%.6f %%)\n",
                name, n[name], min[name], max[name], max[name] - min[name], 100 * (max[name] - min[name]) / min[name]
    }
' "${work}/runs.log"
