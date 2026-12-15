# Spike reports

These reports are the primary evidence for the two Phase-0 gates and for the
ASR/model decisions. They were produced in a temporary workspace
(`~/Documents/.memoria-spikes`) during implementation. The reports are kept
here; the large checkouts, build trees and model copies were removed after the
spikes were integrated.

- [rune-spike.md](rune-spike.md): Rune pinned-rev build, Wayland-only features,
  headless `--snap`, overlay/tray/shortcut API findings (including the fact that
  `App::tray`/`App::shortcuts` in the README are stale; the real APIs are
  `Tray::new` and `App::global_shortcut*`), and the first successful Nix build.
- [asr-spike.md](asr-spike.md): transcribe-rs 0.3.12 on Whisper (CPU) and
  Parakeet ONNX int8, exact model layouts/hashes, the ort rc.12 pin, the
  ONNX Runtime dynamic-link Nix strategy, GGML AVX2 flags, and measurements.
