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
| Target | Auto behaviour | Evidence |
|---|---|---|
| GTK apps (e.g. zenity entry, editors) | direct typing via `wtype` | live: exact transcript typed into zenity entry; clipboard untouched |
| Chromium / Electron (Zen, VS Code, Slack, …) | clipboard + `Ctrl+V` via `wtype`, restore previous text clipboard | unit-tested planner + fake; prototype evidence that direct wtype corrupts these apps |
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

## macOS — port pending

The UI and engine are platform-neutral, and `nix/darwin-module.nix` sketches the launchd/app-bundle integration, but the macOS backends are not implemented in this revision:

- `memoria-insert/src/macos.rs`: CGEvent Unicode typing, NSPasteboard/Cmd+V, NSWorkspace focus, secure-input check, permissions checks.
- `memoria-audio` CoreAudio capture (the `cpal` dependency is declared behind `cfg(target_os = "macos")`, but the capture path returns an error).
- Push-to-talk via CGEventTap and menu-bar item wiring.
- `.app` bundle assembly with `LSUIElement`, `NSMicrophoneUsageDescription`, stable bundle id `dev.memoria.app`, ad-hoc codesign + optional identity, `/Applications` install path for TCC.
- App window layer: Rune supports macOS Metal/windows/trays, but the app currently gates Linux-only paths and has no macOS hotkey registration.

The darwin module takes a `package` option because this flake does not yet publish an aarch64-darwin package. Do not enable it until the macOS backend lands.
