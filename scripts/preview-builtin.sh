#!/bin/bash
# Placement check for the built-in display.
#
# The default is a dry run: the app starts hidden, computes where the panel
# would go on the built-in screen and logs it, but never orders the window
# front. Pass --show to actually reveal it, and only when the user is not
# watching something on the main display.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -s)" == Darwin ]]
command -v cua-driver >/dev/null
npm run app:build -- --debug --no-bundle
data_dir=$(mktemp -d "$PWD/src-tauri/target/preview.XXXXXXXX")
log_file="$data_dir/preview.log"
unset FLICKDASH_SHOW_ON_START FLICKDASH_SELFTEST FLICKDASH_PLUGIN_DIR FLICKDASH_WINDOW_ORIGIN FLICKDASH_LATENCY_LOG
if [[ "${1:-}" == "--show" ]]; then
    export FLICKDASH_PREVIEW_SHOW=1
fi
FLICKDASH_DATA_DIR="$data_dir" FLICKDASH_BUILTIN_PREVIEW=1 ./src-tauri/target/debug/flickdash 2>"$log_file" &
preview_pid=$!
stop_preview() {
    kill -TERM "$preview_pid" 2>/dev/null || true
    wait "$preview_pid" 2>/dev/null || true
}
trap stop_preview EXIT
# Wait for the app to report the placement. A cold start of the web view can
# take several seconds, and checking too early would pass without any data.
for _ in $(seq 1 40); do
    if grep -q "flickdash preview:" "$log_file" 2>/dev/null; then
        break
    fi
    if ! kill -0 "$preview_pid" 2>/dev/null; then
        break
    fi
    sleep 0.5
done
kill -0 "$preview_pid"
echo "--- preview log ---"
if ! grep "flickdash preview:" "$log_file"; then
    echo "no preview log: the placement check never ran" >&2
    cat "$log_file" >&2 || true
    exit 1
fi
echo "--- window state ---"
state=$(cua-driver call list_windows "{\"pid\":$preview_pid}")
echo "$state"
if [[ "${1:-}" != "--show" ]]; then
    if echo "$state" | grep -q '"is_on_screen": true'; then
        echo "dry run failed: the window is on screen" >&2
        exit 1
    fi
    echo "dry run ok: window stays hidden"
fi
