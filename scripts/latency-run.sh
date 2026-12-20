#!/bin/bash
# Measures "panel shown -> search input ready to type" for the current build.
#
# Counting rules (this version fixes the counting):
#   * the first show is a warm-up and is reported on its own line, never
#     mixed into the sample statistics;
#   * every trigger establishes a baseline before it fires, so a late report
#     can never be mistaken for the report of the next show;
#   * samples are paired by show number, not by log order;
#   * shows that timed out and shows whose input never became ready are
#     listed separately instead of being counted as successes;
#   * a round that receives more reports than it asked for (30 requested, 31
#     or 32 received) is void: no statistics are published for it.
#
# Safety: the panel is forced onto the built-in display before it is shown
# (`FLICKDASH_WINDOW_BUILTIN=1`). The app refuses to show the window when the
# built-in screen cannot be identified or the window does not fit, so a test
# run can never put the panel on the main display. The placement is verified
# from the app log before the sample loop continues.
#
# The panel is toggled through the test trigger instead of a physical key
# press, so the number excludes the OS delivering the global shortcut to the
# app (roughly one to three milliseconds) but covers everything else. The
# physical hotkey path is a separate measurement and is reported separately.
#
# Usage: FLICKDASH_TEST_CONFIRM=1 scripts/latency-run.sh [samples]
#        scripts/latency-run.sh --self-test   # counting logic only, no window
set -euo pipefail
cd "$(dirname "$0")/.."

report_polls=${FLICKDASH_LATENCY_POLLS:-250}   # 250 * 20ms = ~5s per show
show_polls=${FLICKDASH_LATENCY_SHOW_POLLS:-100}

say() { printf '%s\n' "$*"; }

# --------------------------------------------------------------------------
# Parsing helpers. Every number comes from the log line that carries it, so a
# report is always tied to the show it belongs to.
# --------------------------------------------------------------------------

show_gens() { # file -> one show number per line
    grep -o 'window shown (show [0-9][0-9]*)' "$1" 2>/dev/null \
        | grep -o '[0-9][0-9]*' || true
}

ready_gens() { # file -> one show number per line
    grep -o 'ready in .* for show [0-9][0-9]*' "$1" 2>/dev/null \
        | grep -o '[0-9][0-9]*$' || true
}

failed_gens() { # file -> one show number per line
    grep -o 'input did not become ready for show [0-9][0-9]*' "$1" 2>/dev/null \
        | grep -o '[0-9][0-9]*$' || true
}

latency_pairs() { # file -> "<show> <value>" per line
    awk -F'\t' 'NF >= 2 && $1 ~ /^[0-9]+$/ { print $1, $2 }' "$1" 2>/dev/null || true
}

in_list() { # needle, newline separated list
    local needle=$1 list=$2
    [[ -n "$list" ]] || return 1
    printf '%s\n' "$list" | grep -Fxq -- "$needle"
}

count_lines() { # newline separated list
    local list=$1
    [[ -n "$list" ]] || { echo 0; return; }
    printf '%s\n' "$list" | wc -l | tr -d ' '
}

