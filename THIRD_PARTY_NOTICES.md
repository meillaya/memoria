# Third-party notices

Memoria is MIT-licensed. It depends on the following components; their licenses
apply to those components, not to Memoria's own code.

| Component | Use | License |
|---|---|---|
| [Rune](https://github.com/anomalyco/rune) (pinned rev `62d28a3…`, MIT) | UI, overlays, tray, Wayland/DBus integration, headless testing | MIT |
| [wgpu](https://github.com/gfx-rs/wgpu), [naga](https://github.com/gfx-rs/wgpu/tree/trunk/naga) (Rune forks) | GPU rendering | MIT OR Apache-2.0 |
| [transcribe-rs](https://github.com/cjpais/transcribe-rs) 0.3.12 | Speech engine abstraction | MIT |
| [whisper-rs](https://github.com/tazz4843/whisper-rs) / [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (vendored 1.8.3) | Whisper inference | MIT |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | Parakeet inference (dynamically linked on Nix, or bundled by `ort`) | MIT |
| [ort](https://github.com/pykeio/ort) 2.0.0-rc.12 | ONNX Runtime bindings | MIT OR Apache-2.0 |
| [NVIDIA Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) weights | ASR model | CC-BY-4.0 (attribution: NVIDIA; ONNX packaging by istupakov / murmure-model 1.0.0) |
| [murmure-model](https://github.com/Kieirra/murmure-model) ONNX package | Parakeet model distribution | MIT packaging; weights CC-BY-4.0 |
| OpenAI Whisper models (`ggml-*` conversions) | Whisper model weights | MIT (conversion repo); upstream OpenAI Whisper Apache-2.0 |
| [Inter](https://rsms.me/inter/) (embedded via Rune) | Interface font | SIL OFL 1.1 |
| [SQLite](https://sqlite.org) (via `rusqlite` bundled) | History storage | Public domain |
| [bsd 2-clause / MIT / Apache-2.0 crates] | Rust dependencies in `Cargo.lock` | See crate metadata; `cargo deny` policy TBD |
| wtype 0.5 | Wayland synthetic keyboard (runtime tool) | MIT |
| wl-clipboard | Clipboard (runtime tool) | GPL-3.0-or-later (separate executable, not linked) |
| PipeWire, pulseaudio tools (`pw-record`, `pactl`) | Capture and source enumeration (runtime tools) | MIT / LGPL-2.1+ |
| libnotify (`notify-send`) | Desktop notifications (runtime tool) | MIT |

Model files are never bundled in the default package; they are separate Nix
derivations or explicit downloads verified by SHA-256.
