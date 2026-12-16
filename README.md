# Memoria

Local voice dictation for Linux (Wayland/niri, NixOS and standalone Nix). Press
a compositor binding, speak, stop — the transcript is inserted into the focused
app. On a GPU-less CPU path Parakeet TDT v3 transcribes a 6.6 s utterance in
~0.35 s. No cloud, no account, no telemetry.

> **Status:** Linux is implemented and verified end-to-end on the target host
> (CachyOS, niri 26.04, PipeWire, AMD GPU). The macOS port builds on a real
> Apple Silicon Mac (`entropy`, macOS 27.2.1): `nix build` produces a signed-ready
> `Memoria.app` bundle, Metal-backed headless snapshots render, the CLI runs,
> and model download/SHA-256 verification passes. Runtime macOS acceptance
> (microphone/Accessibility TCC prompts, CGEvent insertion, tray, global
> shortcuts, launchd) still needs to be done at the keyboard on that Mac; see
> [docs/platforms.md](docs/platforms.md). The product binary is `memoria`; the
> dev CLI is `memoria-cli`. The earlier Python prototype lives in
> `../voice-dictation` and is not used at runtime.

![Settings](docs/images/settings-general.png)

## What works

- **Dictation** — toggle via niri binding → `memoria toggle`. HUD overlay shows
  `Listening`, a real input level meter, and a timer; `Transcribing` while ASR
  runs; `Inserted` / `Copied to clipboard` / `No speech` / error states after.
- **Models** — Parakeet TDT v3 int8 ONNX is the default (exact on the test
  utterance, ~0.35 s CPU); Whisper tiny.en and Whisper large-v3-turbo q5_0 are
  available from the Models page. Downloads are SHA-256 verified and only happen
  on an explicit Download action. Nix installs models to the store instead.
- **Insertion** — direct typing into ordinary apps through an in-process
  Wayland virtual keyboard (`zwp_virtual_keyboard_manager_v1`; 12 ms for 79
  chars, `wtype` kept as fallback), clipboard + Ctrl+V for Chromium/Electron,
  **clipboard-only for terminals** (live tests showed ghostty/kitty/alacritty
  ignore synthetic keys on niri, so the app copies and notifies instead of
  losing text), paste for multi-line/non-ASCII, per-app overrides, focus guard
  (never types into a different window; copies + notifies), previous-text
  clipboard restore.
- **Text rules** — spoken commands (`new paragraph`, `new line`, `scratch
  that`, `all caps`), dictionary (whole-word, case-preserving), snippets
  (longest-first, no rescan), optional filler removal, trailing space.
- **Optional local LLM cleanup** — off by default; rewrites the rule-cleaned
  transcript through a loopback-only OpenAI-compatible server (Ollama,
  llama-server, LM Studio), with a settings toggle, bounded timeout and
  automatic fallback to the rule-cleaned text + warning on any failure.
- **Settings** — General, Audio (input picker, auto-stop after silence, max
  length), Models (download/remove/set active), Insertion (method, clipboard,
  focus guard, newline/non-ASCII policy, per-app overrides), Dictionary,
  Snippets, Commands, History (search, copy, delete, clear, retention), About
  (diagnostics, paths, copy diagnostics, quit). First run shows a single setup
  screen (microphone, permissions on macOS, hotkey, model).
- **History** — SQLite + FTS5, 0600, retention prune, no audio stored.
- **CLI / IPC** — `memoria toggle|start|stop|cancel|status|history|copy-last|settings|doctor|quit|models list|models download|transcribe <wav>`. JSON output with
  `--json`. `memoria toggle` auto-starts the background app if needed. `transcribe`
  runs a WAV file through the configured model without starting the app or
  touching history/injection (works headless; used to verify the ASR/Metal path on
  macOS).
- **Single instance / lifecycle** — flock, 0600 Unix socket, stale-socket
  cleanup, per-connection threads, engine thread separate from status queries.
- **Tray** — StatusNotifierItem menu (start/stop/cancel/copy/settings/history/quit).
  Verified registered on the session bus with Noctalia; a tray host is required
  to see it.
- **Nix** — flake package with pinned Rust/Whisper/ONNX Runtime, pinned model
  derivations, Home Manager and NixOS modules, a nix-darwin module that installs
  `Memoria.app` to `/Applications`, signs it (ad-hoc by default or a configured
  identity), and runs it via launchd.

## Quick start (standalone Linux)

```sh
nix build .#memoria
export PATH="$PWD/result/bin:$PATH"

# One-time: download the default model (463 MB zip → 670 MB on disk), or use
# Settings → Models. Verified by SHA-256.
memoria models download parakeet-tdt-v3-int8

# Start the background app (tray + HUD + IPC), then bind in niri:
memoria --background
```

```kdl
// ~/.config/niri/config.kdl
Mod+Alt+D repeat=false { spawn-sh "memoria toggle"; }
```

Or open settings with `memoria settings`. The Nix wrapper puts `pw-record`,
`pactl` (PipeWire pulse), `wtype`, `wl-clipboard` and `notify-send` on PATH and
adds Wayland/xkbcommon/Vulkan/ONNX Runtime to the library path.

