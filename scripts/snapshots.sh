#!/usr/bin/env bash
# Regenerate the headless UI snapshots used for review. CPU painter only: no
# display, GPU, config, history or model directory is touched.
set -euo pipefail
BIN="${1:-./result/bin/memoria}"
OUT="${2:-docs/images}"
mkdir -p "$OUT"
SNAP_ENV=(env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_RUNTIME_DIR -u MEMORIA_CONFIG_DIR -u MEMORIA_SYSTEM_CONFIG)
"${SNAP_ENV[@]}" "$BIN" --snap "$OUT/general.png" --scene general >/dev/null 2>&1
"${SNAP_ENV[@]}" "$BIN" --snap "$OUT/models.png" --scene models >/dev/null 2>&1
"${SNAP_ENV[@]}" "$BIN" --snap "$OUT/onboarding.png" --scene onboarding >/dev/null 2>&1
"${SNAP_ENV[@]}" "$BIN" --snap "$OUT/history.png" --scene history >/dev/null 2>&1
"${SNAP_ENV[@]}" "$BIN" --snap "$OUT/insertion.png" --scene insertion >/dev/null 2>&1
"${SNAP_ENV[@]}" "$BIN" --window hud --snap "$OUT/hud.png" >/dev/null 2>&1
echo "snapshots written to $OUT"
