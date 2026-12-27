<p align="center">
  <img src="packaging/linux/icons/memoria.svg" alt="Memoria app icon" width="112" height="112">
</p>

<h1 align="center">Memoria</h1>

<p align="center"><strong>Local-first voice dictation for Linux and macOS.</strong><br>Hold a key, speak, and let go.</p>

Memoria is a local-first voice dictation app for Linux and macOS, forked from
[Hex 3](https://github.com/anomalyco/hex) (MIT). Hold a key, speak, and let go:
the transcript is processed on the machine and inserted into the focused app.
No account, cloud service, audio upload, or telemetry is required.

This fork keeps Hex's upstream crate, binary, data paths, bundle ID, and
protocol identifiers (`hex`, `anomaly.hex`, `~/.config/hex`, ...) so it can
still be updated from upstream, while the visible product is **Memoria**. The
Nix package also installs a `memoria` command beside `hex`.

## What this fork adds

- **Deterministic rules** — `dictation_processing.rules`:
  - whole-word, case-preserving dictionary (`{from, to}`)
  - spoken snippets (`{say, insert}`), longest first, no rescanning
  - spoken commands: new line, new paragraph, all caps, scratch that
  - filler removal, newline policy, trailing space
- **Optional local LLM cleanup** — `dictation_processing.llm_cleanup`:
  a loopback-only OpenAI-compatible chat-completions endpoint (Ollama,
  llama-server, LM Studio). It runs only when enabled and falls back to the
  deterministic transcript on any error or timeout. Remote endpoints are
  rejected.
- **Linux insertion policy** — `insertion`:
  - auto-copy in terminal windows instead of sending ignored synthetic keys
  - focus guard: if the focused app changed while recording, copy and notify
    instead of pasting into the wrong window
  - per-application methods: `auto`, `type`, `paste`, or `copy`
- **Nix** — the upstream flake, NixOS and Home Manager modules, plus a
  `darwinModules.hex` module for nix-darwin. The macOS module installs a
  locally built `.app` bundle and manages its launch agent, settings, and model
  download; building the Swift/Metal bridges inside Nix is not supported here.
- **Memoria branding** — window title, tray, desktop entry, settings copy,
  menus, screenshots/meetings default folders, and all interface translations.

The new features are off by default (like upstream's Labs features). Enable
them through `memoria settings` (or `hex settings`) or declaratively with Nix. The detailed schema is
in [docs/memoria.md](docs/memoria.md).

## Build

```sh
nix build .#memoria
export PATH="$PWD/result/bin:$PATH"

# One-time speech model, or use Settings → Models.
memoria model install

# Start in the background (tray + HUD + local API), no window.
memoria start
```

Bind your compositor to the CLI. For niri:

```kdl
Mod+Alt+D repeat=false { spawn-sh "memoria dictation toggle"; }
```

For build-from-source development see `docs/development.md`. Upstream's
architecture and platform notes remain the reference for Hex internals.

## Enable the custom features

With Memoria running (`memoria start`), change the local settings. These
keys are available through the CLI and Nix; the upstream Settings window does
not draw the fork-specific controls yet.

```sh
# Deterministic rules
memoria settings set dictation_processing.rules.enabled true
memoria settings set dictation_processing.rules.dictionary \
  '[{"from":"nix os","to":"NixOS"},{"from":"acme","to":"Acme Corp"}]'
memoria settings set dictation_processing.rules.snippets \
  '[{"say":"my email","insert":"me@example.com"}]'
memoria settings set dictation_processing.rules.commands true
memoria settings set dictation_processing.rules.fillers true
memoria settings set dictation_processing.rules.trailing_space true

# Optional loopback-only LLM cleanup
memoria settings set dictation_processing.llm_cleanup.enabled true
memoria settings set dictation_processing.llm_cleanup.endpoint \
  'http://127.0.0.1:11434/v1/chat/completions'
memoria settings set dictation_processing.llm_cleanup.model qwen2.5:3b

# Linux insertion policy
memoria settings set insertion.enabled true
memoria settings set insertion.terminal_copy_only true
memoria settings set insertion.focus_guard true
memoria settings set insertion.methods \
  '{"com.mitchellh.ghostty":"copy","kitty":"type","dev.zed.Zed":"paste"}'
```

### Home Manager / NixOS

```nix
programs.hex = {
  enable = true;
  autostart = true;
  settings = {
    "dictation_processing.rules.enabled" = true;
    "dictation_processing.rules.dictionary" = [
      { from = "nix os"; to = "NixOS"; }
    ];
    "dictation_processing.rules.snippets" = [
      { say = "my email"; insert = "me@example.com"; }
    ];
    "dictation_processing.rules.fillers" = true;
    "dictation_processing.rules.trailing_space" = true;

    # Optional: requires a local OpenAI-compatible server.
    "dictation_processing.llm_cleanup.enabled" = true;
    "dictation_processing.llm_cleanup.endpoint" =
      "http://127.0.0.1:11434/v1/chat/completions";
    "dictation_processing.llm_cleanup.model" = "qwen2.5:3b";

    "insertion.enabled" = true;
    "insertion.terminal_copy_only" = true;
    "insertion.focus_guard" = true;
    "insertion.methods" = {
      "com.mitchellh.ghostty" = "copy";
      "kitty" = "type";
    };
  };
};
```

The flake exports `homeManagerModules.hex` / `.memoria` and
`nixosModules.hex` / `.memoria`; the option namespace remains `programs.hex`.

### nix-darwin

Build the bundle on the Mac with the upstream macOS build scripts, then let the
module install and sign it at the stable `/Applications/Memoria.app` path:

```nix
programs.hex = {
  enable = true;
  appBundle = /path/to/Memoria.app; # or a package with Applications/Memoria.app
  autostart = true;
  signingIdentity = "Developer ID Application: Your Name (TEAMID)";
  settings."insertion.enabled" = false; # Linux-only policy; still valid JSON
};
```

The module copies the bundle on activation, codesigns it, writes the settings
(`hex settings apply` as the GUI user), and configures a launchd user agent.
The bundle's executable is expected at `Contents/MacOS/hex`. A Nix-native
aarch64-darwin build is not provided because Hex's Swift and Metal bridges
need Xcode's toolchain and the macOS SDK; the module works with a
locally-built bundle.

## Verification

- `cargo test --locked` covers the new rule, LLM, insertion, settings, and i18n
  tests; the `rune_ui` suite exercises 1,568 headless UI cases and goldens.
- `cargo clippy --locked --bin hex -- -D warnings` is the compile check CI runs.
- `scripts/check` runs formatting, code-shape, and the tests.
- `nix build .#memoria` produces the Linux package.
- `nix flake check --no-build` evaluates the flake and its NixOS/Home Manager
  modules. The nix-darwin module was evaluated with a `darwinSystem` on Linux;
  the macOS `.app` build and launch agent still need a Mac.


## Branding

- Icon: [`packaging/linux/icons/memoria.svg`](packaging/linux/icons/memoria.svg), rasterized to `packaging/linux/icons/hicolor/*/apps/anomaly.hex.png`.
- Palette: ink `#14162B`, indigo `#2E3150`, gold `#F4C27A`.
- Product name: **Memoria**. Technical identifiers (`hex`, `anomaly.hex`, data paths) stay for upstream compatibility.

## Upstream and licence

Memoria is a fork of [anomalyco/hex](https://github.com/anomalyco/hex) at
commit `2089b02` (Hex 3.9.1, MIT). Copyright and licence notices are retained
in [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
Hex is copyright Christopher Langton. The original upstream README is
available in the git history of this repository.
