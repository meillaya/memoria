# Platforms

## Linux (NixOS, CachyOS/Arch + niri) — implemented and host-verified

### Capture
- `memoria-audio` records 16 kHz mono s16le through `pw-record` (PipeWire), reading raw PCM from stdout. PipeWire handles device and format conversion.
- Source names are resolved to PipeWire node ids through `pactl list sources` before invoking `pw-record`; `pw-record --target <name>` silently falls back to the default source on this PipeWire build, while a numeric target works. `pactl` requires the PipeWire Pulse compatibility layer (`services.pipewire.pulse.enable` on NixOS).
- Device list: `pactl list sources` (monitors are known there; `pw-dump` does not list null-sink monitors). Fallback: `pw-dump`.
- Input level: RMS over 512-sample windows (32 ms), updated in the reader thread and shown in the HUD.
- Auto-stop after silence is opt-in (`audio.silence_stop_ms`); it only triggers after speech above the VAD threshold has been heard.
- VAD: energy VAD with pre-roll/tail and capped adaptive threshold (same algorithm as the prototype, ported with tests).

### Hotkey and activation
- niri 26.04 bindings are press-only, so the canonical trigger is a compositor binding:

  ```kdl
  Mod+Alt+D repeat=false { spawn-sh "memoria toggle"; }
  ```

- `memoria toggle` connects to the running instance over the Unix socket; if none is running it spawns `memoria --background` and waits for the socket (up to 3.5 s).
- Rune's `App::global_shortcut*` (xdg-desktop-portal GlobalShortcuts) is compiled in the app binary but not registered on Linux; niri + portal release events were not needed for toggle semantics.

### Insertion (verified on this host, niri 26.04 + PipeWire)

The native injector builds a one-level XKB keymap for the unique characters in
the text (Unicode keysyms; evdev keycodes +8 per XKB convention), uploads it
through a memfd, sends key press/release events in one batch, and syncs once.
Paste chords use the protocol's `modifiers` request (Ctrl = 4, Shift = 1).
`wtype` is only a fallback when connecting or the protocol fails. The nested
niri test setup (separate `WAYLAND_DISPLAY`/`NIRI_SOCKET`) is how insertion was
verified without touching the user's focused windows.
| Target | Auto behaviour | Evidence |
|---|---|---|
| GTK apps (e.g. zenity entry, editors) | direct typing via in-process Wayland virtual keyboard (`zwp_virtual_keyboard_manager_v1`), `wtype` fallback | live: exact transcript typed into zenity inside a nested niri; 12 ms injection for 79 chars (wtype was 413 ms); clipboard untouched |
| Chromium / Electron (Zen, VS Code, Slack, …) | clipboard + `Ctrl+V` through the virtual keyboard (or `wtype` fallback), restore previous text clipboard | live native Ctrl+V verified in a GTK entry (clipboard restored); unit-tested planner + fake; prototype evidence that direct typing corrupts these apps |
| Terminals (ghostty, kitty, alacritty) | **clipboard only** (no synthetic keys) | live: `wtype` typing and `Ctrl+Shift+V` chords returned 0 but produced no input in ghostty/kitty/alacritty; text would have been lost, so terminals now copy and notify |
| Other apps | direct typing; fallback to paste if `wtype` fails | live + unit tests |
| Non-ASCII text (Wayland) | clipboard + paste | `wtype` keymap limits; planner unit-tested |
| Multi-line (`newlines = preserve`) | clipboard + paste | planner unit-tested |
| Unknown focus | paste (configurable) | unit tests |

Focus guard: the focused window is captured at start via `niri msg --json focused-window`. If at insertion time the probe fails or the window/app id differs, the transcript is copied to the clipboard, `notify-send` reports it, and the HUD shows `Copied — window changed`. It never types into the new window. Explicit per-app overrides (`[insertion.per_app]`) win over automatic planning, including keeping `Ctrl+Shift+V` for a terminal when the user explicitly chooses `paste`.

Clipboard handling: previous text clipboard is read with `wl-paste` and restored with `wl-copy` after paste (except terminals in copy-only mode, which keep the transcript on the clipboard). Image/rich clipboard contents are not restored.

### Startup and process model
- Single instance: `flock` on `$RUNTIME/memoria.lock`; 0600 socket in a 0700 runtime directory owned by the user; symlink/foreign-owner checks.
- Launch options: `memoria` opens settings; `memoria --background` starts hidden; `memoria settings` opens/raises the window in the running instance.
- Login item toggle writes an XDG autostart entry (`dev.memoria.app`, `--background`); the Nix modules run the app as a systemd user service instead.
- Tray: StatusNotifierItem via Rune over D-Bus; verified that `dev.memoria.app` registers on the session bus with Noctalia's watcher.
- Overlay: Rune `App::overlay` on `wlr-layer-shell`; live-verified namespace `hud` appears above windows on niri, non-activating, with real level bars and timer.
- Settings window: GPU-rendered live on niri; headless PNG snapshots work with no display or GPU (CPU painter).

## macOS — implemented, not yet hardware-verified

The macOS backends exist and build on a real Apple Silicon Mac: on `entropy`
(macOS 27.2.1, aarch64-darwin) `nix build` succeeds and produces
`Applications/Memoria.app` (Mach-O arm64) plus the `bin/memoria` CLI symlink;
headless snapshots render through Metal; `memoria --version` and
`memoria models download whisper-tiny-en` (SHA-256 verified) work. The three
platform crates also cross-check from Linux with
`cargo clippy -p memoria-platform -p memoria-insert -p memoria-audio --target aarch64-apple-darwin -- -D warnings`.

