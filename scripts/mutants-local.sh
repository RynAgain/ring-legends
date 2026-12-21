#!/usr/bin/env bash
# Runs the release mutation check on this machine, outside GitHub Actions,
# and leaves one archive to share: mutants-<commit>.tar.gz.
#
#   scripts/mutants-local.sh [--base REF] [--jobs N] [--list] [-- extra cargo-mutants args]
#
# --base   what to diff against (default: the last release tag, as CI does)
# --jobs   mutants built and tested at once (default: cores / 4, at least 1)
# --list   only count the mutants, run nothing
set -euo pipefail
# Empty arrays are written ${a[@]+"${a[@]}"} for the bash 3.2 macOS ships.

base=""
jobs=$(( $(getconf _NPROCESSORS_ONLN) / 4 ))
(( jobs < 1 )) && jobs=1
list=0
extra=()
while (( $# )); do
    case "$1" in
        --base) base="$2"; shift 2 ;;
        --jobs) jobs="$2"; shift 2 ;;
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
    echo "started: $(date -u +%FT%TZ)"
} > "$out/run.txt"

args=(--package sim --in-diff "$out/changes.diff" --no-shuffle --timeout-multiplier 3 --output "$out")
if (( list )); then
    cargo mutants "${args[@]}" --list ${extra[@]+"${extra[@]}"} | tee "$out/list.txt" | tail -3
    echo "$(wc -l < "$out/list.txt") mutants against $base"
    exit 0
fi

# caffeinate keeps a Mac awake for the hours this takes; elsewhere run as is.
keep=(); command -v caffeinate >/dev/null && keep=(caffeinate -i)
set +e
${keep[@]+"${keep[@]}"} cargo mutants "${args[@]}" --jobs "$jobs" ${extra[@]+"${extra[@]}"} 2>&1 | tee "$out/console.log"
code=${PIPESTATUS[0]}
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