### NixOS / Home Manager

```nix
# In your flake inputs: memoria.url = "git+file:///home/mei/Documents/memoria"; (or path:)
# Home Manager:
imports = [ inputs.memoria.homeManagerModules.default ];
programs.memoria = {
  enable = true;                       # installs package + systemd user service
  models = [ "parakeet-tdt-v3-int8" ]; # pinned store paths in the Nix-managed config
  settings.general.language = "en";    # merged into the read-only system layer
  # service.enable = false;            # if you start `memoria --background` yourself
};
```

- The HM module writes the Nix layer to a store file and exports
  `MEMORIA_SYSTEM_CONFIG`; it starts `memoria --background` as a user service
  (`graphical-session.target`). User overrides from the Settings UI go to
  `~/.config/memoria/config.toml` and win over the system layer.
- The NixOS module (`inputs.memoria.nixosModules.default`) installs the package,
  writes `/etc/memoria/config.toml`, sets `MEMORIA_SYSTEM_CONFIG`, and enables
  the PipeWire pulse compatibility layer.
- The nix-darwin module (`inputs.memoria.darwinModules.default`) installs the
  package, writes the system config, copies `Memoria.app` to `/Applications`
  with codesign on activation, and sets up a launchd user agent. It targets
  `aarch64-darwin`; `programs.memoria.signingIdentity` is optional.
- Fleet integration (`~/nixos`, tack pins + den aspects): add a `memoria` pin
  pointing at this repo (e.g. `url = "path:/home/mei/Documents/memoria"`) and a
  `modules/aspects/memoria.nix` that imports
  `inputs.memoria.homeManagerModules.default` and sets `programs.memoria`.
  This repository does not modify the fleet; the exact pin/aspect wiring is
  left to you. Niri bindings are not auto-edited.

## Model defaults and configuration

`parakeet-tdt-v3-int8` is the default because it is fast on CPU and exact on
clear speech. `whisper-large-v3-turbo-q5_0` is only viable on a GPU
(Metal/Vulkan); on CPU it took 24–65 s per utterance. `whisper-tiny-en` is the
low-memory fallback/test model. The GGML Parakeet entry is kept for reference
and not wired into the engine.

Config precedence: defaults < system layer (`MEMORIA_SYSTEM_CONFIG`) < user
`~/.config/memoria/config.toml` (written by the UI) < env overrides
(`MEMORIA_MODEL`, `MEMORIA_LANGUAGE`, `MEMORIA_INPUT`, `MEMORIA_MODE`,
`MEMORIA_COMPUTE`, `MEMORIA_INSERTION_METHOD`). Paths: `$XDG_CONFIG_HOME/memoria`,
`$XDG_DATA_HOME/memoria` (history, downloaded models),
`$XDG_RUNTIME_DIR/memoria` (socket/lock; `MEMORIA_RUNTIME_DIR` overrides for
tests/containers). `history.store_audio = true` is rejected by validation
(audio is never stored).

Key settings (full schema in `crates/memoria-core/src/config.rs`):

```toml
[general]
language = "en"          # or "auto"
trailing_space = true
dry_run = false          # transcribe, never inject (practice/tests)
[audio]
input = "default"        # or a PipeWire source name
silence_stop_ms = 0      # 0 off; 1000/2000/3000 stops after speech + silence
max_utterance_seconds = 600
[asr]
model = "parakeet-tdt-v3-int8"
compute = "auto"         # auto | cpu | gpu
threads = 0              # 0 auto
[insertion]
method = "auto"          # auto | type | paste
restore_clipboard = true
focus_guard = true
unknown_focus = "paste"
newlines = "preserve"
non_ascii = "paste"
[insertion.per_app]
"com.mitchellh.ghostty" = "paste"
[history]
enabled = true
retention_days = 30
[cleanup]
commands = true
fillers = false          # remove um/uh only when enabled
[llm]
enabled = false          # optional local rewrite via an OpenAI-compatible server
model = "qwen2.5:3b"     # any model served by that endpoint
endpoint = "http://127.0.0.1:11434/v1/chat/completions"  # loopback only
timeout_ms = 4000        # 500..30000; on timeout/failure rule-cleaned text is used
prompt = ""              # optional system prompt override
[models]
dirs = []                # Nix-managed model store paths; MEMORIA_MODEL_DIR also works
```

### Optional local LLM cleanup

Off by default. When enabled (Settings → General → Local LLM cleanup, or
`[llm]` above), the rule-cleaned transcript is sent to a **loopback-only**
OpenAI-compatible chat-completions endpoint — for example a local Ollama
(`ollama pull qwen2.5:3b`, default endpoint), `llama-server` (`endpoint =
"http://127.0.0.1:8080/v1/chat/completions"`), or LM Studio. The endpoint must
be `http://127.0.0.1…`, `http://localhost…`, or `http://[::1]…`; remote URLs
are rejected by validation and again before every request. The model is asked
to fix punctuation/capitalization and remove fillers while preserving meaning,
names, numbers, URLs and code; the output is length-checked. Any error, timeout
or implausible response leaves the deterministic rule-cleaned text in place and
adds a warning to the result. Rule-based commands/snippets/dictionary still run
first. No model weights are bundled or downloaded by Memoria.