What has **not** been exercised: microphone/accessibility TCC prompts, CGEvent
insertion, secure-input detection, tray/menu-bar interaction, global
shortcuts/hold-to-talk, and launchd startup. Those need a manual session on the
Mac with a signed/granted app bundle.

### Implemented
- **Insertion** (`memoria-platform/src/macos.rs`, `memoria-insert/src/macos.rs`):
  CGEvent Unicode typing in 16-UTF-16-unit chunks (`CGEventKeyboardSetUnicodeString`),
  Cmd+V paste (virtual keycode 9 + Command flag), clipboard get/set through
  `arboard` (text only), frontmost app via `NSWorkspace` (bundle id, name, pid),
  `AXIsProcessTrusted` check, `IsSecureEventInputEnabled` check.
  Without Accessibility permission or during secure input, text is copied to
  the clipboard instead of pretending to insert it.
- **Audio** (`memoria-audio/src/macos.rs`): cpal/CoreAudio capture on a dedicated
  thread, channel downmix, level meter, windowed-sinc resampling to 16 kHz;
  input device list from cpal.
- **Focus guard**: compares the frontmost application's bundle id at start and
  at insertion; a change or unavailable probe copies to the clipboard. This is
  app-level, not window-level (macOS has no niri-style focused-window JSON).
- **App**: `.accessory()` (no Dock icon), menu-bar tray via Rune, global toggle
  shortcut (`Ctrl+Alt+Space`) and hold-to-talk shortcut (`Ctrl+Alt+Shift+Space`)
  registered through Rune's `global_shortcut_named` / `global_shortcut_hold`,
  both set in `[hotkey]`; settings/onboarding include a Permissions section
  showing Microphone and Accessibility status with "Open System Settings".
- **Bundle / Nix**: `nix/Info.plist` with bundle id `dev.memoria.app`,
  `LSUIElement`, and `NSMicrophoneUsageDescription`; the darwin package assembles
  `Applications/Memoria.app` with a `bin/memoria` CLI symlink; the nix-darwin
  module copies the app to `/Applications`, signs it ad-hoc (or with
  `programs.memoria.signingIdentity`), writes the system config, and runs a
  launchd user agent.

### Verified on `entropy` (macOS 27.2.1, arm64)
- `nix build path:.` succeeds; `Info.plist` has `dev.memoria.app`,
  `LSUIElement`, `NSMicrophoneUsageDescription`; binary is Mach-O arm64.
- Headless Metal snapshots: `--snap` for general/onboarding and the HUD; the
  onboarding screen renders the Permissions section with `Not allowed` states
  and `Open System Settings` buttons.
- CLI: `--version`; `models download whisper-tiny-en` downloads and verifies
  hash `921e4cf8…` on macOS (ureq/rustls works).
- `memoria --background` starts over SSH, `memoria status` answers (idle), and
  `memoria quit` stops it. A second run with `MEMORIA_MODEL=whisper-tiny-en`
  logs `whisper model loaded model=whisper-tiny-en gpu=true` (whisper.cpp Metal
  backend loads). Microphone capture was not started, so no TCC prompt was
  triggered.
- The Nix build with the optional local-LLM cleanup changes succeeds; the
  General settings snapshot renders the new `Local LLM cleanup` row/hint.
- `memoria transcribe` runs ASR end-to-end on the macOS build with a WAV:
  Parakeet ONNX int8 (CPU, 8 threads) transcribed the 6.25 s fixture in 241 ms
  exactly; Whisper tiny.en took 451 ms. This exercises the linked ONNX Runtime
  and whisper.cpp paths inside the `.app`/CLI on Apple Silicon.

### Known gaps / what to verify on a Mac
1. Install via the nix-darwin module (or copy `Memoria.app` to `/Applications`
   and `codesign --force --deep --sign -`), launch it, and check:
   - Menu-bar item appears; settings window opens; HUD overlay non-activating.
   - Microphone prompt appears (Info.plist usage string present); cpal capture
     works and produces the expected transcript.
   - Typing into TextEdit/Notes and a browser; clipboard + Cmd+V into
     Chromium/Electron; Terminal typing (macOS auto-mode types directly);
     secure input (password field) copies instead.
   - CGEvent does not need Input Monitoring for posting, but Rune's global hold
     shortcut may; verify the macOS global-shortcut backend and grant
     Accessibility/Input Monitoring accordingly.
   - Focus guard: switching apps mid-recording copies instead of typing.
   - launchd agent starts `memoria --background` after login and the settings
     entry point works from the menu-bar item.
2. TCC caveat: ad-hoc signatures change on every rebuild, so macOS may re-ask
   for Microphone/Accessibility permissions. A stable signing identity or
   disabling sandbox-induced path changes avoids this; the app is installed at
   `/Applications/Memoria.app` for a stable path.
3. Not included: notarization/stapling, DMG distribution, real `.app` bundle
   verification, and the Metal/Whisper build path (the darwin package builds the
   same features as Linux, with `whisper-metal` enabled by the target
   dependency and ONNX Runtime from nixpkgs).
4. `nix/darwin-module.nix` targets recent nix-darwin (`system.activationScripts`,
   `environment.variables`, `launchd.user.agents`); adjust if the fleet's
   nix-darwin predates these options.
