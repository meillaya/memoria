# Memoria ASR spike — `transcribe-rs` 0.3.12 (Whisper + Parakeet) on CachyOS / Ryzen 7 5700X

Date: 2026-12-15.  Workspace: `/home/mei/Documents/.memoria-spikes/asr/`
Host: 8c/16t Ryzen 7 5700X, 62 GB RAM, **no `/dev/dri`** (sandbox cannot see the RX 7800 XT →
all tests CPU-only; Vulkan not built or tested). rustc/cargo 1.100.0. Network available, no sudo.
**Load caveat:** other agents were hammering the host during this spike; `/proc/loadavg` ranged
from ~12 to ~46. Every timing below records the load average at measurement; "clean" figures are
the runs at load ≈ 12–18. Everything is CPU wall-clock for the 6.626 s fixture.

Fixture: `/home/mei/Documents/.vd-work/review/tts.wav` is **22.05 kHz** mono 16-bit, 6.626 s
(not 16 kHz!). `transcribe_rs::audio::read_wav_samples` rejects anything but 16 kHz/mono/16-bit,
so it was resampled with ffmpeg → `audio/tts16k.wav`. Original sha256
`6a4cfbc7f2053a77485f07360cbb191f4cd7a9f6c8ab6300330505f0848c22f0`.
Extra fixtures generated: `audio/tts_trailing_silence.wav` (speech + 3 s digital silence),
`audio/silence_3s.wav`, `audio/noise_3s.wav` (white noise ±3000).

---

## 0. TL;DR / recommendation

* **Both engines work on CPU** through `transcribe-rs 0.3.12` (`whisper-cpp` + `onnx` features).
* **Parakeet TDT 0.6B v3 ONNX int8 is the recommended default for Memoria.**
  * Load once: **~1.0 s**; 6.6 s utterance: **~0.31–0.34 s** (RTF ≈ 0.05) on CPU.
  * Peak RSS **~1.05 GB**; **exact** transcript on the fixture; `""` on silence and noise.
  * Layout = directory with 4 files (see manifest below), 670.6 MB.
* **Whisper tiny.en** works, load **~40–110 ms**, inference **~0.38 s** (8 threads, load ~12;
  range 0.37–3.3 s when host was loaded), peak RSS **~172 MB**, 77.7 MB file. Accuracy is
  worse: `"the quick brown fox jump over the lazy nog. ..."`.
* **Whisper large-v3-turbo q5_0 (CPU) is not usable interactively**: load ~0.2–0.46 s, but
  inference **24–52 s** (4 threads) / **55–65 s** (8 threads) under load 24–46; peak RSS 781 MB.
  Transcript is perfect, but CPU speed is 3.6–9.9× slower than real time.
* **Nix build works** (`nix-build nix/default.nix` → `/nix/store/lagy4iricmq044i0dv89plfpss7phvya-memoria-asr-spike-0.1.0/bin/spike`,
  4.9 MB): nixpkgs `onnxruntime 1.27.1` dynamic, vendored whisper.cpp 1.8.3, rustc 1.99.0.
  Two non-obvious requirements: **pin `ort = "=2.0.0-rc.12"`** (rc.15 breaks compile), and
  **enable GGML AVX2/FMA/F16C explicitly** for the Nix build (otherwise Whisper is ~15× slower).
* **Model-loading model:** models are loaded once and reused across calls (`&mut self` transcription);
  nothing is re-loaded per utterance in our harness.

---

## 1. Dependency findings (Cargo.toml)

Working manifest (`spike/Cargo.toml`):

```toml
[package]
name = "spike"
version = "0.1.0"
edition = "2021"

[dependencies]
transcribe-rs = { version = "=0.3.12", features = ["whisper-cpp", "onnx"] }
# transcribe-rs 0.3.12 declares ort = "2.0.0-rc.12" (caret) and fails against rc.15.
ort = "=2.0.0-rc.12"
hound = "3.5.1"
env_logger = "0.10.0"
```

