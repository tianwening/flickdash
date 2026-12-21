#!/bin/bash
# Measures the resident memory of a hidden Flickdash instance.
#
# The panel is never shown: the script starts the app without a show request
# and only samples the resident set size of the main process and of the
# plugin children. Nothing appears on any screen.
#
# Usage: scripts/residency-run.sh [minutes]
set -euo pipefail
cd "$(dirname "$0")/.."

minutes=${1:-30}
binary=${FLICKDASH_RESIDENCY_BIN:-src-tauri/target/release/flickdash}
[[ -x "$binary" ]] || { echo "$binary is missing; run npm run app:build" >&2; exit 1; }

work=$(mktemp -d "$PWD/src-tauri/target/residency.XXXXXXXX")
log="$work/sample.tsv"
echo "started_at$(date +%s)" >"$log"

FLICKDASH_DATA_DIR="$work/data" \
FLICKDASH_CLIPBOARD=memory \
    "$binary" >"$work/app.log" 2>&1 &
pid=$!
cleanup() {
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
}
trap cleanup EXIT

echo "app_pid=$pid" >&2
echo "log=$log" >&2

rss_of() { # pid -> resident size in KiB, empty when the pid is gone
    ps -o rss= -p "$1" 2>/dev/null | tr -d ' '
}

children_of() { # pid -> child pids
    pgrep -P "$1" 2>/dev/null || true
}

deadline=$(( $(date +%s) + minutes * 60 ))
while [[ $(date +%s) -lt $deadline ]]; do
    main=$(rss_of "$pid")
    children=$(children_of "$pid" | tr '\n' ' ')
    child_rss=""
    for child in $children; do
        value=$(rss_of "$child")
        [[ -n "$value" ]] && child_rss="$child_rss $child=$value"
    done
    printf '%s\tmain=%s\tchildren=%s\n' "$(date +%s)" "${main:-gone}" "${child_rss:-none}" >>"$log"
    sleep 30
done

cleanup
echo "--- summary ---" >&2
awk -F'\t' '
    $2 ~ /^main=[0-9]+$/ {
        split($2, main, "=")
        if (main[2] != "gone") {
            count++
            sum += main[2]
            if (main[2] > peak) peak = main[2]
        }
    }
    END {
        if (count == 0) { print "no samples"; exit 1 }
        printf "samples: %d\nmain rss mean: %.1f MiB\nmain rss peak: %.1f MiB\n",
            count, sum / count / 1024, peak / 1024
    }' "$log" >&2
echo "samples: $log" >&2
