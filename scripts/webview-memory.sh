#!/bin/bash
# Measures what Flickdash really keeps resident while hidden (and, optionally,
# while the panel is shown), including the WebKit helper processes its web
# views spawn.
#
# `scripts/residency-run.sh` only counts the main process and its direct
# children. macOS starts WebKit's GPU, WebContent and Networking helpers
# through launchd, so they never show up there. This script snapshots the
# WebKit process ids before the app starts, treats the ones that appear after
# launch as the app's own, and checks that they exit with it.
#
# Usage:
#   scripts/webview-memory.sh --binary src-tauri/target/release/flickdash
#   scripts/webview-memory.sh --visible        # also sample while the panel is shown
#   scripts/webview-memory.sh --json           # machine readable summary
#
# The panel is forced onto the built-in display before it is shown
# (`FLICKDASH_WINDOW_BUILTIN=1`), so the optional visible sample never puts a
# window on the main display.
set -euo pipefail
cd "$(dirname "$0")/.."

binary="src-tauri/target/release/flickdash"
hidden_seconds=20
visible=0
json=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --binary) binary=${2:?--binary needs a path}; shift ;;
        --seconds) hidden_seconds=${2:?--seconds needs a number}; shift ;;
        --visible) visible=1 ;;
        --json) json=1 ;;
        -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

[[ -x "$binary" ]] || { echo "binary $binary is missing; build it first" >&2; exit 1; }

work=$(mktemp -d "$PWD/src-tauri/target/webview-memory.XXXXXXXX")
log="$work/samples.tsv"
printf 'state\tapp_rss_kb\tapp_footprint_kb\twebkit_count\twebkit_rss_kb\twebkit_footprint_kb\ttotal_footprint_kb\twebkit_pids\n' >"$log"

webkit_pids() {
    ps -axo pid=,comm= | awk '/com\.apple\.WebKit\./{print $1}' | sort -u
}

rss_kb() { # pid -> resident set size in KiB
    ps -o rss= -p "$1" 2>/dev/null | tr -d ' ' || true
}

footprint_kb() { # pid -> phys_footprint in KiB (empty when unavailable)
    local out
    out=$(footprint -p "$1" 2>/dev/null | awk '/phys_footprint:/{print $2" "$3; exit}') || true
    [[ -n "$out" ]] || return 0
    local value unit
    read -r value unit <<<"$out"
    case "$unit" in
        GB) awk -v v="$value" 'BEGIN{printf "%d", v*1024*1024}' ;;
        MB) awk -v v="$value" 'BEGIN{printf "%d", v*1024}' ;;
        KB) awk -v v="$value" 'BEGIN{printf "%d", v}' ;;
        *) printf '%s' "$value" ;;
    esac
}

sample() { # label app_pid "${own_webkit[@]}"
    local label=$1 app_pid=$2
    shift 2
    local app_rss app_fp wk_rss=0 wk_fp=0 count=0 pid joined=""
    app_rss=$(rss_kb "$app_pid")
    app_fp=$(footprint_kb "$app_pid")
    for pid in "$@"; do
        ps -p "$pid" >/dev/null 2>&1 || continue
        count=$((count + 1))
        wk_rss=$((wk_rss + $(rss_kb "$pid")))
        wk_fp=$((wk_fp + $(footprint_kb "$pid")))
        joined="$joined $pid"
    done
    [[ -n "$app_fp" ]] || app_fp=0
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$label" "${app_rss:-0}" "$app_fp" "$count" "$wk_rss" "$wk_fp" \
        "$((app_fp + wk_fp))" "${joined# }" >>"$log"
    if [[ $json -eq 0 ]]; then
        printf '%-14s app rss %6s KiB, footprint %6s KiB | webkit %s procs, rss %6s KiB, footprint %6s KiB | total footprint %6s KiB\n' \
            "$label" "${app_rss:-0}" "$app_fp" "$count" "$wk_rss" "$wk_fp" "$((app_fp + wk_fp))"
    fi
}

before=$(mktemp "$work/webkit-before.XXXXXX")
webkit_pids >"$before"

trigger="$work/show-trigger"

FLICKDASH_DATA_DIR="$work/data" \
FLICKDASH_CLIPBOARD=memory \
FLICKDASH_SECRET_STORE=memory \
FLICKDASH_WINDOW_BUILTIN=1 \
FLICKDASH_TEST_TRIGGER="$trigger" \
    "$binary" >"$work/app.log" 2>&1 &
pid=$!

cleanup() {
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
}
trap cleanup EXIT

echo "app_pid=$pid log=$work/app.log" >&2
echo "waiting ${hidden_seconds}s for the hidden state to settle" >&2
sleep "$hidden_seconds"

after=$(mktemp "$work/webkit-after.XXXXXX")
webkit_pids >"$after"
own=()
while IFS= read -r p; do
    [[ -n "$p" ]] && own+=("$p")
done < <(comm -13 "$before" "$after")

sample hidden "$pid" "${own[@]}"

if [[ $visible -eq 1 ]]; then
    touch "$trigger"
    sleep 3
    sample visible "$pid" "${own[@]}"
    touch "$trigger"
    sleep 3
    sample hidden-again "$pid" "${own[@]}"
fi

cleanup
trap - EXIT
sleep 2
remaining=$(ps -axo pid=,comm= | awk '/com\.apple\.WebKit\./{print $1}' | sort -u)
lingering=0
for p in "${own[@]}"; do
    if grep -qx "$p" <<<"$remaining"; then
        lingering=$((lingering + 1))
    fi
done
echo "webkit processes still alive after exit: $lingering (of ${#own[@]})" >&2

if [[ $json -eq 1 ]]; then
    cat "$log"
else
    echo "samples: $log"
    echo "column note: footprint is phys_footprint (footprint -p); rss is ps -o rss; totals are footprint sums"
fi
