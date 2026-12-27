# Memoria customizations

Memoria is a display-layer fork of Hex 3.9.1. Technical identifiers stay
`hex` so upstream updates, settings keys, model paths, and the macOS bundle ID
continue to work.

## Rules

`dictation_processing.rules` is a `TextRules` object:

| key | default | meaning |
| --- | --- | --- |
| `enabled` | `false` | run the deterministic pipeline |
| `commands` | `true` | spoken commands (new line/paragraph, all caps, scratch that) |
| `fillers` | `true` | remove filler words (in addition to `labs.filler_words`) |
| `trailing_space` | `true` | append one space to a non-empty dictation |
| `newlines` | `preserve` | `preserve` or `space` |
| `dictionary` | `[]` | whole-word, case-preserving `{from,to}` entries |
| `snippets` | `[]` | spoken `{say,insert}` entries, longest first, single pass |

When rules are enabled, the deterministic pipeline replaces the on-device
neural cleanup for that dictation; explicit mode rewrites (OpenCode) still
run. This keeps snippets and dictionary replacements from being rewritten by
a second model.

## Local LLM cleanup

`dictation_processing.llm_cleanup` is:

```json
{
  "enabled": false,
  "endpoint": "http://127.0.0.1:11434/v1/chat/completions",
  "model": "qwen2.5:3b",
  "timeout_ms": 4000,
  "prompt": ""
}
```

The endpoint must be `http://127.0.0.1`, `http://localhost`, or
`http://[::1]` (no userinfo, query, or fragment). The agent uses Hex's
loopback-only resolver and disables proxies and redirects. The request asks
for cleaned text only; the response is length-checked and never allowed to
replace the deterministic transcript after a failure. A failed request is
reported as a processing warning and the deterministic text is pasted.

## Linux insertion policy

`insertion` contains:

```json
{
  "enabled": false,
  "terminal_copy_only": true,
  "focus_guard": true,
  "methods": {}
}
```

`methods` maps an app id, desktop app name, or the leaf of a reverse-DNS id
(case-insensitively) to `auto`, `type`, `paste`, or `copy`. `auto` copies in
detected terminals when `terminal_copy_only` is on, otherwise pastes.
`type` uses `wtype -` over stdin on Wayland, with `-d 0`; X11 and non-wtype
desktops fall back to copying plus a notification. The focus guard compares
the app/window read when recording starts with the one at insertion time and
copies instead of pasting when they differ.

## Identity

Display copy, window title, tray, desktop entry, menus, and default
screenshots/meetings folders say Memoria. The following remain `hex` for
upstream compatibility and data migration: the crate and binary names,
`anomaly.hex` bundle/desktop IDs, `~/.config/hex`, `~/.local/share/hex`,
`HEX_*` environment variables, `hex.service`, and `hex.config.ts`. The Nix
package installs `/bin/memoria` as a symlink to the wrapped `hex` binary.