## Verification on this host

- Live app on niri with GPU: settings window renders; HUD layer appears during
  recording with live level bars; tray registers; focus guard and record/stop
  work through IPC.
- Live dictation through a virtual PipeWire sink with Parakeet: exact transcript
  `The quick brown fox jumps over the lazy dog. This is a real microphone dictation test.`
  — typed into a zenity entry (`mode: typed`, 413 ms inject, 785 ms stop→inserted)
  and copied for a terminal (`mode: copied`, clipboard contains the transcript).
- `cargo test --workspace`: 83 tests pass (1 ignored: host PipeWire capture), including property tests for rules, VAD, and IPC parsing; `scripts/accept-linux.sh` runs the headless virtual-mic acceptance check.
- macOS (on `entropy`, macOS 27.2.1, arm64): `nix build` succeeds; the app bundle is a Mach-O arm64 executable with the expected `Info.plist`; headless Metal snapshots render (`gpu init 302 ms`, first frame 12.9 ms, 1840×1240 PNG); model download verifies `921e4cf8…`; `memoria --background` starts over SSH, answers `status`, and quits; **both ASR engines run end-to-end on macOS via `memoria transcribe`**: Parakeet ONNX 241 ms (exact transcript) and Whisper tiny 451 ms. Microphone/Accessibility TCC prompts, CGEvent insertion, tray, shortcuts and launchd still need a manual session on the Mac.
- macOS cross-compile checks: `cargo clippy -p memoria-platform -p memoria-insert -p memoria-audio --target aarch64-apple-darwin -- -D warnings` is clean.
- Nix module evaluation: `scripts/check-nix-modules.sh` passes against pinned nixpkgs, home-manager and nix-darwin: HM service command + generated config (language/model dirs), NixOS env var + `/etc/memoria/config.toml` + PipeWire pulse, darwin `MEMORIA_SYSTEM_CONFIG` + launchd program arguments.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- Headless snapshots of every settings page and the HUD (CPU painter, no display
  needed): see `docs/images/`.
- `nix build .#memoria` succeeds on this host: 51 MB binary, 1.0 GiB closure including ONNX Runtime, PipeWire/PulseAudio tools, `wtype`, `wl-clipboard`, `notify-send` and Wayland/Vulkan loader. The Nix-built binary loads the pinned Parakeet model and passes `scripts/accept-linux.sh` (ASR 342 ms). `nix build .#packages.x86_64-linux.models.whisper-tiny-en` verifies the pinned model hash (`921e4cf8…`).

See [docs/architecture.md](docs/architecture.md), [docs/platforms.md](docs/platforms.md),
[docs/performance.md](docs/performance.md), [docs/copy.md](docs/copy.md),
[docs/security.md](docs/security.md), [docs/development.md](docs/development.md).

## Known limits

- macOS runtime acceptance (TCC prompts, CGEvent insertion, tray, shortcuts,
  launchd) still needs a manual session on the Mac; the build and non-interactive
  checks pass (see docs/platforms.md).
- Terminals are clipboard-only in automatic mode (copy + notification, no
  synthetic paste); Chromium/Electron use clipboard + Ctrl+V.
- No streaming partial transcripts; insertion happens once after stop.
- Linux global shortcuts via the portal are not registered; niri bindings are
  the supported trigger, and niri 26.04 has no key release for push-to-talk.
- Local LLM cleanup requires a user-provided OpenAI-compatible server on
  loopback (no weights are bundled); it is off by default and falls back to
  rule cleanup on any failure.
- `whisper-vulkan`/Metal builds: the crate exposes a `vulkan` feature and the
  macOS target enables Metal, but the Nix package builds CPU Whisper only.
- UI snapshots are generated, not pixel-compared in CI (AA differs between CPU
  and GPU rendering).
- The initial 25 MB binary / 450 ms p50 budgets predated Rune and the measured
  wtype cost; revised numbers are in docs/performance.md.

## Repository layout

```
crates/memoria-core      config, rules, VAD, model manifest, IPC types, state
crates/memoria-audio     Linux PipeWire capture (pw-record), level meter, resampler
crates/memoria-asr       transcribe-rs adapters (Whisper, Parakeet ONNX)
crates/memoria-insert    insertion planning + Linux Wayland backend, focus guard
crates/memoria-store     SQLite history
crates/memoria-platform  paths, flock, Unix-socket IPC, local time
crates/memoria-engine    dictation state machine, snapshot, history, IPC handle
crates/memoria-models    SHA-256 verified downloads, archive extraction
crates/memoria-daemon    headless development binary
crates/memoria-cli       CLI library + dev binary (`memoria-cli`)
crates/memoria-app       Rune desktop app (`memoria`)
nix/                     modules, model package definitions
docs/                    architecture, platforms, performance, copy, development
```

## License

MIT — see [LICENSE](LICENSE). Components and model licenses are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
