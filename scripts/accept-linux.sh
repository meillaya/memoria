#!/usr/bin/env bash
# Headless acceptance check for Linux: virtual PipeWire sink + synthesized speech
# -> running app -> Parakeet/Whisper -> dry-run result. No injection is performed
# (general.dry_run = true), so it is safe to run while other windows are open.
#
# Usage:
#   scripts/accept-linux.sh [path-to-memoria]
# Environment:
#   MEMORIA_MODEL  path to a model file (.bin) or a Parakeet ONNX directory
#                  (default: installed "parakeet-tdt-v3-int8")
#   MEMORIA_ASR    "parakeet" (default) or "whisper" (tells the engine how to
#                  treat MEMORIA_MODEL when it is an explicit path)
# Requirements: nix-built binary (wrapped PATH), pw-play, pactl, espeak-ng.
set -euo pipefail

BIN="${1:-./result/bin/memoria}"
if [ ! -x "$BIN" ]; then echo "memoria binary not found: $BIN" >&2; exit 1; fi
BIN="$(realpath "$BIN")"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
W="$(mktemp -d "${TMPDIR:-/tmp}/memoria-accept.XXXXXX")"
SINK="memoria-accept-$$"
MODULE=""
cleanup() {
  [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null || true
  [ -n "$MODULE" ] && pactl unload-module "$MODULE" 2>/dev/null || true
  rm -rf "$W"
}
trap cleanup EXIT

mkdir -p "$W/config" "$W/data" "$W/run" "$W/tts"
export MEMORIA_CONFIG_DIR="$W/config"
export XDG_DATA_HOME="$W/data"
export MEMORIA_RUNTIME_DIR="$W/run"
EXPLICIT_MODEL="${MEMORIA_MODEL:-}"
unset MEMORIA_SYSTEM_CONFIG MEMORIA_MODEL MEMORIA_LANGUAGE MEMORIA_INPUT MEMORIA_COMPUTE MEMORIA_INSERTION_METHOD

ESPEAK="$(command -v espeak-ng || true)"
if [ -z "$ESPEAK" ]; then
  echo "espeak-ng not found; install it or set PATH" >&2; exit 1
fi
"$ESPEAK" -w "$W/tts/speech.wav" -s 150 "The quick brown fox jumps over the lazy dog. This is a real microphone dictation test."
MODULE="$(pactl load-module module-null-sink "sink_name=$SINK" "sink_properties=device.description=MemoriaAccept")"

MODEL_LINE=""
if [ -n "$EXPLICIT_MODEL" ]; then
  MODEL_LINE="model = \"$EXPLICIT_MODEL\""
else
  MODEL_LINE='model = "parakeet-tdt-v3-int8"'
fi
cat > "$W/config/config.toml" <<TOML
[general]
dry_run = true
language = "en"
[asr]
$MODEL_LINE
compute = "cpu"
threads = 8
[audio]
input = "$SINK.monitor"
TOML

"$BIN" --background > "$W/app.log" 2>&1 &
APP_PID=$!
for _ in $(seq 1 100); do [ -S "$W/run/memoria.sock" ] && break; sleep 0.1; done
[ -S "$W/run/memoria.sock" ] || { echo "app did not start:"; cat "$W/app.log" >&2; exit 1; }

"$BIN" --json toggle > "$W/start.json" || { echo "toggle failed:"; cat "$W/start.json"; exit 1; }
sleep 0.5
pw-play --target "$SINK" "$W/tts/speech.wav" >/dev/null 2>&1
sleep 6.0
"$BIN" --json stop > "$W/stop.json" || { echo "stop failed:"; cat "$W/stop.json"; exit 1; }

python3 - "$W/stop.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
r = d.get("data") or {}
text = (r.get("text") or "").lower()
print("text:", repr(r.get("text")))
print("engine:", r.get("engine"), "asr_ms:", r.get("asr_ms"), "total_ms:", r.get("total_ms"), "mode:", r.get("mode"))
if not d.get("ok"):
    print("FAIL: request failed:", d.get("error")); sys.exit(1)
if "quick brown fox" not in text:
    print("FAIL: transcript did not contain the expected phrase"); sys.exit(1)
if "dictation test" not in text:
    print("FAIL: transcript missing the second sentence"); sys.exit(1)
print("PASS")
PY
"$BIN" quit >/dev/null 2>&1 || true