# --------------------------------------------------------------------------
# validate_round <app.log> <latency.log> <expected samples>
#
# Prints the report and returns 0 when the round is usable, 2 when it is
# void. The return code is what the caller turns into a failed run.
# --------------------------------------------------------------------------
validate_round() {
    local app_log=$1 lat_log=$2 expected=$3
    local invalid=0
    local shows ready failed missing failed_list dup extra
    local warmup sample_gens measured warmup_value warmup_state
    local gen show value values

    shows=$(show_gens "$app_log")
    ready=$(ready_gens "$app_log")
    failed=$(failed_gens "$app_log")

    if [[ -z "$shows" ]]; then
        say "round invalidated: the log contains no show"
        return 2
    fi

    warmup=$(printf '%s\n' "$shows" | head -1)
    sample_gens=$(printf '%s\n' "$shows" | tail -n +2)

    local sampled
    sampled=$(count_lines "$sample_gens")
    if [[ "$sampled" -ne "$expected" ]]; then
        say "round invalidated: $sampled sampled shows, expected $expected"
        invalid=1
    fi

    # Every sampled show must resolve to exactly one outcome.
    while read -r gen; do
        [[ -n "$gen" ]] || continue
        local ok=0 bad=0
        if in_list "$gen" "$ready"; then ok=$((ok + 1)); fi
        if in_list "$gen" "$failed"; then bad=$((bad + 1)); fi
        if [[ $ok -eq 0 && $bad -eq 0 ]]; then
            missing="${missing:+$missing }$gen"
        elif [[ $ok -gt 1 || $bad -gt 1 || $ok -gt 0 && $bad -gt 0 ]]; then
            dup="${dup:+$dup }$gen"
            say "round invalidated: show $gen reported more than one outcome"
            invalid=1
        fi
    done <<<"$sample_gens"

    # Reports that belong to no sampled show are extra rounds.
    while read -r gen; do
        [[ -n "$gen" ]] || continue
        [[ "$gen" == "$warmup" ]] && continue
        if ! in_list "$gen" "$sample_gens"; then
            extra="${extra:+$extra }$gen"
        fi
    done <<<"$ready"
    while read -r gen; do
        [[ -n "$gen" ]] || continue
        [[ "$gen" == "$warmup" ]] && continue
        if ! in_list "$gen" "$sample_gens"; then
            extra="${extra:+$extra }$gen"
        fi
    done <<<"$failed"
    if [[ -n "$extra" ]]; then
        say "round invalidated: reports for shows that were not sampled: $extra"
        invalid=1
    fi

    # Pair the measured values with their show numbers.
    values=""
    while read -r show value; do
        [[ -n "$show" ]] || continue
        if [[ "$show" == "$warmup" ]]; then
            continue    # the warm-up is reported on its own line
        fi
        if ! in_list "$show" "$sample_gens"; then
            say "round invalidated: the latency file holds a sample for show $show"
            invalid=1
            continue
        fi
        if [[ -z "$values" ]]; then
            values="$value"
        else
            values="$values
$value"
        fi
    done <<<"$(latency_pairs "$lat_log")"

    measured=$(count_lines "$values")
    if [[ "$measured" -gt "$expected" ]]; then
        say "round invalidated: $measured samples recorded, $expected requested"
        invalid=1
    fi

    # Warm-up on its own line.
    warmup_value=$(latency_pairs "$lat_log" | awk -v g="$warmup" '$1 == g { print $2; exit }')
    warmup_state="not reported"
    if [[ -n "$warmup_value" ]]; then
        warmup_state="ready in ${warmup_value} ms"
    elif in_list "$warmup" "$failed"; then
        warmup_state="input never became ready"
    fi
    say "warm-up (show $warmup): $warmup_state"

    if [[ -n "$missing" ]]; then
        say "shows without any report (timeout): $missing"
    fi
    local failed_samples=""
    while read -r gen; do
        [[ -n "$gen" ]] || continue
        [[ "$gen" == "$warmup" ]] && continue
        failed_samples="${failed_samples:+$failed_samples }$gen"
    done <<<"$failed"
    if [[ -n "$failed_samples" ]]; then
        say "shows whose input never became ready: $failed_samples"
    fi
    if [[ -n "$dup" ]]; then
        say "shows with a duplicated outcome: $dup"
    fi
    say "valid samples: $measured of $expected"

    if [[ $invalid -eq 1 ]]; then
        say "round invalidated: the counts do not match, no statistics published"
        return 2
    fi
    if [[ "$measured" -eq 0 ]]; then
        say "round invalidated: no valid sample"
        return 2
    fi

    printf '%s\n' "$values" | sort -n | awk '
        { value[NR] = $1 }
        END {
            n = NR
            median = (n % 2) ? value[(n + 1) / 2] : (value[n / 2] + value[n / 2 + 1]) / 2
            index95 = int((n * 95 + 99) / 100)
            if (index95 < 1) index95 = 1
            printf "median: %.1f ms\np95: %.1f ms\nmax: %.1f ms\n", median, value[index95], value[n]
        }'
    return 0
}

