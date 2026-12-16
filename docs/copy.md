# Memoria copy and visual rules

Memoria is a utility. Its UI states facts and offers actions. No marketing, no
apologies, no personality.

## Rules

- Sentence case. Labels 1–3 words. Buttons are verbs: `Add`, `Remove`, `Copy`,
  `Set active`, `Clear history`.
- No exclamation marks, no emoji, no ellipsis except as a progress state in
  the tray menu (`Transcribing…`).
- No "AI", "smart", "magic", "powered", "seamless", "effortless", "supercharge",
  "unlock", "revolutionary", "blazing", "lightning", "empower", "just", "simply".
- Errors state cause then fix. One sentence each.
- Units are exact: `574 MB`, `30 days`, `0:03`.
- Empty states are one short sentence: `No history.`
- The word "dictation" is used, not "voice assistant" or "copilot".

The banned list is enforced by `memoria-app` unit tests over `copy.rs`.

## Screen copy

### Menu bar / tray

| Item | Text |
|---|---|
| Start | `Start dictation` |
| Stop | `Stop dictation` |
| Cancel | `Cancel` |
| Settings | `Settings…` |
| History | `History` |
| Copy last | `Copy last transcript` |
| Quit | `Quit Memoria` |

Tray tooltip: `Memoria — idle`, `Memoria — listening`, `Memoria — transcribing`.

### HUD overlay

| State | Line |
|---|---|
| Listening | `Listening` + timer `0:03` + level meter |
| Transcribing | `Transcribing` |
| Inserted | `Inserted` (hidden after 600 ms) |
| Copied | `Copied to clipboard` (hidden after 2 s) |
| No speech | `No speech` (hidden after 1.5 s) |
| No microphone | `No microphone` (hidden after 3 s) |
| Focus changed | `Copied — window changed` (hidden after 2.5 s) |
| Model missing | `Model not loaded` |
| Secure input | `Secure input is on — copied` |

### Settings → General

`Hotkey` · `Mode` (`Push to talk` / `Toggle`) · `Language` (`Auto` / `English`
/ other) · `Launch at login` · `Trailing space` · `Filler words`
(`Remove "um", "uh"`) · `Spoken commands` (`new paragraph`, `new line`,
`scratch that`, `all caps`) · `Local LLM cleanup` (hint: uses a local
OpenAI-compatible model server; rule cleanup is used if it fails).

### Settings → Audio

`Input` (device list, default marked) · `Stop after silence` (`Off`, `1 s`,
`2 s`, `3 s`) · `Max length` (`5 min`, `10 min`). The live level meter appears
in the HUD while recording.

### Settings → Models

Columns: `Model`, `Languages`, `Size`, `Speed`, `Status`, action. Rows:
`Whisper Large v3 Turbo` — `Multilingual` — `574 MB` — `Fast on GPU` — `Active`
`Parakeet TDT v3` — `25 languages` — `~640 MB` — `Fast on CPU` — `Download`
`Whisper Tiny` — `English` — `78 MB` — `Test` — `Installed`

Buttons: `Download`, `Remove`, `Set active`, `Verify`. Note under table:
`Models are downloaded once and verified with SHA-256.`

### Settings → Insertion

`Method` (`Automatic` / `Type` / `Paste`) · `Restore clipboard after paste` ·
`Focus guard` (`Don't insert if the window changed`) · `Unknown window`
(`Paste` / `Type`) · `Newlines` (`Preserve` / `Replace with spaces`) · `Non-ASCII
text` (`Paste` / `Type`) · `Per-app overrides` (app id → method, `Add`, `Remove`).

### Settings → Dictionary

Empty state: `No words.` Table: `Heard` / `Replace with`. Button `Add`.

### Settings → Snippets

Empty state: `No snippets.` Table: `Say` / `Insert`. Button `Add`.

### Settings → Commands

Read-only list: `new paragraph` → blank line; `new line` → line break;
`scratch that` → discard current transcript; `all caps` → uppercase transcript.
Toggle: `Enable spoken commands`.

### Settings → History

Search placeholder: `Search`. Columns: `Time`, `Text`, `App`. Row actions:
`Copy`, `Insert`, `Delete`. Footer: `Keep history for` (`7`, `30`, `90`, `365`
days) · `Clear history`.

Empty state: `No history.`

### Onboarding

Single screen, up to four sections:
1. `Microphone` — `Choose the input you speak into.` [device list]
2. `Permissions` (macOS) — `Microphone` / `Accessibility` status with
   `Open System Settings` when not allowed.
3. `Hotkey` — `Add this line to your niri config.` [code block] [Copy] (Linux);
   `Hotkeys are set in config.toml under [hotkey].` (macOS)
4. `Model` — `One model is enough. You can change this later.` [two rows with
   Download / Set active] and the button `Start dictating`.


### About / Diagnostics

`Version`, `Engine`, `Model`, `Compute`, `Input`, `Permissions`,
`Last latency`, `Config path`, `History path`, `Model path`.
Buttons: `Copy diagnostics`, `Open config folder`, `Open model folder`.

## Visual tokens

- Light: background `#FAFAF9`, surface `#FFFFFF`, text `#1C1917`, muted
  `#57534E`, border `#E7E5E4`, accent `#2563EB`.
- Dark: background `#141413`, surface `#1C1B1A`, text `#F5F5F4`, muted
  `#A8A29E`, border `#292524`, accent `#60A5FA`.
- Error `#B91C1C` light / `#F87171` dark.
- Spacing 4/8/12/16/24; radii 8 (controls) and 12 (overlay); 1 px borders.
- Type: 13 px body, 15 px heading, 11 px caption; system font on macOS,
  bundled Inter on Linux.
- No gradients, no decorative glass, no illustration, no rounded cards inside
  cards. Hover = surface + 1 step. Focus ring = 2 px accent.
