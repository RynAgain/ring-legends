#!/usr/bin/env bash
# Runs the release mutation check on this machine, outside GitHub Actions,
# and leaves one archive to share: mutants-<commit>[-shard-K-N].tar.gz.
#
#   scripts/mutants-local.sh [--base REF] [--jobs N] [--fast] [--shard K/N] [--list] [-- extra cargo-mutants args]
#
# --base   what to diff against (default: the last release tag, as CI does).
#          For new work only use the merge point, e.g. --base 303c172.
# --jobs   mutants built and tested at once (default: cores / 4, at least 1)
# --fast   per mutant run only the quick sim tests (every test binary not in
#          SLOW below, plus the lib tests: about 40 s instead of about 200 s),
#          then re-test each survivor with the full suite before calling it
#          missed. A mutant the fast set catches is caught for good; only the
#          full suite can say missed, so the result matches a plain run.
# --shard  K/N: run only the K-th of N slices (1-based), so N machines or
#          N runs can split the work; the archive name carries the shard.
# --list   only count the mutants, run nothing
#
# Caution: cargo-mutants 27.1 ignores --re and --exclude-re for the "delete
# field ... from struct" mutants: they are always selected (60 in the whole
# crate, 17 in the v0.2.0 diff; --re zzzz still lists them). -f FILE does
# limit them, so scope a filtered run with -f. The script prints what a
# filter selects before a run, and the --fast re-test is scoped by file for
# the same reason, so unrelated delete-field mutants are not re-run.
set -euo pipefail
# Empty arrays are written ${a[@]+"${a[@]}"} for the bash 3.2 macOS ships.

base=""
jobs=$(( $(getconf _NPROCESSORS_ONLN) / 4 ))
(( jobs < 1 )) && jobs=1
list=0
fast=0
shard=""
extra=()
while (( $# )); do
    case "$1" in
        --base) base="$2"; shift 2 ;;
        --jobs) jobs="$2"; shift 2 ;;
        --fast) fast=1; shift ;;
        --shard) shard="$2"; shift 2 ;;
        --list) list=1; shift ;;
        --) shift; extra=("$@"); break ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

cd "$(git rev-parse --show-toplevel)"
command -v cargo-mutants >/dev/null || { echo "cargo-mutants missing: cargo install --locked cargo-mutants" >&2; exit 1; }
[[ -z "$(git status --porcelain --untracked-files=no)" ]] || { echo "commit or stash changes first: the log must match a commit" >&2; exit 1; }

base=${base:-$(git describe --tags --abbrev=0 2>/dev/null || git rev-list --max-parents=0 HEAD)}
commit=$(git rev-parse --short HEAD)
out="mutants-$commit"
[[ -n "$shard" ]] && out="$out-shard-${shard/\//-}"
rm -rf "$out" && mkdir -p "$out"
git diff "$base"..HEAD -- crates/sim > "$out/changes.diff"
if [[ ! -s "$out/changes.diff" ]]; then echo "No sim changes since $base"; exit 0; fi

{
    echo "commit:  $(git rev-parse HEAD)"
    echo "base:    $base ($(git rev-parse "$base"))"
    echo "host:    $(uname -mrs), $(getconf _NPROCESSORS_ONLN) cores"
    echo "rustc:   $(rustc --version)"
    echo "mutants: $(cargo mutants --version)"
    echo "jobs:    $jobs"
    echo "fast:    $fast  shard: ${shard:-all}"
    echo "started: $(date -u +%FT%TZ)"
} > "$out/run.txt"

args=(--package sim --in-diff "$out/changes.diff" --no-shuffle --timeout-multiplier 3 --output "$out")
[[ -n "$shard" ]] && args+=(--shard "$shard")

# Test binaries that take 5 s or more each here; the fast set leaves them out.
SLOW=" treaties gate_world2 warrens gate_m3b plants parties raids gate_m5 climbing_trees mechanisms trees gate_world "
fast_args=(--lib)
for f in crates/sim/tests/*.rs; do
    n=$(basename "$f" .rs)
    [[ "$SLOW" == *" $n "* ]] || fast_args+=(--test "$n")
done

# Shows what a --re filter really selects, so a loose match is seen before hours are spent.
if [[ " ${extra[*]+"${extra[*]}"} " == *" --re "* ]]; then
    echo "Mutants the filter selects (the 'delete field' ones always come along, see the usage note):" >&2
    cargo mutants "${args[@]}" --list ${extra[@]+"${extra[@]}"} | sed 's/^/  /' >&2
fi
if (( list )); then
    cargo mutants "${args[@]}" --list ${extra[@]+"${extra[@]}"} | tee "$out/list.txt" | tail -3
    echo "$(wc -l < "$out/list.txt") mutants against $base"
    exit 0
fi

# caffeinate keeps a Mac awake for the hours this takes; elsewhere run as is.
keep=(); command -v caffeinate >/dev/null && keep=(caffeinate -i)
set +e
if (( fast )); then
    ${keep[@]+"${keep[@]}"} cargo mutants "${args[@]}" --jobs "$jobs" ${extra[@]+"${extra[@]}"} -- "${fast_args[@]}" 2>&1 | tee "$out/console.log"
    code=${PIPESTATUS[0]}
    # Phase 2: survivors of the fast set meet the full suite.
    if [[ -s "$out/mutants.out/missed.txt" ]]; then
        full="$out/full"; rm -rf "$full"; mkdir -p "$full"
        refs=()
        while IFS= read -r line; do
            refs+=(-f "${line%%:*}" --re "^$(printf '%s' "$line" | sed 's/[][\.*^$+?(){}|\/]/\\&/g')\$")
        done < "$out/mutants.out/missed.txt"
        echo "Re-testing ${#refs[@]} fast-set survivors with the full suite" | tee -a "$out/console.log"
        ${keep[@]+"${keep[@]}"} cargo mutants --package sim --in-diff "$out/changes.diff" --no-shuffle --timeout-multiplier 3 --output "$full" --jobs "$jobs" "${refs[@]}" 2>&1 | tee -a "$out/console.log"
        code=${PIPESTATUS[0]}
        mkdir -p "$out/fast" && cp "$out/mutants.out"/*.txt "$out/fast/" 2>/dev/null
        cp "$full/mutants.out"/missed.txt "$full/mutants.out"/timeout.txt "$out/mutants.out/" 2>/dev/null
        cat "$full/mutants.out/caught.txt" >> "$out/mutants.out/caught.txt" 2>/dev/null
    fi
else
    ${keep[@]+"${keep[@]}"} cargo mutants "${args[@]}" --jobs "$jobs" ${extra[@]+"${extra[@]}"} 2>&1 | tee "$out/console.log"
    code=${PIPESTATUS[0]}
fi
set -e

m="$out/mutants.out"
count() { [[ -f "$m/$1.txt" ]] && wc -l < "$m/$1.txt" | tr -d ' ' || echo 0; }
{
    echo "finished: $(date -u +%FT%TZ)"
    echo "exit:     $code"
    echo "caught:   $(count caught)"
    echo "missed:   $(count missed)"
    echo "timeout:  $(count timeout)"
    echo "unviable: $(count unviable)"
} >> "$out/run.txt"
cat "$out/run.txt"
tar -czf "$out.tar.gz" "$out/run.txt" "$out/changes.diff" "$out/console.log" "$m"/*.txt "$m"/*.json 2>/dev/null || tar -czf "$out.tar.gz" "$out"
echo "Share: $(pwd)/$out.tar.gz"
exit "$code"
