# Security and privacy notes

Memoria is local-only: no accounts, no telemetry, and no remote network calls
during recording, transcription, cleanup or insertion. The only code that
reaches the network is:
- the explicit model download (`memoria_models` via `ureq`), triggered by the
  Models page or `memoria models download`; and
- the optional local LLM cleanup, which sends the rule-cleaned transcript to a
  loopback-only OpenAI-compatible endpoint (validated as `http://127.0.0.1`,
  `http://localhost` or `http://[::1]` in config validation and again before
  each request; remote endpoints are rejected). It is off by default, has a
  bounded timeout, is length-checked, and any failure keeps the rule-cleaned
  text. The transcript is not sent anywhere else.

## Process and IPC
- Single instance enforced by `flock` on `$RUNTIME/memoria.lock`; runtime
  directory is 0700, owned by the user, symlink/foreign-owner checked.
- Unix socket 0600 in the runtime directory; requests are newline-JSON with a
  64 KiB request limit and 4 MiB response limit; server sets read timeouts and
  serves each connection on its own thread.
- Engine state lives on a dedicated thread; status/history/doctor read shared
  state without blocking on ASR. Fast commands and history writes are serialized.
- `memoria` and the CLI resolve the app binary from `MEMORIA_APP_BIN` or their
  own `memoria` filename; no shell interpolation is used for commands.

## Files
- Config `$XDG_CONFIG_HOME/memoria/config.toml`: user layer written atomically
  (temp + rename, 0600); system layer comes from `MEMORIA_SYSTEM_CONFIG`
  (Nix store, read-only). Unknown/invalid values fail validation with a message.
- History SQLite (`history.sqlite3`) in a 0700 data directory, file 0600, WAL
  mode. Audio is never stored (`history.store_audio = true` is rejected).
  Retention is pruned at startup and on config reload; clear/delete are explicit.
- Downloaded models land in `$XDG_DATA_HOME/memoria/models`, SHA-256 verified
  against the embedded manifest before use; archives are extracted with path
  traversal checks and size limits. Model hashes are also pinned in Nix.
- No audio file is written by capture; PCM lives in memory only.

## Insertion safety
- Focus guard: the focused window/app at recording start is compared at
  insertion; if it changed or the probe is unavailable, the transcript is copied
  to the clipboard and a notification is shown; nothing is typed into the new
  window. On macOS the comparison is bundle-id level; on Linux it is niri
  window id/app id.
- macOS: refuses synthetic injection without Accessibility permission or while
  secure input is enabled; copies instead. Linux: terminals are copy-only in
  automatic mode because terminals ignore wtype events on niri.
- Clipboard restore only covers previous *text*; images/rich data are not
  restored. Terminal copy-only mode intentionally leaves the transcript on the
  clipboard.
- Newlines and non-ASCII (Linux) force paste to avoid Return/keymap surprises.

## Unsafe code
- `#![forbid(unsafe_code)]` in core, store, engine, asr, models, audio, insert,
  CLI and app.
- Only `memoria-platform` uses audited `unsafe`: flock, geteuid, localtime_r,
  and (macOS) Keychain-free framework calls (AXIsProcessTrusted,
  IsSecureEventInputEnabled, AVFoundation authorization query). Each block has a
  SAFETY comment; error paths return `Result`, not panic.
- Crates with no release profile: panic = abort, strip symbols, thin LTO.

## Known limitations
- The Linux injection path first uses the in-process Wayland virtual keyboard
  (`zwp_virtual_keyboard_manager_v1`); `wtype` is only a fallback, and
  `wl-clipboard` handles the clipboard. The Nix wrapper pins both executables on
  PATH. A malicious replacement of those binaries on PATH is outside the threat
  model (same as any user-session tool).
- Model files are trusted data after SHA-256 verification; the ONNX runtime and
  whisper.cpp process them in-process without a sandbox. `onnxruntime` is
  dynamically linked on Nix (1.27.1 at pin).
- Clipboard history managers can observe transcripts and restored clipboard text.
- macOS TCC permissions attach to the app bundle's code signature; ad-hoc
  signing changes the cdhash on rebuilds, so permissions may be re-requested.
- Optional local-LLM cleanup sends the rule-cleaned transcript to the configured
  loopback server; a malicious local server can return any text, which is
  length-checked but not semantically verified. Users who do not want this
  should leave `llm.enabled = false` (the default).
- No auto-update; versions are managed by Nix.
