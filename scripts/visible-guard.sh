#!/bin/bash
# Decides whether it is safe to show a test window.
#
# A window belongs to a Space. It is only invisible to the user when the
# Space it lands in is not the Space the user is looking at, and when no
# full screen window can pull it onto the main display. This script reads
# those facts from the WindowServer and refuses when they cannot be
# established.
#
# Exit code 0: safe. Anything else: do not show a window.
#
# Usage: scripts/visible-guard.sh
set -euo pipefail
cd "$(dirname "$0")/.."

facts=$(scripts/display-guard.sh)
say() { printf '%s\n' "$*"; }

builtin=$(printf '%s\n' "$facts" | grep '^display=' | grep ' builtin=1 ' | head -1 || true)
if [[ -z "$builtin" ]]; then
    say "refuse: no built-in display was identified"
    exit 1
fi
if [[ "$builtin" == *" main=1 "* ]]; then
    say "refuse: the built-in display is the main display"
    exit 1
fi
if [[ "$builtin" == *" mirrored=1 "* ]]; then
    say "refuse: the built-in display is mirrored"
    exit 1
fi
if [[ "$builtin" == *" asleep=1"* ]]; then
    say "refuse: the built-in display is asleep; nothing is composited on it"
    exit 1
fi

builtin_uuid=$(printf '%s\n' "$builtin" | sed -E 's/.* uuid=([^ ]+).*/\1/')
active=$(printf '%s\n' "$facts" | sed -n 's/^active_space=//p' | head -1)
if [[ -z "$builtin_uuid" || -z "$active" ]]; then
    say "refuse: the Space of the built-in display could not be read"
    exit 1
fi

builtin_space=$(printf '%s\n' "$facts" \
    | grep "^space=.* display=\"$builtin_uuid\".* current=1" \
    | sed -E 's/^space=([0-9]+).*/\1/' | head -1 || true)
if [[ -z "$builtin_space" ]]; then
    say "refuse: the built-in display has no current Space on record"
    exit 1
fi

main_id=$(printf '%s\n' "$facts" | grep '^display=' | grep ' main=1 ' \
    | sed -E 's/^display=([0-9]+).*/\1/' | head -1 || true)
if printf '%s\n' "$facts" | grep -q "^fullscreen_window display=$main_id "; then
    say "refuse: a full screen window is on the main display (it can absorb a new window)"
    exit 1
fi

builtin_bounds=$(printf '%s\n' "$builtin" | sed -E 's/.* bounds=([0-9,-]+) .*/\1/')
# A window that lands in the current Space of an awake built-in display is
# composited there and nowhere else. The Space of the main display is a
# different one, and no full screen window exists that could absorb it, so
# the panel cannot reach the main display.
if [[ "$builtin_space" == "$active" ]]; then
    say "safe: mode=visible-on-builtin; active Space is the built-in display (Space $builtin_space) at $builtin_bounds; no full screen window on the main display"
else
    say "safe: mode=visible-on-builtin; built-in display Space $builtin_space at $builtin_bounds; focused Space $active (main display); no full screen window on the main display"
fi
