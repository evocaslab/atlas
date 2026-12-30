"""Markdown report of the benchmarks: instructions of base and head, and the functions that grew.

Usage: python3 report.py <gungraun output folder> <name of the base>

Reads the Callgrind files with `callgrind_annotate`: `*.out` is the head, `*.out.base@main` the saved base. It reports
only, and sets no limit.
"""

import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

LINE = re.compile(r"^\s*([\d,]+)\s+(.+?)(?: \[[^\]]*\])?$")
# Hashes of legacy symbol names and Callgrind's recursion levels would split one function into several.
SUFFIX = re.compile(r"(::h[0-9a-f]{16})?('\d+)?$")
OWN = "evocaslab_atlas_diagram"
TOP = 5


def annotate(path: Path, *, inclusive: bool) -> tuple[int, Counter[str]]:
    """Total instructions of one Callgrind file, and the instructions of each function."""
    command = ["callgrind_annotate", "--threshold=100", "--show-percs=no", "--auto=no"]
    command.append(f"--inclusive={'yes' if inclusive else 'no'}")
    out = subprocess.run([*command, str(path)], check=True, capture_output=True, text=True).stdout
    total = 0
    functions: Counter[str] = Counter()
    for line in out.splitlines():
        found = LINE.match(line)
        if not found:
            continue
        count = int(found[1].replace(",", ""))
        name = found[2]
        if name == "PROGRAM TOTALS":
            total = count
        elif ":" in name:
            functions[SUFFIX.sub("", name.split(":", 1)[1])] += count
    return total, functions


def growth(base: Path, head: Path, *, inclusive: bool, only: str = "") -> list[str]:
    """Table rows of the functions that gained the most instructions."""
    before = annotate(base, inclusive=inclusive)[1]
    after = annotate(head, inclusive=inclusive)[1]
    grown = sorted(
        ((after[name] - before[name], name) for name in after if only in name and after[name] > before[name]),
        reverse=True,
    )
    return [
        f"| `{name.replace('|', chr(92) + '|')}` | {before[name]:,} | {after[name]:,} | +{delta:,} |"
        for delta, name in grown[:TOP]
    ]


def main() -> None:
    """Print the report."""
    folder, base_name = Path(sys.argv[1]), sys.argv[2]
    heads = sorted(folder.rglob("callgrind.*.out"))
    if not heads:
        sys.exit(f"no Callgrind output under {folder}")
    print("## Instructions (report only, no limit)\n")
    print(f"Base: {base_name}\n")
    print("| Benchmark | Base | Head | Change |")
    print("| --- | --- | --- | --- |")
    grown: list[tuple[str, Path, Path]] = []
    for head in heads:
        name = head.parent.name
        total = annotate(head, inclusive=False)[0]
        base = head.with_name(head.name + ".base@main")
        if not base.exists():
            print(f"| `{name}` | no baseline | {total:,} | |")
            continue
        old = annotate(base, inclusive=False)[0]
        print(f"| `{name}` | {old:,} | {total:,} | {100 * (total - old) / old:+.2f} % |")
        if total > old:
            grown.append((name, base, head))
    for name, base, head in grown:
        for title, inclusive, only in (
            ("own instructions", False, ""),
            ("atlas functions, with what they call", True, OWN),
        ):
            rows = growth(base, head, inclusive=inclusive, only=only)
            if rows:
                print(f"\n### `{name}` grew: {title}\n")
                print("| Function | Base | Head | Growth |")
                print("| --- | --- | --- | --- |")
                print("\n".join(rows))


if __name__ == "__main__":
    main()
