#!/bin/bash
# Captures the panel as a window image.
#
# The capture is taken by window id (`screencapture -l`), never as a desktop
# screenshot, and the window is only shown when the Space guard proves it
# lands on the built-in display and not in the Space the user is looking at.
#
# Usage: scripts/capture-panel.sh <out.png> [glass|solid] [light|dark|auto]
set -euo pipefail
cd "$(dirname "$0")/.."

out=${1:?usage: capture-panel.sh <out.png> [glass|solid] [light|dark|auto]}
material=${2:-glass}
theme=${3:-auto}
binary=${FLICKDASH_CAPTURE_BIN:-src-tauri/target/release/flickdash}
[[ -x "$binary" ]] || { echo "$binary is missing; run npm run app:build" >&2; exit 1; }

if ! guard=$(bash scripts/visible-guard.sh 2>&1); then
    echo "$guard" >&2
    echo "refusing to show the window: Space isolation is not proven" >&2
    exit 1
fi
echo "$guard"
if [[ "$guard" != *"mode=visible-on-builtin"* ]]; then
    echo "refusing: the built-in display is not the active display; the panel would not be composited, so a window capture is empty" >&2
    exit 1
fi

work=$(mktemp -d "$PWD/src-tauri/target/capture.XXXXXXXX")
trigger="$work/trigger"
touch "$trigger"
data="$work/data"

start_app() {
    FLICKDASH_DATA_DIR="$data" \
    FLICKDASH_CLIPBOARD=memory \
    FLICKDASH_TEST_TRIGGER="$trigger" \
    FLICKDASH_WINDOW_BUILTIN=1 \
        "$binary" >"$work/app.log" 2>&1 &
    app_pid=$!
    for _ in $(seq 1 80); do
        grep -q "test trigger ready" "$work/app.log" 2>/dev/null && return 0
        sleep 0.25
    done
    echo "the app never became ready; see $work/app.log" >&2
    return 1
}

stop_app() {
    kill -TERM "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
}
trap 'stop_app' EXIT

# First start creates the database with the schema.
start_app
stop_app

sqlite3 "$data/flickdash.sqlite3" \
    "INSERT INTO settings(key, value) VALUES('appearance.material', '$material')
     ON CONFLICT(key) DO UPDATE SET value = excluded.value;
     INSERT INTO settings(key, value) VALUES('appearance', '$theme')
     ON CONFLICT(key) DO UPDATE SET value = excluded.value;"

: >"$work/app.log"
start_app
touch "$trigger"
shown=0
for _ in $(seq 1 80); do
    if grep -q "window shown" "$work/app.log" 2>/dev/null; then
        shown=1
        break
    fi
    sleep 0.25
done
if [[ $shown -ne 1 ]]; then
    echo "the panel was not shown; see $work/app.log" >&2
    exit 1
fi
grep "panel placed on built-in display" "$work/app.log" | tail -1

window_id=""
for _ in $(seq 1 40); do
    line=$(bash scripts/display-guard.sh --pid "$app_pid" 2>/dev/null \
        | grep '^app_window=' | grep -v ' spaces=$' | head -1 || true)
    if [[ -n "$line" ]]; then
        window_id=$(echo "$line" | sed -E 's/^app_window=([0-9]+).*/\1/')
        break
    fi
    sleep 0.25
done
if [[ -z "$window_id" ]]; then
    echo "the panel window was not found" >&2
    exit 1
fi
echo "panel window $window_id: $line"

# Give the web view time to paint its first frame and load visible icons.
sleep "${FLICKDASH_CAPTURE_WAIT:-2}"
mkdir -p "$(dirname "$out")"
screencapture -x -l "$window_id" "$out"
echo "captured $out"

touch "$trigger"
sleep 0.5
echo "work=$work"