# --------------------------------------------------------------------------
# Self-test of the counting logic. It never shows a window: the log files are
# synthesised and run through the same validation used for a real round.
# --------------------------------------------------------------------------
self_test() {
    local work
    work=$(mktemp -d "$PWD/src-tauri/target/latency-selftest.XXXXXXXX")
    local app_log="$work/app.log" lat_log="$work/latency.txt"
    local failed=0

    # Case 1: warm-up plus five clean samples.
    : >"$app_log"
    : >"$lat_log"
    {
        echo "flickdash: window shown (show 1)"
        echo "flickdash: ready in 40.0 ms (focus after 1.0 ms) for show 1"
        for i in 2 3 4 5 6; do
            echo "flickdash: window shown (show $i)"
            echo "flickdash: ready in $((20 + i)).0 ms (focus after 1.0 ms) for show $i"
        done
    } >>"$app_log"
    for i in 1 2 3 4 5 6; do
        printf '%s\t%s\n' "$i" "$((20 + i))" >>"$lat_log"
    done
    if ! validate_round "$app_log" "$lat_log" 5 >"$work/out1" 2>&1; then
        say "self-test: the clean round was rejected"; cat "$work/out1"; failed=1
    else
        grep -q "valid samples: 5 of 5" "$work/out1" || {
            say "self-test: the clean round did not report 5 samples"; cat "$work/out1"; failed=1; }
        grep -q "p95:" "$work/out1" || {
            say "self-test: the clean round published no statistics"; failed=1; }
    fi

    # Case 2: six reports for five requested samples voids the round.
    {
        echo "flickdash: window shown (show 7)"
        echo "flickdash: ready in 30.0 ms (focus after 1.0 ms) for show 7"
    } >>"$app_log"
    printf '7\t30.0\n' >>"$lat_log"
    if validate_round "$app_log" "$lat_log" 5 >"$work/out2" 2>&1; then
        say "self-test: an over-long round was accepted"
        failed=1
    else
        grep -q "round invalidated" "$work/out2" || {
            say "self-test: the over-long round was not reported as void"; failed=1; }
        if grep -q "p95:" "$work/out2"; then
            say "self-test: the void round published statistics"; failed=1
        fi
    fi

    # Case 3: a show without any report is listed separately, not counted.
    : >"$app_log"
    : >"$lat_log"
    {
        echo "flickdash: window shown (show 1)"
        echo "flickdash: ready in 40.0 ms (focus after 1.0 ms) for show 1"
        for i in 2 3 4; do
            echo "flickdash: window shown (show $i)"
            echo "flickdash: ready in 22.0 ms (focus after 1.0 ms) for show $i"
        done
        echo "flickdash: window shown (show 5)"
    } >>"$app_log"
    for i in 1 2 3 4; do
        printf '%s\t%s\n' "$i" "22" >>"$lat_log"
    done
    if ! validate_round "$app_log" "$lat_log" 4 >"$work/out3" 2>&1; then
        say "self-test: a round with one timeout was rejected"; cat "$work/out3"; failed=1
    else
        grep -q "timeout): 5" "$work/out3" || {
            say "self-test: the timeout was not listed separately"; cat "$work/out3"; failed=1; }
        grep -q "valid samples: 3 of 4" "$work/out3" || {
            say "self-test: the timeout was counted as a success"; cat "$work/out3"; failed=1; }
    fi

    # Case 4: a show whose input never became ready is not a sample.
    : >"$app_log"
    : >"$lat_log"
    {
        echo "flickdash: window shown (show 1)"
        echo "flickdash: ready in 40.0 ms (focus after 1.0 ms) for show 1"
        echo "flickdash: window shown (show 2)"
        echo "flickdash: input did not become ready for show 2"
        echo "flickdash: window shown (show 3)"
        echo "flickdash: ready in 24.0 ms (focus after 1.0 ms) for show 3"
    } >>"$app_log"
    printf '1\t40.0\n3\t24.0\n' >>"$lat_log"
    if ! validate_round "$app_log" "$lat_log" 2 >"$work/out4" 2>&1; then
        say "self-test: a round with one failure was rejected"; cat "$work/out4"; failed=1
    else
        grep -q "never became ready: 2" "$work/out4" || {
            say "self-test: the failure was not listed separately"; cat "$work/out4"; failed=1; }
        grep -q "valid samples: 1 of 2" "$work/out4" || {
            say "self-test: the failure was counted as a success"; cat "$work/out4"; failed=1; }
    fi

    if [[ $failed -eq 0 ]]; then
        say "latency counting self-test: all cases passed"
        return 0
    fi
    say "latency counting self-test: FAILED (logs in $work)"
    return 1
}

if [[ "${1:-}" == "--self-test" ]]; then
    self_test
    exit $?
