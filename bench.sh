#!/bin/bash
# Compares rattledex with other Pokemon sprite viewers: the time of a command with hyperfine,
# its peak memory, and the binary's size.
#
# Usage: ./bench.sh [runs] [binary...]
# Defaults to out/rattledex plus zigdex, goosedex, pokeget and krabby where installed.
# ARGS picks what each binary is run with (default: random).
set -euo pipefail

runs=${1:-2000}
shift || true
args=${ARGS:-random}
bins=("$@")
if [ ${#bins[@]} -eq 0 ]; then
    bins=(out/rattledex)
    for b in zigdex goosedex pokeget krabby; do
        if command -v "$b" > /dev/null; then bins+=("$(command -v "$b")"); fi
    done
fi

json=$(mktemp)
trap 'rm -f "$json"' EXIT
cmds=()
for b in "${bins[@]}"; do cmds+=("$b $args"); done
hyperfine -N --warmup 200 --runs "$runs" --export-json "$json" "${cmds[@]}" > /dev/null

python3 - "$json" "$args" "${bins[@]}" <<'PY'
import json, os, shutil, statistics, subprocess, sys

def peak_rss(path, args):
    # Newer hyperfine records memory itself; older ones need GNU time.
    if not os.path.exists("/usr/bin/time"):
        return None
    peak = 0
    for _ in range(50):
        r = subprocess.run(["/usr/bin/time", "-f", "%M", path, *args.split()],
                           stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        peak = max(peak, int(r.stderr.strip().splitlines()[-1]))
    return peak / 1024

results = json.load(open(sys.argv[1]))["results"]
print("%-16s %10s %10s %10s %10s" % ("binary", "mean", "median", "memory", "size"))
for path, r in zip(sys.argv[3:], results):
    if "measurements" in r:
        ms = r["measurements"]
        wall = [m["time_wall_clock"]["value"] for m in ms]
        mem = max(m["memory_peak_resident"]["value"] for m in ms) / 2**20
    else:
        wall = r["times"]
        mem = peak_rss(path, sys.argv[2])
    wall = [w * 1e3 for w in wall]
    print("%-16s %7.3f ms %7.3f ms %s %7.2f MB" % (
        os.path.basename(path), statistics.mean(wall), statistics.median(wall),
        "%6.2f MiB" % mem if mem is not None else "         ?",
        os.path.getsize(path) / 1e6))
PY