Resolved versions (from `spike/Cargo.lock`): `transcribe-rs 0.3.12`, `whisper-rs 0.16.0`,
`whisper-rs-sys 0.15.0`, `ort 2.0.0-rc.12`, `ort-sys 2.0.0-rc.12`, `ureq 3.6.0`,
`openssl-sys 0.9.118` (via ort's default `download-binaries`+`tls-native`), `hound 3.5.1`.

### 1.1 CRITICAL: ort version pin

`transcribe-rs 0.3.12` declares `ort = "2.0.0-rc.12"` **without** `=` and without
`default-features = false`. A fresh resolution today picks `ort 2.0.0-rc.15` / `ort-sys rc.15`,
which **fails to compile**:

```
error[E0061]: this function takes 1 argument but 0 arguments were supplied
  --> .../transcribe-rs-0.3.12/src/onnx/session.rs:154:9
   |
154 | Session::builder()?.with_optimization_level(GraphOptimizationLevel::Level3)?;
   | ^^^^^^^^^^^^^^^^-- argument #1 of type `&Environment` is missing
```

Adding `ort = "=2.0.0-rc.12"` downgrades both crates (`Cargo.lock` then pins rc.12) and the
crate compiles. **Memoria must carry that pin (or commit Cargo.lock) until transcribe-rs is
fixed/updated.** `ort 2.0.0-rc.12` defaults = `["std","ndarray","tracing","download-binaries","tls-native","copy-dylibs","api-24"]`.

### 1.2 Feature choice for Linux CPU

* Use `features = ["whisper-cpp", "onnx"]`.
* `whisper-metal` is Apple-only. `whisper-cuda` is NVIDIA-only. `whisper-vulkan` exists
  (Linux) but was **not tested** (no `/dev/dri`, no Vulkan SDK in sandbox; we did not enable it).
  Build/flags for Vulkan are compile-time in whisper.cpp; ORT accelerators are runtime-selectable
  (`set_ort_accelerator`) but require enabling e.g. `ort-webgpu`/`ort-rocm` features and extra
  native libs (not tested).
* GPU note: at runtime whisper.cpp printed `whisper_backend_init_gpu: no GPU found` — expected
  since we built CPU-only. We explicitly pass `use_gpu: false` via `WhisperLoadParams`.

### 1.3 whisper-cpp chain

* `whisper-cpp` → `whisper-rs 0.16.0` (with `whisper-rs/raw-api`) → `whisper-rs-sys 0.15.0`.
* **whisper.cpp version: 1.8.3** (`whisper-rs-sys-0.15.0/whisper.cpp/CMakeLists.txt`:
  `project("whisper.cpp" VERSION 1.8.3)`). It is **not** 1.9.6. whisper.cpp is **vendored inside
  the whisper-rs-sys crate tarball** and copied to `OUT_DIR`; no network and no system whisper lib.
* Build: `cmake` crate (0.1) compiles `libwhisper.a`/`libggml*.a`, linked **statically** into the
  binary. Needs at build time: `cmake` (host: `/nix/store/9xdayymn5yh1c98hg12d13d3ir0sxd4x-cmake-4.4.4/bin/cmake`,
  CMake 4.4.4, **not in default PATH**), a C/C++ compiler (system gcc/g++ used locally; clang
  also present), `make`.
* Bindgen 0.72 runs by default → needs libclang (`/usr/lib/libclang.so` from system clang 23.1
  worked locally). Set `WHISPER_DONT_GENERATE_BINDINGS=1` to copy pre-generated bindings and
  avoid libclang entirely (used in the Nix build).

### 1.4 ORT (onnx) build strategy — ort-sys 2.0.0-rc.12

`transcribe-rs` pulls `ort` with default features, so `ort-sys` gets `download-binaries` +
`copy-dylibs` + `tls-native` + `api-24` (needs ONNX Runtime API ≥ 24, i.e. ORT ≥ 1.24).

Default (network) behaviour, verified from `ort-sys` build stdout:

```
[ort-sys] [DEBUG] Using prebuilt binaries
[ort-sys] [DEBUG] downloading from 'https://cdn.pyke.io/0/pyke:ort-rs/ms@1.24.2/x86_64-unknown-linux-gnu.tar.lzma2'
cargo:rustc-link-search=native=/home/mei/Documents/.vd-nix/cache/dfbin/x86_64-unknown-linux-gnu/acc1cba79c337594ead1d88ca72516147aa60054c84217b53399a31caa5ba671
cargo:rustc-link-lib=static=onnxruntime
cargo:rustc-link-lib=stdc++
```

* dist.txt entry: `none x86_64-unknown-linux-gnu https://cdn.pyke.io/0/pyke:ort-rs/ms@1.24.2/x86_64-unknown-linux-gnu.tar.lzma2 acc1cba79c337594ead1d88ca72516147aa60054c84217b53399a31caa5ba671`.
* Downloaded archive is cached under `$XDG_CACHE_HOME/dfbin/x86_64-unknown-linux-gnu/<sha256>/`
  (here: `libonnxruntime.a`, 90,647,244 bytes) and **statically linked**. Default spike binary:
  29 MB, no `libonnxruntime` in `ldd`.
* This is **not Nix-sandbox-compatible** (build-time network). Also, because the `download-binaries`
  feature pulls `ureq` → `native-tls` → `openssl-sys`, **pkg-config + OpenSSL headers are needed
  at compile time anyway** (first Nix attempt failed with "requires the `pkg-config` utility to
  find OpenSSL").

There is **no Cargo way to turn off** default features on the `ort` that `transcribe-rs` pulls
in (unless patching/forking transcribe-rs), but `ort-sys`'s build script checks environment
**before** downloading:

1. **Chosen strategy — system dynamic ORT:** set `ORT_LIB_LOCATION=<dir with libonnxruntime.so>`
   and `ORT_PREFER_DYNAMIC_LINK=1`. Verified locally against the Nix-store
   `/nix/store/6gkik7x1wl812f129zzkk30qbh7wy0pr-onnxruntime-1.27.1/lib`, and in the real Nix build
   with nixpkgs `onnxruntime 1.27.1`:
   ```
   libonnxruntime.so.1 => /nix/store/dgyvvfz8prc9392h1zk5cmjggb0mg6x7-onnxruntime-1.27.1/lib/libonnxruntime.so.1
   RUNPATH: [.../onnxruntime-1.27.1/lib:...]
   ```
   Binary 4.9 MB; peak RSS 1044 MB; parakeet inference 440 ms (load 17.6). ORT 1.27 supports
   API 24 (onnxruntime package license `mit`).
2. **Static fallback (not built in Nix, would work):** `ORT_LIB_LOCATION=<dir with libonnxruntime.a>`
   (no `ORT_PREFER_DYNAMIC_LINK`). ort-sys searches that dir for `libonnxruntime.a` and links it
   statically; use a fixed-output Nix derivation fetching the pyke tarball above and pinning
   sha256 `acc1cba79c337594ead1d88ca72516147aa60054c84217b53399a31caa5ba671` (or `fetchurl` of
   the ONNX Runtime 1.24.2 release). Gives a self-contained ~29 MB binary.
3. **`load-dynamic` alternative (not tested):** add a direct `ort = { version = "=2.0.0-rc.12",
   features = ["load-dynamic"] }` dependency to unify `ort/load-dynamic` into the graph
   (`ort-sys/disable-linking` → build script returns early, no link/download). At runtime point
   `ORT_DYLIB_PATH` at `libonnxruntime.so` (≥ 1.24). Needs no compile-time ORT lib.

**Do not bump ort to rc.15** until transcribe-rs is updated: rc.15 defaults to API 31 and
downloads ORT **1.31.0**, which is newer than nixpkgs' 1.27.1 and would break the system-ORT
strategy.

---

## 2. CLI and exact API used

Source: `spike/src/main.rs`; build: `spike/` (release binary `spike/target/release/spike`).
Usage: `spike transcribe <whisper|parakeet> <model-path> <wav> [--threads N] [--runs N] [--gpu] [--no-gpu] [--lang L]`
Loads the model once, prints `[load] ... load_ms=`, then runs the WAV `--runs` times printing
`[run] ... infer_ms= rtf=` and `WHISPER_MS`/`PARAKEET_MS` lines with the transcript. Audio read
with `transcribe_rs::audio::read_wav_samples(&wav_path)? -> Vec<f32>`.

### Whisper (whisper-cpp engine)

```rust
use transcribe_rs::whisper_cpp::{WhisperEngine, WhisperInferenceParams, WhisperLoadParams};

let mut engine = WhisperEngine::load_with_params(
    &model_path,
    WhisperLoadParams { use_gpu: false, ..Default::default() }, // flash_attn=true, gpu_device defaults to auto (-1)
)?;
let result = engine.transcribe_with(
    &samples,
    &WhisperInferenceParams {
        language: Some("en".to_string()),
        n_threads: 8,          // 0 => whisper.cpp default (min(4, cores))
        ..Default::default()
    },
)?;
println!("{}", result.text);
```

* `WhisperLoadParams`: `{ use_gpu, flash_attn, gpu_device }`; `GPU_DEVICE_AUTO` is **private** in
  0.3.12 (use `..Default::default()`).
* Defaults in `WhisperInferenceParams`: beam search **beam_size = 3** (hardcoded in
  transcribe-rs `infer()`), `no_context: true`, `suppress_blank: true`,
  `suppress_non_speech_tokens: true`, `no_speech_thold: 0.2`, `translate: false`.
  Beam search 3 is part of why Whisper is slower than a greedy decode.
* Model file: one GGML `.bin` (quantization baked in). Any single ggml whisper file.

### Parakeet (ONNX engine)

```rust
use transcribe_rs::onnx::parakeet::{ParakeetModel, ParakeetParams, TimestampGranularity};
use transcribe_rs::onnx::Quantization;
use transcribe_rs::{SpeechModel, TranscribeOptions};

let mut model = ParakeetModel::load(&model_dir, &Quantization::Int8)?;
let result = model.transcribe(&samples, &TranscribeOptions::default())?; // SpeechModel trait
// or: model.transcribe_with(&samples, &ParakeetParams { timestamp_granularity: Some(TimestampGranularity::Segment), ..Default::default() })?
```

* `ParakeetModel::load(dir, &Quantization::Int8)` opens a directory; `transcribe_with` (inherent,
  takes `ParakeetParams`) and `SpeechModel::transcribe` (trait, `TranscribeOptions`) both work.
* **Expected directory layout** (verified in `src/onnx/parakeet/mod.rs` and README):
  ```
  <model_dir>/
    encoder-model.int8.onnx
    decoder_joint-model.int8.onnx
    nemo128.onnx
    vocab.txt
  ```
  (`resolve_model_path(dir, "encoder-model", Int8)` → `encoder-model.int8.onnx`,
  `decoder_joint-model` → `decoder_joint-model.int8.onnx`; `nemo128.onnx` and `vocab.txt` are
  joined directly; `config.json` is not read by transcribe-rs.)

### Reuse / threading

`SpeechModel: Send` (since 0.3.0) and transcription takes `&mut self`; in our spike the engine is
loaded once and `transcribe_with` called in a loop (3–5 runs). Load times were identical whether
followed by 1 or 5 runs, and per-run inference times did not include load. So Memoria should
hold a `Box<dyn SpeechModel + Send>` (or concrete engine) in a worker thread and reuse it;
model load is **not** per-call. Peak RSS includes the loaded model.

---

## 3. Measured results

Best ("clean") measurements were taken at load ≈ 12–18; noisy ranges are shown for honesty.
No GPU available (`ls /dev/dri` → No such file or directory); all CPU.

### 3.1 Parakeet TDT 0.6B v3 ONNX int8 (CPU)

Command: `./spike/target/release/spike transcribe parakeet models/parakeet/parakeet-tdt-0.6b-v3-int8 audio/tts16k.wav --runs 5`

| metric | value |
|---|---|
| load (once) | **1044.5 ms** (another run 1037.8 ms; under load 24: 1381.9 ms) |
| inference per run (6.626 s WAV) | **318.6, 314.5, 306.5, 319.4, 314.5 ms** → median 314.5 ms, RTF 0.047 |
| transcript | `The quick brown fox jumps over the lazy dog. This is a real microphone dictation test.` (exact) |
| peak RSS (VmHWM polled) | **1051 MB** (Nix build: 1044 MB) |
| process wall (load+1 run) | 1430 ms |
| load avg during clean run | 12.4–12.4 |

Runtime notes: `[load] engine=parakeet ... load_ms=1044.5`, `[run] ... run=0 infer_ms=318.6 rtf=0.048` etc.
Nix-built binary (dynamic ORT 1.27.1, load 17.6): load 1088.6 ms, inference 440.0 / 422.0 ms.

### 3.2 Whisper tiny.en (CPU)

Model `/nix/store/pbhdzdlc0y9n0bn3yysy7zhp0w7pkw6b-ggml-tiny.en.bin`.

| variant | load | inference (6.626 s) | transcript |
|---|---|---|---|
| local, threads=8, runs 4, load 12.4 | 38.0 ms | **385.4, 374.5, 383.9, 385.4 ms** (RTF ~0.058) | `the quick brown fox jump over the lazy nog. This is a real microphone dictation test.` |
| local, threads=4, 9.63 s trailing-silence WAV, load ~36 | 73.8 ms | 781.8 ms | same text, no extra text |
| local, threads=8, load ~20–22 | 84.4 ms | 3196, 2194, **563.5** ms | same / capitalised "The" |
| local, threads=16, load ~22 | 48.5 ms | 10037, 6721, 7822 ms (oversubscribed, worse) | same |
| local, threads=0 (whisper default), load ~20 | 113.7 ms | 3233, 1528, 3328 ms | same |
| Nix build, AVX2, threads=8, load 17.6 | 42.9 ms | 459.5, 448.6 ms | same |
| Nix build, **no AVX2**, threads=8, load 14.6 | 41.7 ms | 7100, 9939 ms (**~15× slower**) | same |

Peak RSS: **172 MB** local / **176 MB** Nix. Load is cheap; inference is fast when idle but has
high variance under host contention. Accuracy is the weak point on this espeak fixture: it drops
the "s" in "jumps" and hears "dog" as "nog". (Not a bug in transcribe-rs; tiny.en + synthetic
espeak voice.)

### 3.3 Whisper large-v3-turbo q5_0 (CPU)

Model downloaded from `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin`
(the lead's `/nix/store/z92d…` path no longer exists). 574,041,195 bytes, sha256
`394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2`.

| variant | load | inference (6.626 s) | load avg |
|---|---|---|---|
| threads=4, runs 2 | 457.0 ms | **24,147.0 ms; 33,154.4 ms** (RTF 3.6–5.0) | ~24 |
| threads=8, runs 2 | 237.8 ms | **54,978.4 ms; 65,358.3 ms** (RTF 8.3–9.9) | 46 |
| threads=4, runs 2 | 166.6 ms | **49,509.8 ms; 51,766.6 ms** (RTF 7.5–7.8) | 35.5 |

Transcript (all runs, exact): `The quick brown fox jumps over the lazy dog. This is a real microphone dictation test.`
Peak RSS **781 MB** (threads=4). Even the most optimistic measured run (24 s for 6.6 s audio) is
~3.6× slower than real time; not acceptable for push-to-talk dictation on this CPU. Load
contention inflated these, but parakeet's ~0.32 s runs at the same loads show the gap is real.

### 3.4 No-speech / trailing-silence behaviour (hallucination check)

| engine | trailing 3 s silence (9.6 s WAV) | pure 3 s silence | 3 s white noise |
|---|---|---|---|
| Whisper tiny.en | same text as clean, **no extra text** (781.8 ms, threads=4) | `""` (610.2 ms) | `""` (2.2 s) |
| Parakeet ONNX | same text as clean, **no extra text** | `""` (1.7–2.1 s, load ~40) | `""` (1.8 s, load ~40) |

(Whisper/Parakeet timings in this table were under load ≈ 35–40, so only the text/no-hallucination
result is meaningful.) Both engines return empty strings on pure silence/noise with their default
params. (Whisper's `no_speech_thold = 0.2`, `suppress_blank = true`; `no_context = true`.)

---

## 4. Nix feasibility — verified working

Files: `nix/default.nix`, `nix/spike-src/` (copy of `spike/` sources), logs `nix-build2.log`
(success, no-AVX2), `nix-build3.log` (success, with AVX2).
Build command:

```bash
export XDG_CACHE_HOME=/home/mei/Documents/.vd-nix/cache TMPDIR=/home/mei/Documents/.vd-nix/tmp
nix-build nix/default.nix -o nix/result -j 8
# -> /nix/store/lagy4iricmq044i0dv89plfpss7phvya-memoria-asr-spike-0.1.0/bin/spike
```

`nix/default.nix` (final, working):

```nix
{ pkgs ? import <nixpkgs> { } }:
rustPlatform.buildRustPackage {
  pname = "memoria-asr-spike";
  version = "0.1.0";
  src = ./spike-src;                 # Cargo.toml + Cargo.lock (ort pinned rc.12) + src/main.rs
  cargoLock.lockFile = ./spike-src/Cargo.lock;
  nativeBuildInputs = [ pkgs.cmake pkgs.pkg-config ];
  buildInputs = [ pkgs.onnxruntime pkgs.openssl ];
  env = {
    ORT_LIB_LOCATION = "${pkgs.onnxruntime}/lib";   # skip ort-sys download, link system ORT
    ORT_PREFER_DYNAMIC_LINK = "1";
    WHISPER_DONT_GENERATE_BINDINGS = "1";           # no libclang/bindgen needed
    GGML_NATIVE = "OFF";
    GGML_AVX = "ON"; GGML_AVX2 = "ON"; GGML_FMA = "ON"; GGML_F16C = "ON";
  };
  doCheck = false;
  meta.mainProgram = "spike";
}
```

Environment used: `<nixpkgs>` = `/nix/store/zjds6z2ybx2jcfhmkcccmn7ml64dn83z-nixpkgs/nixpkgs`,
onnxruntime **1.27.1** (MIT), rustc 1.99.0. (No flake/crane required; buildRustPackage with
`cargoLock` vendored crates via fixed-output derivation worked. A binary cache was used for some
crates, and cargo-deps fetching needed network; the main build itself ran with ORT download
bypassed.)

### Required build inputs (findings)

* **Build-time:** `cmake` (+ gcc/g++ and make from stdenv), `pkg-config`; `openssl` headers
  (because ort's `download-binaries` feature pulls `ureq`/`native-tls`/`openssl-sys` into the
  graph even when we don't download). **No libclang** if `WHISPER_DONT_GENERATE_BINDINGS=1`;
  otherwise add `clang`/`libclang` and set `CLANG_PATH`/`LIBCLANG_PATH`.
* **Runtime libs:** `onnxruntime` (shared `libonnxruntime.so.1`, rpath set to Nix store via the
  Nix rust linker wrapper); gcc libstdc++ from stdenv. No system whisper/ggml libs (vendored and
  statically linked inside the crate).
* **No network** needed by the final build: whisper.cpp is in the whisper-rs-sys crate; ORT is
  supplied by `ORT_LIB_LOCATION`; crates come from `cargoDeps`/cargoLock vendoring.
* **Two pitfalls found:**
  1. First `nix-build` failed: `requires the pkg-config utility to find OpenSSL` → added
     `pkg-config` + `openssl`. (build.log / `nix-build.log`.)
  2. **AVX2:** Nix sandbox build of whisper.cpp had no host CPU features (CMake cache local showed
     `GGML_NATIVE:BOOL=ON`; Nix build log doesn't show; disassembly `objdump -d | grep -c ymm`
     was **1007** for Nix vs **178,526** for local). Result: Whisper tiny was **7–10 s** in the
     Nix binary vs **0.4 s** local. Pass `GGML_*` env vars (whisper-rs-sys forwards every
     `GGML_*`/`WHISPER_*`/`CMAKE_*` env var as a CMake define) — after setting
     `GGML_AVX/AVX2/FMA/F16C=ON`, Nix binary jumped to **11,396 ymm instructions** and tiny.en ran
     in **449–460 ms** (load 17.6), parakeet 422–440 ms. Note this makes the binary require
     x86-64-v3 (fine for Zen 3 / this host; use per-CPU feature flags or GGML_NATIVE for a
     portable build).
* Nix-built binary verified on both engines:
  ```
  [load] engine=parakeet ... load_ms=1088.6
  [run] engine=parakeet run=0 infer_ms=440.0 rtf=0.066
  PARAKEET_MS ... text="The quick brown fox jumps over the lazy dog. This is a real microphone dictation test."
  [load] engine=whisper ... load_ms=42.9
  [run] engine=whisper run=0 threads=8 infer_ms=459.5 rtf=0.069
  WHISPER_MS ... text="the quick brown fox jump over the lazy nog. This is a real microphone dictation test."
  ```

---

## 5. Model manifest entries (exact hashes, sizes, licenses)

### 5.1 Whisper (engine: `whisper` / whisper-cpp; layout: single GGML `.bin`)

**tiny.en**
* id: `whisper-tiny.en` · file: `ggml-tiny.en.bin` (single file) · size **77,704,715 B**
* sha256 `921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f`
  · SRI `sha256-kh5M+Ghv3Zk9zQgaXaW2w2W/3hFi5ysI11rHUomSCx8=`
* source: `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin`
  (host copy: `/nix/store/pbhdzdlc0y9n0bn3yysy7zhp0w7pkw6b-ggml-tiny.en.bin`)
* license: repo ggerganov/whisper.cpp = **MIT**; upstream weights openai/whisper-tiny.en =
  Apache-2.0 (HF metadata). 

**large-v3-turbo q5_0**
* id: `whisper-large-v3-turbo-q5_0` · file: `ggml-large-v3-turbo-q5_0.bin` · size **574,041,195 B**
* sha256 `394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2`
  · SRI `sha256-OUIhcJzVrR9AxG5gMcphvOiJMebgiMGIKUxtWlX/p+I=`
* source: `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin`
  (downloaded to `models/ggml-large-v3-turbo-q5_0.bin`; originally expected Nix path was missing)
* license: ggerganov/whisper.cpp repo MIT (OpenAI Whisper large-v3-turbo weights).

### 5.2 Parakeet TDT 0.6B v3 ONNX int8 (engine: `parakeet` / onnx; layout: directory)

id: `parakeet-tdt-0.6b-v3-int8` · directory name in archives: `parakeet-tdt-0.6b-v3-int8/`

| file (required by transcribe-rs) | size (bytes) | sha256 |
|---|---|---|
| `encoder-model.int8.onnx` | 652,183,999 | `6139d2fa7e1b086097b277c7149725edbab89cc7c7ae64b23c741be4055aff09` |
| `decoder_joint-model.int8.onnx` | 18,202,004 | `eea7483ee3d1a30375daedc8ed83e3960c91b098812127a0d99d1c8977667a70` |
| `nemo128.onnx` | 139,764 | `a9fde1486ebfcc08f328d75ad4610c67835fea58c73ba57e3209a6f6cf019e9f` |
| `vocab.txt` | 93,939 | `d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d` |
| `config.json` (optional, **not read** by transcribe-rs) | 97 | `666903c76b9798caf2c210afd4f6cd60b08a8dbf9800ec8d7a3bc0d2148ac466` |

Total required: **670,619,706 B**.

Archives verified (all four required files are **byte-identical** across mirrors):

1. **Murmure / Kieirra v1.0.0 zip** (clean, exactly the 4 files in `parakeet-tdt-0.6b-v3-int8/`):
   * URL: `https://github.com/Kieirra/murmure-model/releases/download/1.0.0/parakeet-tdt-0.6b-v3-int8.zip`
   * size 463,415,355 B; sha256 `c5d0197e0b98552d8b88c569dbd9715199b68f6d0de17045b96e8541d4f75c03`
     · SRI `sha256-xdAZfguYVS2LiMVp29lxUZm2j20N4XBFuW6FQdT3XAM=` (GitHub API asset `digest` agrees)
   * ⚠️ **The SRI given in the brief (`sha256-rlV7mi5Y6qu/9jRWRPNBlABw8GxsvVAMCM6Ye2tVb2s=`,
     hex `ae557b9a2e58eaabbff6345644f341940070f06c6cbd500c08ce987b6b556f6b`) does NOT match
     the v1.0.0 zip, nor the handy tarball, nor the 1.1.0/1.2.0/1.3.0 zips** (GitHub API digests:
     1.1.0 `9b4b40b6…`, 1.2.0 `2adb3e2e…`, 1.3.0 `6c2f64b1…`). Use the verified hashes above;
     the earlier SRI likely referred to a different/older artifact.
2. **Handy tarball** (transcribe-rs README link; contains the same 4 files plus macOS AppleDouble
   `._*` junk files and extended-attribute tar noise):
   * URL: `https://blob.handy.computer/parakeet-v3-int8.tar.gz`
   * size 478,517,071 B; sha256 `43d37191602727524a7d8c6da0eef11c4ba24320f5b4730f1a2497befc2efa77`
     · SRI `sha256-Q9NxkWAnJ1JKfYxtoO7xHEuiQyD1tHMPGiSXvvwu+nc=` (dir `parakeet-tdt-0.6b-v3-int8/`)
3. **HuggingFace upstream conversion:** `https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx`
   (lists `encoder-model.int8.onnx`, `decoder_joint-model.int8.onnx`, `nemo128.onnx`,
   `vocab.txt`; not downloaded/searched byte-for-byte here).
* **License:** `cc-by-4.0` — both `nvidia/parakeet-tdt-0.6b-v3` and
  `istupakov/parakeet-tdt-0.6b-v3-onnx` declare CC-BY-4.0 on HF. Requires attribution to NVIDIA
  (and Murmure/Handy packaging credit if redistributing their archive).

### 5.3 Local artifacts

* `models/ggml-large-v3-turbo-q5_0.bin`, `models/parakeet/parakeet-tdt-0.6b-v3-int8/` (extracted
  from handy tar), `models/murmure-parakeet-tdt-0.6b-v3-int8.zip` (unzipped under `models/murmure-x/`).
* `models/parakeet-v3-int8.tar.gz` and `models/murmure-parakeet-tdt-0.6b-v3-int8.zip` still on disk.
* `crate/transcribe-rs-0.3.12/` (crate source used to read API/layout).

---

## 6. Recommendation for Memoria

1. **Default engine/model:** Parakeet TDT 0.6B v3 **ONNX int8**
   (`ParakeetModel::load(<dir>, &Quantization::Int8)`; `transcribe(&samples, &TranscribeOptions::default())`).
   On this host: ~1.0 s one-time load, **~0.31–0.34 s per 6.6 s utterance** (RTF 0.05), exact
   transcript, ~1.05 GB resident while loaded. Keep the model loaded in the dictation worker
   (do not reload per call). Bundle `onnxruntime` dynamically in Nix (1.27.1 verified), or
   statically with ORT 1.24.2 prebuilt archive if a self-contained binary is preferred.
2. **Fallback:** Whisper tiny.en (`whisper-cpp`) only if memory is constrained (~172 MB) or for
   English-only contexts where lower accuracy is acceptable; it is also CPU-cheap (~0.38 s) and
   reusable. If Whisper quality matters, large-v3-turbo is **not** acceptable on CPU (24–65 s for
   6.6 s audio); it would need the Vulkan/CUDA/ORT-GPU path (untested here — no `/dev/dri`).
3. **Cargo hygiene:** pin `ort = "=2.0.0-rc.12"` alongside `transcribe-rs = "=0.3.12"` and commit
   `Cargo.lock`; features `["whisper-cpp", "onnx"]` on Linux CPU.
4. **Nix:** reuse `nix/default.nix` pattern (buildRustPackage + cargoLock, `cmake`, `pkg-config`,
   `onnxruntime`, `openssl`, `ORT_LIB_LOCATION`, `ORT_PREFER_DYNAMIC_LINK=1`,
   `WHISPER_DONT_GENERATE_BINDINGS=1`, GGML AVX2/FMA/F16C flags). Add `onnxruntime` to
   runtime deps (rpath handled by Nix).
5. **Open items / not verified:** Vulkan/ROCm GPU paths (no `/dev/dri`); Vulkan feature build;
   parakeet ONNX variants (1.1–1.3) and other quantizations; timings under truly idle host
   (load was 12–46 from co-tenant agents). Model paths from the brief
   (`ggml-large-v3-turbo-q5_0.bin` Nix path) was absent and had to be downloaded.

### Reproduction (key commands)

```bash
export CARGO_HOME=/home/mei/Documents/.memoria-spikes/cargo-home
export XDG_CACHE_HOME=/home/mei/Documents/.vd-nix/cache TMPDIR=/home/mei/Documents/.vd-nix/tmp
export PATH=/nix/store/9xdayymn5yh1c98hg12d13d3ir0sxd4x-cmake-4.4.4/bin:$PATH
cd /home/mei/Documents/.memoria-spikes/asr/spike && cargo build --release
cd ..
./spike/target/release/spike transcribe parakeet models/parakeet/parakeet-tdt-0.6b-v3-int8 audio/tts16k.wav --runs 5
./spike/target/release/spike transcribe whisper /nix/store/pbhdzdlc0y9n0bn3yysy7zhp0w7pkw6b-ggml-tiny.en.bin audio/tts16k.wav --threads 8 --runs 4
./spike/target/release/spike transcribe whisper models/ggml-large-v3-turbo-q5_0.bin audio/tts16k.wav --threads 4 --runs 2
nix-build nix/default.nix -o nix/result -j 8
```

Bench harness: `bench2.py` (polls `/proc/<pid>/status` VmHWM for peak RSS).
