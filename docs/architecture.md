# Architecture

```
hotkey (niri bind / macOS global) ──► IPC (unix socket) ──► EngineHandle
                                                               │ commands (channel)
                                                               ▼
                                                    Engine thread (state machine)
        capture (pw-record / cpal) ─► VAD trim ─► ASR worker ─► rules ─► insertion
                                                               │
                                                               ▼
                                                      Snapshot (Mutex) ─► UI / status / doctor
                                                      History (SQLite)
```

- **Single process** owns audio, ASR, insertion and history. The CLI is a thin
  client; `memoria toggle` launches `memoria --background` if no instance is
  running.
- **Engine thread** executes commands sequentially. Status/history/doctor are
  served from the shared `Snapshot` and the history mutex without touching the
  engine thread, so a slow ASR never blocks status.
- **Single instance** is enforced by an exclusive `flock` and a 0600 socket in a
  0700 runtime directory; cleanup is ownership-checked.
- **Insertion planning** is pure and unit-tested: per-app override > explicit
  method > newline/non-ASCII rules > app class (terminal → Ctrl+Shift+V,
  Chromium/Electron → Ctrl+V, other → type) > unknown-focus policy. The focus
  guard compares the window at recording start with the window at insertion
  and falls back to the clipboard when they differ.
- **Text rules** are deterministic and ordered: commands → snippets →
  dictionary → fillers (opt-in) → newline policy → whitespace → trailing space.
- **Audio (Linux)** is captured through `pw-record` (16 kHz mono s16le); source
  names are resolved to PipeWire node ids via `pactl`, and the input level is
  computed in the reader thread for the HUD meter. Auto-stop after silence is a
  watcher thread that only fires after speech above the VAD threshold.
- **Insertion (Linux)** is planned in pure code and executed with an in-process
  `zwp_virtual_keyboard_manager_v1` injector (vendored protocol XML, memfd
  keymap, batched key events; wtype fallback) plus `wl-clipboard`. Terminals are
  clipboard-only in automatic mode because live tests showed
  ghostty/kitty/alacritty ignore synthetic keyboard events on niri;
  Chromium/Electron paste via Ctrl+V; other apps type directly.
- **Config** is layered TOML (defaults < system < user < env < flags) with
  provenance for the UI. **History** is SQLite + FTS5, 0600, retention-pruned;
  audio is never stored.
- **Platform boundaries**: `memoria-insert` (Wayland; macOS pending),
  `memoria-audio` (PipeWire; CoreAudio pending), `memoria-platform` (paths,
  flock, IPC) are the only crates that touch OS primitives; everything else is
  pure Rust. The Linux platform layer is the only crate allowed audited `unsafe`
  (flock, geteuid, localtime_r); core, UI and engine forbid it.
