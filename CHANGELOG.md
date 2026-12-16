# Changelog

## 0.1.0 (2026-12-15)

First implementation of Memoria as a native Rust product.

### Added
- Optional local LLM cleanup (off by default): after deterministic rules, the
  engine can rewrite the transcript through a loopback-only OpenAI-compatible
  `/v1/chat/completions` server (Ollama/llama-server/LM Studio). Config
  `[llm]` (`enabled`, `model`, `endpoint`, `timeout_ms`, `prompt`), UI toggle in
  Settings → General, `llm_ms` in results. Remote endpoints are rejected;
  failures/timeouts keep the rule-cleaned text with a warning. Live-tested
  against a mock local server (cleaned text inserted; refused connection
  fallback). Verified with the Nix release binary: token/request contains the
  transcript, cleaned text inserted + trailing space, refused connection keeps
  rule-cleaned text with warning; macOS Nix build and General snapshot with the
  toggle also verified.
- Native Wayland virtual-keyboard injector (`zwp_virtual_keyboard_manager_v1`,
  vendored protocol XML, memfd keymap, batched events; `wtype` fallback):
  live-verified typing (12 ms debug / 26 ms release for 79 chars vs 413 ms with
  wtype) and native Ctrl+V paste in a nested niri; release run measured 382 ms
  stop→inserted including Whisper tiny ASR (352 ms); clipboard restore unchanged.
- Single `memoria` binary with CLI dispatch (`toggle`, `start`, `stop`, `cancel`,
  `status`, `history`, `copy-last`, `settings`, `doctor`, `quit`, `models
  list|download`, `transcribe <wav>`) and Rune desktop app (settings, onboarding, HUD overlay with
  live input meter, tray menu, single instance, IPC).
- Dictation engine: PipeWire capture (Linux) and CoreAudio/cpal capture
  (macOS, compile-checked), VAD, warm ASR worker, spill-free snapshot/status,
  max-length watchdog, optional silence auto-stop, cancellation, history
  retention prune at startup/reload.
- ASR through transcribe-rs 0.3.12: Parakeet TDT v3 int8 ONNX default (exact,
  ~0.33 s CPU), Whisper tiny/turbo selectable; SHA-256 verified downloads;
  pinned Nix model derivations.
- Deterministic cleanup: spoken commands, dictionary, snippets, filler removal,
  trailing space; per-app insertion overrides; focus guard with clipboard +
  notification fallback; clipboard restore.
- Insertion backends: Linux Wayland via wtype/wl-clipboard (GTK typing,
  Chromium/Electron paste, terminal copy-only because terminals ignore synthetic
  keys on niri); macOS CGEvent typing/Cmd+V/clipboard with Accessibility and
  secure-input checks.
- Nix flake: package, model packages, `ui-snapshots` check, Home Manager and
  NixOS modules, nix-darwin module with `/Applications/Memoria.app`,
  codesign on activation and launchd agent.
- Docs: architecture, platforms, performance, copy deck, security, development,
  spike reports, third-party notices; CI workflow; host acceptance script;
  `scripts/check-nix-modules.sh` evaluates the HM, NixOS and nix-darwin modules
  against pinned inputs (service command, generated configs, env vars, launchd).
- Tests: 83 passing (unit, integration with fake wtype/niri, Rune headless UI
  interactions, property tests for rules/VAD/IPC); clippy `-D warnings` and
  rustfmt clean; macOS platform/insertion/audio crates cross-check clean for
  aarch64-apple-darwin.

### Not included
- Local-LLM rewriting (`llm.enabled = true` is rejected).
- Streaming partial transcripts, notarization/DMG, Intel macOS.