fi

if [[ "$(uname -s)" != Darwin ]]; then
    echo "this script is macOS only (it uses the built-in display check)" >&2
    exit 1
fi
if [[ "${FLICKDASH_TEST_CONFIRM:-}" != "1" ]]; then
    echo "refusing to show windows without confirmation." >&2
    echo "run: FLICKDASH_TEST_CONFIRM=1 $0 ${1:-30}" >&2
    exit 1
fi

samples=${1:-30}
binary=${FLICKDASH_LATENCY_BIN:-src-tauri/target/debug/flickdash}
[[ -x "$binary" ]] || { echo "$binary is missing; run npm run app:build -- --debug --no-bundle" >&2; exit 1; }

# Showing a window is only allowed when the Space it lands in is provably
# not the Space the user is looking at, and no full screen window can pull
# it onto the main display. The guard reads that from the WindowServer.
if ! guard=$(bash scripts/visible-guard.sh 2>&1); then
    echo "$guard" >&2
    echo "refusing to show the window: Space isolation is not proven" >&2
    exit 1
fi
echo "$guard"
builtin_space=$(echo "$guard" | sed -E 's/.*built-in display Space ([0-9]+).*/\1/')
builtin_bounds=$(echo "$guard" | sed -E 's/.*built-in display Space [0-9]+ at ([0-9,-]+).*/\1/')
if [[ "$guard" != *"mode=visible-on-builtin"* ]]; then
    echo "refusing: the built-in display is not the active display; the panel would not be composited, so readiness cannot be measured" >&2
    exit 1
fi

# The Spaces of the main display: a panel that lands in one of them would be
# visible to the user, whatever its geometry says.
facts=$(bash scripts/display-guard.sh)
active_space=$(echo "$facts" | sed -n 's/^active_space=//p' | head -1)
main_uuid=$(echo "$facts" | grep '^display=' | grep ' main=1 ' | sed -E 's/.* uuid=([^ ]+).*/\1/' | head -1)
main_spaces=$(echo "$facts" | grep "^space=.* display=\"$main_uuid\"" | sed -E 's/^space=([0-9]+).*/\1/' || true)

work=$(mktemp -d "$PWD/src-tauri/target/latency.XXXXXXXX")
trigger="$work/trigger"
log="$work/latency.txt"
touch "$trigger"

FLICKDASH_DATA_DIR="$work" \
FLICKDASH_TEST_TRIGGER="$trigger" \
FLICKDASH_LATENCY_LOG="$log" \
FLICKDASH_WINDOW_BUILTIN=1 \
    "$binary" 2>"$work/app.log" &
pid=$!
cleanup() {
    kill -TERM "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
}
trap cleanup EXIT

# Wait until the test trigger thread is installed. Touching the file before
# that point is swallowed as the baseline timestamp, so the first show never
# happened.
for _ in $(seq 1 80); do
    if grep -q "test trigger ready" "$work/app.log" 2>/dev/null; then
        break
    fi
    if ! kill -0 "$pid" 2>/dev/null; then
        echo "the app exited before the test trigger was ready" >&2
        tail -20 "$work/app.log" >&2
        exit 1
    fi
    sleep 0.25
done
if ! grep -q "test trigger ready" "$work/app.log"; then
    echo "the test trigger never became ready" >&2
    tail -20 "$work/app.log" >&2
    exit 1
fi

# Warm-up show: the app places the window on the built-in display or refuses
# to show it. Either way nothing appears on the main display. This show is
# the warm-up and is reported on its own, never as a sample.
touch "$trigger"
placed=0
for _ in $(seq 1 40); do
    if grep -q "panel placed on built-in display" "$work/app.log" 2>/dev/null; then
        placed=1
        break
    fi
    if grep -q "refusing to show the window" "$work/app.log" 2>/dev/null; then
        echo "built-in placement failed; see $work/app.log" >&2
        tail -20 "$work/app.log" >&2
        exit 1
    fi
    sleep 0.25
done
if [[ $placed -ne 1 ]]; then
    echo "no built-in placement was logged; aborting without samples" >&2
    tail -20 "$work/app.log" >&2
    exit 1
fi
grep "panel placed on built-in display" "$work/app.log" | tail -1

