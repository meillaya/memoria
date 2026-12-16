# Measured performance (host: massive, Ryzen 7 5700X, 62 GiB, no GPU passthrough in this test shell)

Measurements were taken with the **debug** host build unless marked Nix/release. Debug builds make Whisper slower; Parakeet is dominated by the optimized ONNX Runtime library.

| Path | Measurement |
|---|---|
| Parakeet TDT v3 int8 (ONNX CPU, 8 threads), 6.6 s utterance | model load ~1.0 s once; ASR 343–411 ms; exact transcript: “The quick brown fox jumps over the lazy dog. This is a real microphone dictation test.” |
| Whisper tiny.en (CPU, 8 threads), 6.6 s utterance | load 38 ms; inference ~374–385 ms; lower accuracy on the synthetic fixture |
| Whisper large-v3-turbo q5_0 (CPU) | 24–65 s per utterance — not viable on CPU; intended for Metal/Vulkan builds |
| Stop → inserted (live app, zenity, Parakeet, wtype typing) — before native injector | 785 ms total: ASR 354 ms + injection 413 ms (`wtype` ~5 ms/char for 79 chars) |
| Injection with native Wayland virtual keyboard (live, nested niri, 79 chars) | **12 ms**; stop→inserted with debug Whisper 569 ms (ASR 541 ms) |
| Native Ctrl+V paste (live, clipboard set/restore) | 189 ms, dominated by deliberate 30 ms + 140 ms clipboard settle/restore delays |
| **Nix-built release binary, nested niri, Whisper tiny** | focus probe + native typing **26 ms**; ASR 352 ms; **stop→inserted 382 ms** (exact text delivered to a zenity entry) |
| Stop → pasted (live, clipboard + Ctrl+V path) | injection ~208 ms (measured in the terminal test before switching terminals to copy-only) |
| Focus probe (`niri msg --json focused-window`) | ~10–20 ms |
| First frame (debug, GPU, 920×620 settings window) | 278 ms (setup 67, init 14, first view 119, window+GPU 78) |
| Headless snapshot (`--snap`, CPU painter) | ~30–50 ms warm, 200 ms cold |
| HUD layer on niri | appears during recording, hides ~1.7 s after stop (transient result) |
| Nix-built ASR spike binaries | Parakeet load 1089 ms / inference 440 ms; Whisper tiny 460 ms |
| Nix-built `memoria` (release, thin LTO) | binary 51 MB; closure 1.0 GiB including PipeWire, PulseAudio tools, wl-clipboard, wtype, libnotify, Wayland/xkbcommon/Vulkan loader and ONNX Runtime; Parakeet ASR 342 ms on the acceptance fixture |
| Nix-built headless snapshot (`--snap`, CPU painter) | 131 ms end-to-end including process start |
| macOS headless snapshot (`entropy`, Metal, 920×620 @2×) | gpu init 302 ms cold, first frame 12.9 ms; HUD first frame 8.4 ms; PNGs 1840×1240 |
| macOS ASR on `entropy` (6.25 s WAV, `memoria transcribe`) | Parakeet ONNX int8 241 ms (exact); Whisper tiny.en 451 ms |
| Local LLM cleanup (mock loopback OpenAI-compatible server, dry-run) | request round-trip < 1 ms; debug ASR 513 ms / total 532 ms; Nix release ASR 379 ms / total 383 ms; refused-connection fallback < 1 ms with rule-cleaned text + warning |

## Budgets (revised to measured reality)

- Hotkey → capture start: ≤ 100 ms (process + IPC + `pw-record` start; measured start round-trip is dominated by UI/Rune wake, 50 ms target).
- Stop → text on CPU with Parakeet + native direct typing: **≤ 0.45 s p50** expected (ASR ~0.33–0.41 s + ~0.02 s injection; debug Whisper run measured 0.57 s). With the wtype fallback it is ~0.8 s; pasting paths ~0.5 s.
- Stop → text with paste (Chromium/Electron), CPU Parakeet: **≤ 0.7 s**.
- HUD updates: 25 Hz polling; level meter 31 Hz; no fake animation.
- Memory: ~1.05 GB with Parakeet ONNX loaded (ORT); ~172 MB with Whisper tiny; idle UI RSS not yet measured (debug binary 640 MB unstripped; release/Nix binary size measured separately).
- Binary size: Rune dominates (release ~60 MB stripped in the spike, plus whisper/ORT linking). The original 25 MB budget assumed a smaller UI stack; it is not met with Rune and is documented rather than hidden.

## Not yet measured
- Release build latency on the host (Nix build result) and macOS Metal/CoreAudio.
- Real local LLM cleanup latency/quality (Ollama/llama-server with a specific model); only the request/fallback path was measured against a mock loopback server.
- Sustained UI frame times at 120 Hz with a long history list.
- Real microphone latency (virtual sink TTS used for repeatable tests; prototype measured 692–799 ms stop→text with whisper tiny + Vulkan and real mic).
