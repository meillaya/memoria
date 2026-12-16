# Development

## Requirements
- Rust 1.99.1 (`rust-toolchain.toml`; Rune pins this channel).
- Nix with flakes (flake pins nixpkgs `c555305…` with rustc 1.99.1).
- Linux build needs `cmake`, a C/C++ compiler, ONNX Runtime headers/lib, OpenSSL, Wayland/xkbcommon/Vulkan loader headers, and `pkg-config`.
- Runtime on Linux: PipeWire (`pw-record`, `pw-dump`, `pactl` from the Pulse compat layer), `wtype`, `wl-clipboard`, optionally `notify-send` (libnotify).

## Commands

```sh
# Nix package (recommended; also sets up ONNX Runtime + CPU features)
nix build .#memoria
./result/bin/memoria --version

# Local cargo (needs cmake on PATH and ORT env for the onnx feature)
nix shell nixpkgs#cmake -c cargo test --workspace
nix shell nixpkgs#cmake -c cargo clippy --workspace --all-targets -- -D warnings
```

The local cargo build lets `ort` download ONNX Runtime (network at build time). Nix links the nixpkgs `onnxruntime` dynamically instead (`ORT_LIB_LOCATION`, `ORT_PREFER_DYNAMIC_LINK=1`), and sets `WHISPER_DONT_GENERATE_BINDINGS=1` plus x86-64-v3 GGML flags (AVX2/FMA/F16C) so Whisper is not 15× slower inside the Nix sandbox.

## Transcribe a file

`memoria transcribe <file.wav> [--model <id|path>] [--language <code>] [--json]`
loads the configured (or given) ASR model, reads the WAV (16/32-bit PCM or
32-bit float, any rate; resampled to 16 kHz), transcribes, and prints the raw
text without starting the app, injecting, or touching history. It is the
quickest way to check an engine/model on a machine (also used for the macOS
verification).

## Headless UI snapshots

```sh
env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_RUNTIME_DIR ./result/bin/memoria --snap /tmp/memoria-general.png --scene general
env -u WAYLAND_DISPLAY -u DISPLAY env -u XDG_RUNTIME_DIR ./result/bin/memoria --window hud --snap /tmp/memoria-hud.png
```

Scenes: `onboarding`, `general`, `audio`, `models`, `insertion`, `dictionary`, `snippets`, `commands`, `history`, `about`. Snapshots use the CPU painter when no GPU adapter is available and do not read the user's config, history or model directories.

## macOS cross-checks (from Linux)

```sh
rustup target add aarch64-apple-darwin
cargo check -p memoria-platform -p memoria-insert -p memoria-audio --target aarch64-apple-darwin
cargo clippy -p memoria-platform -p memoria-insert -p memoria-audio --target aarch64-apple-darwin -- -D warnings
nix eval .#packages.aarch64-darwin.default.drvPath
```

The app crate itself cannot be checked this way because whisper.cpp/ONNX
Runtime build scripts need the macOS SDK. Build and test it on the Mac.

## Testing injection without touching the session

Start a nested niri with its own config and let a child write its environment:

```sh
niri -c /tmp/nested.kdl -- sh -c 'echo "$WAYLAND_DISPLAY|$NIRI_SOCKET" > /tmp/nested.env; exec sleep 300' &
```

Then launch a target (e.g. `env WAYLAND_DISPLAY=<nested-wl> GDK_BACKEND=wayland zenity --entry ...`)
and the app with the same `WAYLAND_DISPLAY` and `NIRI_SOCKET`. This focuses only
the nested windows, so native typing/paste chords can be verified (and text
captured with `wtype -k Return` against the nested display) without changing
focus in the main session. This is how the native injector was validated
against a running niri.

## Local LLM cleanup testing

The engine has unit tests (`cargo test -p memoria-engine llm`) using a local
mock HTTP server: request shape (model, system/user messages, temperature 0,
stream false), empty/invalid/overlong responses, loopback enforcement, and the
disabled no-op. A full dry-run pipeline test uses a mock OpenAI-compatible
server with `[llm] enabled = true`; verifies the transcript is sent and the
returned text is inserted, and that a refused connection keeps the rule-cleaned
text with a warning. `memoria transcribe` bypasses cleanup/LLM by design.

## Nix module evaluation

```sh
scripts/check-nix-modules.sh
```

This builds a temporary flake with pinned nixpkgs, home-manager and nix-darwin
inputs and evaluates the Home Manager, NixOS and nix-darwin modules: the HM
systemd user service command and generated system config, the NixOS
`MEMORIA_SYSTEM_CONFIG`/`/etc/memoria/config.toml` and PipeWire pulse enablement,
and the darwin environment variable plus launchd program arguments.

## Host acceptance (Linux)

`scripts/accept-linux.sh` runs a headless daemon check against a null sink with synthesized speech. A manual live checklist:

1. `memoria --background`, then check the tray icon in the bar and the settings window via `memoria settings`.
2. Bind `Mod+Alt+D repeat=false { spawn-sh "memoria toggle"; }` in niri; start/stop recording; confirm HUD appears, flashes, hides.
3. Dictate into a GTK app (direct typing), a Chromium/Electron app (paste), and a terminal (copied to clipboard + notification).
4. While recording, switch windows; stop; confirm the transcript is copied and the original window is untouched.
5. `memoria doctor`, `memoria history`, `memoria models list`.