# The window is only invisible when it really belongs to the Space of the
# built-in display, is not in the Space the user is looking at, and lies
# inside the built-in display.
window_report=$(bash scripts/display-guard.sh --pid "$pid" 2>/dev/null \
    | grep '^app_window=' || true)
verified=0
while read -r line; do
    [[ -n "$line" ]] || continue
    spaces=$(echo "$line" | sed -E 's/.* spaces=//')
    [[ -n "$spaces" ]] || continue    # a window that is on no Space is not shown
    for main_space in $main_spaces; do
        case ",$spaces," in
            *",$main_space,"*)
                echo "refusing to continue: the panel is in Space $main_space of the main display" >&2
                kill -TERM "$pid" 2>/dev/null || true
                exit 1
                ;;
        esac
    done
    case ",$spaces," in
        *",$builtin_space,"*) ;;
        *)
            echo "refusing to continue: the panel is not in the built-in display Space ($builtin_space), it is in [$spaces]" >&2
            kill -TERM "$pid" 2>/dev/null || true
            exit 1
            ;;
    esac
    rect=$(echo "$line" | sed -E 's/.* bounds=([0-9,-]+) .*/\1/')
    IFS=, read -r rx ry rw rh <<<"$rect"
    IFS=, read -r bx by bw bh <<<"$builtin_bounds"
    if (( rx < bx || ry < by || rx + rw > bx + bw || ry + rh > by + bh )); then
        echo "refusing to continue: the panel ($rect) is not inside the built-in display ($builtin_bounds)" >&2
        kill -TERM "$pid" 2>/dev/null || true
        exit 1
    fi
    verified=1
done <<<"$window_report"
if [[ $verified -ne 1 ]]; then
    echo "refusing to continue: no panel window was found on the built-in display" >&2
    kill -TERM "$pid" 2>/dev/null || true
    exit 1
fi
echo "panel window verified: inside the built-in display, Space $builtin_space (user Space $active_space)"

# The warm-up must be closed again before the baseline is taken.
warmup_gen=$(show_gens "$work/app.log" | head -1)
for _ in $(seq 1 "$report_polls"); do
    if grep -qE "(ready in .* for show $warmup_gen|input did not become ready for show $warmup_gen)\$" \
        "$work/app.log" 2>/dev/null; then
        break
    fi
    sleep 0.02
done
touch "$trigger"   # hide the warm-up
sleep 0.3

# Baseline: everything counted from here on belongs to the sampled rounds.
baseline_shows=$(count_lines "$(show_gens "$work/app.log")")

# Each sample drives one full show->hide. A baseline is taken before every
# trigger, so a late report of the previous show can never be attributed to
# the next one.
for _ in $(seq 1 "$samples"); do
    before_show=$(count_lines "$(show_gens "$work/app.log")")
    touch "$trigger"   # show
    shown=0
    for _ in $(seq 1 "$show_polls"); do
        now=$(count_lines "$(show_gens "$work/app.log")")
        if [[ "$now" -gt "$before_show" ]]; then
            shown=1
            break
        fi
        sleep 0.02
    done
    if [[ $shown -ne 1 ]]; then
        say "show did not happen within the timeout; the round continues"
    else
        gen=$(show_gens "$work/app.log" | tail -1)
        reported=0
        for _ in $(seq 1 "$report_polls"); do
            if grep -qE "(ready in .* for show $gen|input did not become ready for show $gen)\$" \
                "$work/app.log" 2>/dev/null; then
                reported=1
                break
            fi
            sleep 0.02
        done
        [[ $reported -eq 1 ]] || say "show $gen reported nothing within the timeout"
    fi
    before_hide=$(grep -c "window hidden" "$work/app.log" 2>/dev/null || true)
    touch "$trigger"   # hide
    for _ in $(seq 1 "$show_polls"); do
        now=$(grep -c "window hidden" "$work/app.log" 2>/dev/null || true)
        [[ "$now" -gt "$before_hide" ]] && break
        sleep 0.02
    done
    sleep 0.1
done
cleanup

after_shows=$(count_lines "$(show_gens "$work/app.log")")
sampled=$((after_shows - baseline_shows))
say "shows recorded: $after_shows (warm-up 1 + sampled $sampled, requested $samples)"

validate_round "$work/app.log" "$log" "$samples"
status=$?
say "raw logs: $work"
exit $status
