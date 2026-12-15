# Rune UI spike — Memoria

**Date:** 2026-12-15 · **Host:** CachyOS (kernel 7.3.8-1-cachyos), niri 26.04 Wayland, 16 cores / 62 GB RAM
**Rune pin:** `https://github.com/anomalyco/rune` @ `62d28a389b5c0dda28a3720425ff5ebf5bb42b18` (2026-12-15, "fix(docs): make rune and rune-render doctests compile without wgpu/winit crate names (#7947)"), MIT, pre-release (`rune 0.0.1`).
**Spike dir:** `/home/mei/Documents/.memoria-spikes/rune/`

## TL;DR

- **Rune builds and runs headlessly on this host.** `cargo build --release -p hello` succeeded from cold in **5m37s** with rustc/cargo 1.100.0 (Rune pins 1.99.1) and **zero warnings**.
- **The README's git-dependency + git-`[patch.crates-io]` setup works as written.** No vendoring/path-fork workaround is needed for Cargo: Cargo resolves `wgpu`, `wgpu-hal`, and `naga` to `vendor/{wgpu,wgpu-hal,naga}` *inside the Rune git checkout* at the same rev even though those directories are excluded from Rune's workspace. `scripts/check_rune_pins.py` says `Rune pins agree`; no `Patch ... was not used` warnings.
- **Wayland-only build verified:** `default-features = false` + selected features gives a binary whose `ldd` lists only `libc`, `libm`, `libgcc_s`, `ld-linux` — **no X11/Wayland/xkbcommon/Vulkan/fontconfig/freetype/dbus link deps** (Wayland/xkbcommon are `dlopen`'d at runtime by design).
- **Headless `--snap` works with no display server and no GPU:** `hello --snap out/hello-on.png --scene on` exits 0 in ~32–41 ms wall time, produces a 640×400 RGBA PNG (320×200 pt at default `--scale 2`) with 209 distinct colours. Here Vulkan found no adapters (`/dev/dri` absent; only `radeon_icd.json`, no lavapipe), so Rune logged a fallback to `CpuPainter`. Same with `env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_RUNTIME_DIR`.
- **Overlay/tray/global-shortcut/single-instance/login-item/shared-window APIs exist and compile** in a Wayland-only app (`apps/overlay-smoke`, incremental build 10.1 s, no warnings). **But two API names in `crates/rune/README.md` are stale:** there is no `App::tray` and no `App::shortcuts`. Real APIs are `Tray::new(TraySpec, handler)` and the `App::global_shortcut*` builder methods (details in §4).
- **A worked `nix build` exists** (`nixpkg/`, `rustPlatform.buildRustPackage` + `cargoHash`): nixpkgs rustc/cargo 1.99.1 matches Rune's pinned channel; `fetchCargoVendor` handles the git deps. Final build `NIX_EXIT=0` in 367 s (~6m07s) after a one-time ~36 s vendor fetch; Nix-built `hello --snap` PNG is byte-identical to the host build. See §6.
- **Live Wayland behavior (real window, layer-shell overlay, tray host, GlobalShortcuts portal, Vulkan) was not exercised** — only headless, to avoid touching the user's session. Those are the remaining unknowns (§6).

---

## 1. Environment and setup

```sh
export CARGO_HOME=/home/mei/Documents/.memoria-spikes/cargo-home
export XDG_CACHE_HOME=/home/mei/Documents/.vd-nix/cache TMPDIR=/home/mei/Documents/.vd-nix/tmp
# run from /home/mei/Documents/.memoria-spikes/rune

rustc --version   # rustc 1.100.0 (0ef1bc386 2026-11-09)
cargo --version   # cargo 1.100.0 (3acc79c0c 2026-11-05)
nix --version     # nix (Determinate Nix 3.24.1) 2.35.3
uname -a          # Linux massive 7.3.8-1-cachyos ... x86_64
cat /etc/os-release | head -1   # NAME="CachyOS Linux"
echo "$WAYLAND_DISPLAY $DISPLAY"  # wayland-1 :1
ls /dev/dri       # ls: cannot access '/dev/dri': No such file or directory
ls /usr/share/vulkan/icd.d  # radeon_icd.json   (no lavapipe software ICD)
```

- Rune's `rust-toolchain.toml` pins `channel = "1.99.1"` + `clippy`/`rustfmt` + target `wasm32-unknown-unknown`. The host's 1.100.0 compiles cleanly; Nix uses 1.99.1 and also compiles cleanly.
- Shallow pinned clone for reading/reference: `rune-src/` (`git init; git fetch --depth 1 origin <rev>; git checkout FETCH_HEAD`), 372 MB with `.git`, 263 MB without `.git` (needed only for docs/reference and for `scripts/check_rune_pins.py`; **not** needed to build).

## 2. Pinned dependency setup (approach (a) worked)

Root workspace manifest `Cargo.toml` (exact file used for the spike):

```toml
[workspace]
resolver = "3"
members = ["apps/hello", "apps/overlay-smoke"]

[workspace.dependencies]
rune = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18", default-features = false, features = ["accessibility", "cpu-boot", "dbus", "embedded-fonts", "png", "svg", "tooling"] }

# Rune's root Cargo.toml patches wgpu/wgpu-hal/naga with forks under vendor/. Cargo does not
# inherit [patch] from a dependency, so the same patches must be repeated at this workspace root.
[patch.crates-io]
wgpu = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18" }
naga = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18" }
```

`apps/hello/Cargo.toml`:

```toml
[package]
name = "hello"
version = "0.0.1"
edition = "2024"
license = "MIT"

[dependencies]
rune = { workspace = true }
```

Probe: a standalone manifest with the three git patches resolved successfully (`gitpatch-probe/`):

```
$ cargo tree -p wgpu --depth 0
wgpu v30.0.1 (https://github.com/anomalyco/rune?rev=62d28a389b5c0dda28a3720425ff5ebf5bb42b18#62d28a38)
naga 30.0.1 git+https://github.com/anomalyco/rune?rev=...  .../vendor/naga/Cargo.toml
rune 0.0.1 git+https://github.com/anomalyco/rune?rev=...  .../crates/rune/Cargo.toml
wgpu 30.0.1 git+https://github.com/anomalyco/rune?rev=...  .../vendor/wgpu/Cargo.toml
wgpu-hal 30.0.1 git+https://github.com/anomalyco/rune?rev=...  .../vendor/wgpu-hal/Cargo.toml
```

- `Cargo.lock` records all four as one source: `git+https://github.com/anomalyco/rune?rev=62d28a389b5c0dda28a3720425ff5ebf5bb42b18#62d28a38...` (266 packages total in the lock).
- Why it works despite `exclude = [..., "vendor/naga", "vendor/wgpu", "vendor/wgpu-hal"]` in Rune's root `Cargo.toml`: Cargo's git source searches the repo for packages matching the patched names, and the forks are 30.0.1 matching Rune's workspace requirement `wgpu = "~30.0.1"`, `wgpu-hal = "~30.0.1"`, `naga = "~30.0.1"`.
- Pin verification:
  ```sh
  git -C rune-src show HEAD:Cargo.toml > rune-Cargo.toml
  python3 rune-src/scripts/check_rune_pins.py --rune-manifest rune-Cargo.toml --manifest Cargo.toml --lock Cargo.lock
  # Rune pins agree
  ```
- **Offline**: once `CARGO_HOME` is warm (git checkout + crates), `cargo build --release -p hello --offline --locked` → `Finished ... in 0.40s`. Stale git caches under `CARGO_HOME`: cargo git checkout 532 MB (plus 28 KB bare db); `CARGO_HOME` total 1.1 GB (crates + git).
- **Size of "vendoring" if you did it yourself** (not required): the pinned repo working tree is 263 MB without `.git` (372 MB with our shallow clone), of which the three fork dirs total 4.8 MB source (`vendor/wgpu` 2.1 MB, `vendor/wgpu-hal` 2.6 MB, `vendor/naga` 5.0 MB incl. patch files). With approach (a) Cargo fetches the whole repo checkout into `CARGO_HOME/git/checkouts/rune-c9b805e9ed8a3730/62d28a3` (532 MB) automatically.
- **Fallback (b) path deps also resolves** (not compiled, since (a) worked): a separate manifest with
  ```toml
  [dependencies]
  rune = { path = "../rune-src/crates/rune", default-features = false, features = [...] }
  [patch.crates-io]
  wgpu = { path = "../rune-src/vendor/wgpu" }
  wgpu-hal = { path = "../rune-src/vendor/wgpu-hal" }
  naga = { path = "../rune-src/vendor/naga" }
  ```
  resolved all four as `PATH` packages (`pathprobe/`, metadata exit 0, 264 packages). Remember it needs a full checkout of the Rune workspace on disk; `Cargo.toml` `[workspace]` must exist in the probe if nested inside another workspace. Only use this if you need hermetic offline source vendoring inside your tree.
- **Bump rule**: on any rev bump, re-read `<rev>:Cargo.toml` and mirror the `[patch.crates-io]` list at the same URL/rev, then run `check_rune_pins.py`. Also copy `[profile.release]`-style settings if desired (profiles are per-workspace-root and are **not** inherited from Rune's root; see §3).

## 3. Build results

### hello (cold release build)

```sh
cd /home/mei/Documents/.memoria-spikes/rune
cargo build --release -p hello
#    Compiling ... (266 packages in lock; 190 Compiling lines on Linux)
#    Finished `release` profile [optimized] target(s) in 5m 37s
# BUILD_EXIT=0, BUILD_SECONDS=338
```

- Defaults: root workspace has **no** `[profile.release]`, so opt-level 3, no LTO, no strip. Rune's own root profile (`opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, plus per-crate `codegen-units`/`opt-level` overrides for rune crates, wgpu, naga, harfrust, skrifa, wasmi, motion/paint/taffy/svg/zeno) is **not** inherited by an external workspace. Copy it into Memoria's root `Cargo.toml` if you want smaller/faster binaries (not measured here).
- Binary:
  ```
  $ ls -lh target/release/hello
  -rwxr-xr-x 2 mei mei 65M Dec 15 16:19 target/release/hello
  $ file target/release/hello
  ELF 64-bit LSB pie executable, x86-64, dynamically linked, ..., not stripped
  ```
  With `strip`: **51 MB** (`cp target/release/hello /tmp/hello-stripped && strip /tmp/hello-stripped`). Rune's README notes the `tooling` feature alone costs ~3.48 MB in `examples/hello`; `accessibility`/`svg`/`png`/`embedded-fonts`/`dbus` are also on in our feature set.
- `ldd target/release/hello`:
  ```
  /lib64/ld-linux-x86-64.so.2
  libc.so.6
  libgcc_s.so.1
  libm.so.6
  linux-vdso.so.1
  ```
  No X11, xcb, wayland, xkbcommon, Vulkan, GL/EGL, fontconfig, freetype, or dbus libraries at link time. Per `crates/rune/README.md`, Linux loads `libxkbcommon.so.0` and `libwayland-client.so.0` at runtime via `dlopen` (both present on this host). `wayland-rs` uses `dlopen` in this build too, and X11 is compiled out entirely by `default-features = false`.
- **Warnings:** none (`grep -i warning build-hello.log` empty; no `Patch ... was not used`).
- Incremental build of the second binary (`cargo build --release -p overlay-smoke`): **10.10 s**, binary 66 MB, `ldd` same four system libs only.
- Disk: `target/` 1.3 GB after both builds.

### Feature selection (Wayland-only, no X11)

`rune`'s default features include `x11` and many image/media/macOS/Windows/web features. For Memoria use `default-features = false` and opt in:

| Feature | Why for Memoria |
|---|---|
| `tooling` | `--snap`, `--tree`, `--script`, `--list-windows` etc. in **release** builds. Debug builds include them automatically when `json` is on (default). Implies `devtools` + `json`; pulls `rune-preview` + `rustc-demangle` and adds binary size. If production binaries don't need headless flags, make it a dev/CI feature or opt-in cargo feature. |
| `dbus` | **Required for Linux tray** (StatusNotifierItem/dbusmenu), **Wayland global shortcuts** (GlobalShortcuts portal), desktop light/dark theme portal, Secret Service credentials, and the FileChooser portal. Without it: `Tray::new` → `TrayError::Unsupported`, Wayland shortcuts → `ShortcutError::Unsupported`, theme draws dark. |
| `cpu-boot` | `CpuPainter` fallback + CPU-first startup for opaque windows on Linux. This is what made headless `--snap` work here with no GPU. |
| `png` | PNG encode/decode, `TrayIcon::from_png`, clipboard PNG images, `--snap` PNG encoding. |
| `embedded-fonts` | Bundled Inter (sans, medium, semibold) + IBM Plex Mono on web; disable if Memoria ships its own fonts via `AppSpec::fonts`. |
| `svg` | Scalable icons / SVG images (rune-svg). `svg-raster` only if SVGs embed bitmaps. |
| `accessibility` | AT-SPI2/Orca bridge on Linux (`rune-a11y/linux`), plus `--tree` accessibility JSON. Optional if you don't need live screen-reader support; `--tree` still reports the tree. |

Notes:
- **There is no `wayland` feature on `rune`.** On Linux, `rune`'s target dependencies unconditionally enable `rune-window` with `features = ["wayland", "wayland-dlopen"]` and use wayland-client/wayland-protocols/wayland-protocols-wlr/plasma/xkbcommon-dl. The only windowing feature switch is `x11` (on by default). `default-features = false` (without `x11`) gives Wayland-only; clipboard then uses Wayland data-control directly.
- `wayland-csd-frame` / `wayland-csd-title` are documented no-ops retained for compatibility; safe to omit.
- `gles` (OpenGL/GLES fallback when no Vulkan adapter) was **not** enabled in this spike; add `gles` if Memoria needs windowed GL fallback. `native-file-dialog` (rfd over XDG portal, implies `dbus`) was not enabled; add if Memoria opens file pickers.
- Our exact features list: `["accessibility", "cpu-boot", "dbus", "embedded-fonts", "png", "svg", "tooling"]`.

## 4. Headless render (`--snap`)

Minimal app source (`apps/hello/src/main.rs`, adapted from `examples/hello` at the pin; only change is doc comment):

```rust
#![forbid(unsafe_code)]

use rune::tok::{self, motion, type_};
use rune::{AppSpec, Cx, El, col, el, text};

#[derive(Default)]
struct State { on: bool }

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let label = text(if s.on { "Lights on" } else { "Lights off" })
        .font(type_::TITLE).color(t.text);
    let knob = el().key("knob").size(18.0, 18.0).radius(9.0).fill(t.knob)
        .absolute(if s.on { 18.0 } else { 2.0 }, 2.0);
    let switch = el().key("switch").role("switch").label("Lights").checked(s.on).focusable(true).size(38.0, 22.0).radius(11.0)
        .fill(if s.on { tok::accent(0, true) } else { t.control_off })
        .motion(motion::SNAPPY)
        .on_press(|s: &mut State| s.on = !s.on)
        .child(knob);
    col().w_full().h_full().center().gap(16.0).fill(t.bg).child(label).child(switch)
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[("on", |s| s.on = true)],
        ..AppSpec::new("Hello", (320.0, 200.0), State::default, view)
    });
}
```

Commands and evidence:

```sh
# HEADLESS_CMD from repo root:
./target/release/hello --snap out/hello-on.png --scene on
# exit=0, wall 207 ms first run (includes init), ~32-41 ms warm; stdout empty
```

Stderr (reproduced for both runs, including with `env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_RUNTIME_DIR`):

```
rune: no GPU: no GPU adapter: No suitable graphics adapter found; noop not requested, vulkan found no adapters, metal not requested, dx12 not requested, gl not requested, webgpu not requested
rune: headless GPU unavailable (...); falling back to CpuPainter
rune: 1 frames at 60 fps, gpu init 151.7 ms, first frame 9.40 ms, ..., 11 instances
rune: frame cpu p99 9.397 ms, over budget 0 of 0 frames after the first (16.67 ms a frame at 60 fps)
rune: animating frames 0 ..., layout nodes 4, glyphs 8
```

- Output: `out/hello-on.png` — `PNG image data, 640 x 400, 8-bit/color RGBA, non-interlaced`, 5,914 bytes; 209 distinct colours (verified by decoding IDAT; not blank). `out/hello-off.png` — 5,921 bytes, 192 distinct colours, different md5. 640×400 = 320×200 points × default `--scale 2`.
- `--list-scenes` prints `on`. `--tree out/tree.json --scene on` writes a 3,205-byte JSON accessibility tree (`"name": "Lights on"`, roles, bounds). `--size 160x100 --scale 1` → 160×100 PNG.
- **Works with display env unset**: `env -u WAYLAND_DISPLAY -u DISPLAY -u XDG_RUNTIME_DIR ./target/release/hello --snap ...` exit 0, same sizes. No display server needed. No live Wayland/Vulkan path here because there is no GPU adapter in this sandbox (`/dev/dri` absent and no software Vulkan ICD installed); Rune's automatic CPU fallback covers it.
- Timing (warm, stripped env, 5 runs): hello `--snap` 32–41 ms wall; overlay `hud` `--snap` 53–55 ms wall. Internal: GPU adapter probe ~13–24 ms, first frame CPU paint 6.9–15 ms. Release headless startup is effectively instant (~0.03–0.05 s).
- CLI help (excerpt, from `./target/release/hello --help`, available because `tooling` is on):
  ```
  usage: <app> [window]
    --snap OUT.png        render offscreen (no window) to a PNG at --at seconds
    --scene NAME          start from a named scene (--list-scenes)
    --list-scenes         print the app's scene names and exit
    --size WxH            viewport size in points
    --scale N             device scale factor (default 2)
    --tree OUT.json       write the element tree with animated values as JSON
    --window KEY          ... (from overlay README; selects secondary window/overlay)
    ...
  ```
  `--snap` path is relative to cwd; `--at SECONDS` picks virtual time; `--settle` settles layout callbacks; `--size` is in points, `--scale` multiplies pixels.

### Overlay / secondary-window headless check

`apps/overlay-smoke` registers a primary window, a shared-state secondary window, and an overlay, plus compile-time usage of tray/shortcuts/login-item/single-instance:

```
$ env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/overlay-smoke --list-windows
main
second
hud
$ env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/overlay-smoke --window hud --snap out/hud.png
# exit 0; 520x112 RGBA PNG, 5,260 bytes; alpha channel present and non-opaque (21 alpha levels;
# transparent outside the pill) → overlay transparency preserved in headless CPU render
$ env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/overlay-smoke --window second --snap out/second.png
# 720x440 RGBA
$ env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/overlay-smoke --snap out/overlay-main.png
# 840x480 RGBA
```

Headless runs host overlays under the spec name (`hud`), listed by `--list-windows` and selected with `--window`.

## 5. Overlay / tray / global-shortcut / windows / instance API check

Source of truth at this rev: `crates/rune/src/{overlay.rs,overlay/options.rs,overlay/configured.rs,tray.rs,tray/handle.rs,shortcuts/mod.rs,shortcuts/README.md,login_item.rs,open_url/instance.rs,app.rs,app/run.rs,app/hooks.rs,tooling.rs,tooling/app.rs}`, `examples/{background,overlay,electron-port,settings,launcher}`. Everything below except where noted is **compile-verified** by `apps/overlay-smoke/src/main.rs` (builds clean) and/or docs/source.

### 5.1 Non-activating overlay — `App::overlay` exists

```rust
use rune::{App, AppSpec, OverlaySpec, ScreenEdge};

let mut app = App::new(spec);
let hud = app.overlay(
    OverlaySpec::new("hud", (260.0, 56.0), hud_view)   // (name, size in points, view fn)
        .interactive(true)        // pointer clicks reach the view (default: click-through)
        .edge(ScreenEdge::Bottom) // default: Top
        .margin(24.0)             // distance from edge, points
        .align(rune::Align::Center)
        .inset(0.0),
    Hud { label: "Listening…".into() },
); // -> OverlayHandle<Hud>, hidden until .show()
// from any thread: hud.show(); hud.hide(); hud.close(); hud.update(|s, tx| ...);
// hud.availability() -> Availability; hud.failure() -> Option<String>
```

- `App::overlay(&mut self, OverlaySpec<T>, state: T) -> OverlayHandle<T>` (crates/rune/src/app.rs:448). Each overlay has its own state type and `Runtime`, is fed from any thread via `OverlayHandle`, and is drawn transparent above other apps. Bare specs preserve primary-display edge placement and **never request keyboard focus**.
- `OverlaySpec` builder methods (configured.rs): `.edge`, `.margin`, `.align`, `.inset`, `.interactive`, `.options(OverlayOptions)`, `.on_key`, `.on_created`, `.on_availability`, `.poll`, `.setup`, `.compositor`, `.wayland_layer(WaylandLayer|.exclusive_zone(ExclusiveZone)|.span_edge|.span_insets)`, `.rest_after`, `.animate_reveal`, `.font_smoothing`, etc.
- `OverlayOptions` (options.rs:336): `placement: Option<OverlayPlacement>` (`Edge`/`Rect`/`FullScreen`/`AtPointer`/`FollowPointer`), `display: DisplayTarget`, `level: OverlayLevel` (`Status`/`AboveStatus`/`AboveOverlays`), `input: OverlayInput` (`None`/`Regions`/…), `keys: KeyPolicy` (`None`/`OnDemand`/`Exclusive`), `prewarm`, `xwayland_input`, `inhibit_idle`, `inhibit_shortcuts`, `release_keys_on_stall`, `exclude_from_capture`, `follow_pointer`. Use `KeyPolicy::OnDemand` + `OverlayHandle::request_keys` if the overlay should take keys on click/request.
- **Wayland behavior** (overlay.rs module docs): uses `zwlr_layer_shell_v1` (default `WaylandLayer::Overlay`, i.e. above fullscreen; `ExclusiveZone::Auto` = reserve nothing / ignore for FullScreen), output-local input regions, private seat queue; hidden means destroyed on Wayland. Without layer-shell (e.g. GNOME), an overlay taking no input tries XWayland fallback (only with `x11` feature; opt-in `xwayland_input` for interactive ones) and otherwise falls back to an undecorated transparent toplevel reporting degraded placement/stacking/click-through in `OverlayCapabilities`. niri supports layer-shell and is explicitly handled in Rune (layer-shell keymap offset, resize bands, `WindowBackdrop` blur supports niri 26.04+ per `window/backdrop.rs`). **Not live-tested here.**
- Runtime `examples/overlay` (winit `WindowOptions::overlay(display)` per display under `rune::run_windows`) is a *different* API — transparent click-through per-display windows sharing `Live` state. `examples/background` shows the `App::overlay` + `Hud` + `.on_availability` + `OverlayHandle` pattern (250 lines) and is the closest fit for Memoria's recording/transcribing HUD.
- `OverlaySpec::new` requires a `fn(&T, &mut Cx<T>) -> El` view pointer; the root element should not fill the whole surface unless you want an opaque overlay (outside stays transparent).

### 5.2 Tray — **no `App::tray`**; use `Tray::new`

`crates/rune/README.md` says "system status/tray items (`App::tray`...)" — that method does not exist at this rev. Actual API (compile-verified in `apps/overlay-smoke`):

```rust
use rune::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

let icon = TrayIcon::rgba(4, 4, vec![255; 4 * 4 * 4]); // or TrayIcon::from_png(bytes)? (png feature)
let spec = TraySpec::new("dev.memoria.spike", "Memoria", icon) // (stable id, title, icon)
    .tooltip("Memoria dictation")
    .icon_name("dev.memoria.spike")          // optional freedesktop theme icon name
    .menu(vec![
        TrayItem::Action { id: "toggle".into(), label: "Start dictation".into(), enabled: true },
        TrayItem::Check { id: "autostart".into(), label: "Launch at login".into(), enabled: true, checked: false },
        TrayItem::Separator,
        TrayItem::Action { id: "quit".into(), label: "Quit".into(), enabled: true },
    ]);
let tray = Tray::new(spec, move |event| match event {
    TrayEvent::Activate { token } => { /* handle.activate(token) or handle.open() */ }
    TrayEvent::Menu(id) if id == "quit" => { /* handle.quit() */ }
    TrayEvent::Menu(_) => { /* handle.open() */ }
    _ => {}
})?; // Result<Tray, TrayError>; TrayError::{Unsupported, Backend(String)}
// Keep `tray` alive; drop removes the icon.
// Methods: set_menu(Vec<TrayItem>), set_tooltip, set_icon, set_icon_name, set_title, set_highlighted,
//          set_accessibility_label, host_shown() -> Option<bool>, rect().
```

- `TrayEvent::{Activate{token}, MenuOpened, Menu(String), HostChanged(bool), FilesDropped(Vec<PathBuf>)}`. `MenuOpened` can call `set_menu` synchronously to refresh before showing. `Activate.token` is the XDG activation token a Wayland tray host hands over, for `AppHandle::activate(token)` (otherwise `AppHandle::open()`).
- `TrayItem` variants: `Action{id,label,enabled}`, `Check{id,label,enabled,checked}`, `Submenu{label,enabled,items}`, `Separator`, `KeyEquivalent{item, shortcut}` (display-only shortcut hint).
- **Linux implementation**: StatusNotifierItem + `com.canonical.dbusmenu` over zbus; **requires `dbus` feature** (else `TrayError::Unsupported`). Runs on its own thread (works while app window closed); no event loop required. **Icon shows only where a tray host runs** (KDE, waybar, most bars; GNOME needs an AppIndicator extension); without a host `Tray::new` still succeeds and `host_shown()`/`HostChanged` tells whether it's displayed. Dropping `Tray` removes the icon; `tray::remove_all()` on fast exit. `TraySpec::menu_on_primary_click(bool)` opts into opening the menu on primary click.
- `App` must stay alive for the event loop: use `App::keep_running()` / `App::windowless()` so closing the main window doesn't quit a tray app; `AppHandle::quit` / `Tx::quit` quits. Call tray creation in `on_ready`/after startup (not on the UI thread during frames), as `examples/background` does (it gates tray creation on `!headless` to avoid touching the desktop in headless runs).
- Headless behavior: we gate `Tray::new` behind `--tray` and `!headless`; no live tray tested.

### 5.3 Global shortcuts — **no `App::shortcuts`**; builder methods `App::global_shortcut*`

Compile-verified in `apps/overlay-smoke`:

```rust
let app = App::new(spec)
    .global_shortcut_named(
        "ctrl+alt+space",
        "toggle-dictation",              // stable portal id
        "Start or stop dictation",       // description shown in Wayland consent dialog/Settings
        |s: &mut State, _tx: &mut Tx| { s.count += 1; },
    )
    .global_shortcut_hold("ctrl+alt+h", |s: &mut State, ev: GlobalShortcutEvent, _tx: &mut Tx| {
        s.recording = ev.phase == ShortcutPhase::Pressed;   // hold-to-talk press/release
    });
// also: .global_shortcut(accel, fn(&mut S, &mut Tx)), .global_shortcut_hold_named(accel, id, desc, fn),
//       .global_double_press(ShortcutModifier::Alt, ...), .global_double_press_hold(...),
//       .allow_unmodified_shortcuts()
```

Runtime via `AppHandle`: `register_shortcut(Shortcut, impl Fn(&mut S, &mut Tx)+Send+Sync+'static) -> Result<ShortcutId, ShortcutError>`, `register_shortcut_named`, `register_hold_shortcut(_named)`, `register_double_press(_hold)`, `unregister_shortcut(id)`, `take_shortcut_errors()`, `shortcut_owner(&Shortcut)`. Startup builder errors print once and are drained with `take_shortcut_errors()`.

- **Wayland**: xdg-desktop-portal **GlobalShortcuts** (requires `dbus`). No portal → `ShortcutError::Unsupported`. Startup shortcuts bind together in **one** `BindShortcuts` portal session (GNOME/KDE prompt once and remember); register all startup shortcuts up front, before showing windows; runtime (re)binding closes/reopens the session. The portal may ask permission or let the user pick another trigger — `preferred_trigger` is a preference, not an exclusive grab; user cancellation is `PermissionDenied`. Registration is synchronous (portal consent, 2-min bound); use a worker for runtime binding. Modifier double-press has no portal API → `Unsupported` on Wayland. On an XWayland app in a Wayland session Rune tries the portal first and falls back to X11 grabs only if the portal is unavailable or `dbus` is off (X11 grabs need the `x11` feature). `Tx::activation_token()` is available only during the handler for showing a window with focus.
- A chord needs Ctrl/Alt/Super (or F1–F24 / Print Screen) unless `.allow_unmodified_shortcuts()`.
- **For Memoria dictation**, the hold-to-talk `global_shortcut_hold` path exists and gives `GlobalShortcutEvent { id, phase: Pressed|Released }`, which maps to key-down/key-up listening. Risk: niri's xdg-desktop-portal GlobalShortcuts backend must be present and support release events; **live test on niri required**.
- X11 shortcuts (passive grabs) are not built in our Wayland-only config.

### 5.4 Multiple windows / shared state / `App::single_instance` / `rune::login_item` / args

- **Shared-state secondary windows**: `App::shared_window(&mut self, SharedWindowSpec<S>) -> WindowHandle` (compile-verified): `SharedWindowSpec::new("second", "Title", (w, h), view_fn)` opens a secondary native window rendering/mutating the primary app's state `S` with its own view/tree/focus/clocks; mutating `S` in either window marks all shared windows dirty and wakes them; closing the secondary drops only that window, not `S`; `SharedWindowSpec::keep_running()`, `Tx::open_shared_window`, `AppHandle::open_shared_window`, `WindowHandle::{open,close,show,hide,activate}`. Independent typed windows: `App::window(WindowSpec<T>) -> (AppHandle<T>, WindowHandle)`, `rune::run_windows`, `rune::open_window`. Headless: `--list-windows` shows `main`, `second`, `hud`; `--window KEY` selects.
- **`single_instance`**: free function `rune::single_instance(id: &str) -> bool` (not an `App` method). Call first in `main`, before opening a window: returns `false` if another instance already runs (your launch args/links were forwarded to it; return from `main`), `true` if this is the primary. Linux: binds a Unix socket `$XDG_RUNTIME_DIR/rune-instance-<id>.sock` (user-only) and, when `dbus` is on and `id` is a valid bus name, also owns `id` on the session bus and serves `org.freedesktop.Application` (`Activate`, `ActivateAction`, `Open`) for `DBusActivatable=true` desktop entries; opt out of the bus claim with `App::single_instance_dbus(false)`. Forwarded links go to `App::on_open_url` (`Open` file:// URIs → `App::on_open_files`); a launch without links brings the front window forward (`App::on_reopen`). `rune::release_instance()` lets go before exit. `rune::url_schemes(["memoria"])` restricts which args count as links. Compile-verified (guarded by `--live` in the smoke app; not run live).
- **`rune::login_item`**: module with `login_item_status()`, `set_login_item(enabled: bool)` (root re-exports `LoginItemStatus`, `LoginItemError`, `LoginItemOptions`, `login_item_status`, `set_login_item`, `LoginItemError`), and `rune::login_item::{status, enable, enable_with(&LoginItemOptions), disable, disable_with, open_settings}`. Linux: writes an XDG autostart entry `$XDG_CONFIG_HOME/autostart/<app-id>.desktop` (fallback `~/.config/autostart`), with `Desktop Entry` `Exec=` escaping, preferring `$APPIMAGE` over `current_exe()`; inside Flatpak uses the Background portal. Options: `LoginItemOptions::new().app_id("dev.memoria.spike").display_name("Memoria").arg("--hidden")` (launch args applied on Linux/Windows, ignored on macOS). Statuses: `Enabled`, `Disabled`, `RequiresApproval`, `NotFound`, `Unsupported`. **Blocking** (filesystem/daemon) — call from `App::on_ready` or `rune::task::spawn` and land the result via `AppHandle::update_if`, as `examples/settings/src/main.rs` does (`rune::task::spawn("settings login item", move || { let result = rune::set_login_item(target); handle.update_if(...) })`). Headless runs (`--snap`, tests, `RUNE_LOGIN_ITEM=memory`) use an in-memory map and never touch the host OS. Compile-verified, not live-tested.
- **Args / headless mode**:
  - `App::args(argv)` — "Read Rune's flags from `argv` (without the program name) instead of the process's arguments. An app that owns its command line passes only what it means for Rune, often nothing." `App::try_run()` scopes extra CLI args/headless state to the call; `rune::extra_args()` returns args Rune didn't consume; `rune::is_headless()` says whether a headless tooling run is active; `App::headless_runtime(size, env)` builds a windowless `Runtime` for `cargo test`.
  - Debug builds always include Rune's headless CLI flags (when `json` on); **release builds include them only with `features = ["tooling"]`**. Release without tooling parses no Rune flags (all process args go to `extra_args`; explicit `App::args` headless run fails saying so). With tooling, `--help` lists flags and Rune parses process args automatically (`--snap`, `--tree`, `--script`, `--window`, `--list-windows`, `--list-scenes`, `--size`, `--scale`, `--theme`, ...).
  - App-owned flags (e.g. `--hidden`, `--tray`): read process args yourself or `rune::extra_args()` after Rune parses; pattern in `examples/background`: parse `std::env::args()` and gate tray/overlay desktop work on `!headless` (`--snap|--tree|--script|--list-scenes|--list-windows|--trace|--strip|--video|--html|--desktop`). `examples/overlay` similarly sets `WINDOWED = !args.any(headless flags)`. For a tray/background app: `App::keep_running()` / `App::windowless()`; `App::on_open_args` for args forwarded from a second launch.
  - `App::on_ready(f: impl FnMut(&WindowHandle) + 'static)` exists (hooks.rs macro) — defer network/indexing/tray/secondary windows until after frame 1 per README.

## 6. Nix build

**Worked.** Because `/home/mei/Documents` is a Git repo and untracked files aren't visible to a path flake in a git repo (and we didn't want to mutate its index), the Nix package lives in the clean subdirectory `nixpkg/` (copies of `Cargo.toml`, `Cargo.lock`, `apps/` + `flake.nix`); built with `nix build path:.` from `nixpkg/`. Root `flake.nix` is the same file kept for reference.

```nix
{
  description = "Memoria Rune UI spike (Hello + overlay/tray/shortcut API smoke)";
  inputs.nixpkgs.url = "nixpkgs";           # resolves to registry's DeterminateSystems/nixpkgs-weekly
  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      src = pkgs.lib.fileset.toSource {
        root = ./.;
        fileset = pkgs.lib.fileset.unions [
          ./Cargo.toml ./Cargo.lock
          ./apps/hello/Cargo.toml ./apps/hello/src
          ./apps/overlay-smoke/Cargo.toml ./apps/overlay-smoke/src
        ];
      };
    in {
      packages.${system}.default = pkgs.rustPlatform.buildRustPackage {
        pname = "memoria-rune-spike";
        version = "0.1.0";
        inherit src;
        cargoHash = "sha256-D63usX6vbJBATZdWEPZempUj/XLqz5FqCZYlrPH7xrs=";  # fetchCargoVendor hash
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = with pkgs; [ wayland libxkbcommon vulkan-loader libGL fontconfig freetype ];
        doCheck = false;
        installPhase = ''
          runHook preInstall
          install -Dm755 target/x86_64-unknown-linux-gnu/release/hello $out/bin/hello
          install -Dm755 target/x86_64-unknown-linux-gnu/release/overlay-smoke $out/bin/overlay-smoke
          runHook postInstall
        '';
      };
    };
}
```

- Inputs: nixpkgs registry resolves to `github:DeterminateSystems/nixpkgs-weekly` rev `c555305170f8bdcc9d420912c04cdf3d6d61d08c` (2026-11-30); its **rustc/cargo is 1.99.1**, exactly Rune's pinned channel.
- `cargoHash` mode uses `fetchCargoVendor`, which **does handle git dependencies** (uses `nix-prefetch-git` for the Rune repo + crate downloads from crates.io). Vendor output in `/nix/store/n82v5x…-memoria-rune-spike-0.1.0-vendor` is 475 MB (`source-git-0`, `source-registry-0`, `Cargo.lock`). No manual `cargo vendor` or whole-workspace vendoring was needed.
- First run with `lib.fakeHash` reported:
  ```
  error: hash mismatch in fixed-output derivation '/nix/store/…-memoria-rune-spike-0.1.0-vendor-staging.drv':
           specified: sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
              got:    sha256-D63usX6vbJBATZdWEPZempUj/XLqz5FqCZYlrPH7xrs=
  ```
  (~36 s to fetch/vendor and report the hash; flake.lock written in `nixpkg/flake.lock`).
- Second attempt compiled the whole workspace inside the sandbox with rustc 1.99.1 in **6m52s** (`cargoBuildHook flags: -j 16 --target x86_64-unknown-linux-gnu --offline --profile release`), zero warnings, but failed at my `installPhase` because `cargoBuildHook` builds with `--target x86_64-unknown-linux-gnu`, so binaries are in `target/x86_64-unknown-linux-gnu/release/` (not `target/release/`). Fixed `installPhase` accordingly.
- Third attempt (final): **`NIX_EXIT=0`, 367 s (≈6m07s)**, output `/nix/store/8jmc9wxqjiwxrlcizkpm2m1hqc5631ad-memoria-rune-spike-0.1.0` (`bin/hello` 61 MB, `bin/overlay-smoke` 63 MB; log: `nix-build-3.log`). Nix-built binaries link only glibc/libgcc_s/libm from the Nix store (`ldd`), no Wayland/X11/Vulkan libs (dlopen at runtime; in the sandbox even Vulkan libs could not be loaded and it still worked via CPU fallback). The Nix-built `hello --snap` produced a **byte-identical PNG** to the host build (md5 `ac2719d5a888f2c2554db19eebc955b9`, 640×400, 5,914 B), and Nix-built `overlay-smoke --window hud --snap` produced the 520×112 RGBA overlay PNG. Nix compile log has zero warnings.
- Build inputs needed: with `default-features = false` and dlopen'd Wayland/xkbcommon, `buildInputs` for `wayland`, `libxkbcommon`, `vulkan-loader`, `libGL`, `fontconfig`, `freetype` sufficed (many are dlopen'd at runtime, not link-time, so even fewer may be strictly necessary; `pkg-config` as native build input). At runtime on a host, `libxkbcommon.so.0`, `libwayland-client.so.0`, a Vulkan ICD (or CPU fallback), a StatusNotifierItem host for tray, and xdg-desktop-portal for shortcuts are needed.
- Note: `buildRustPackage`'s default `checkPhase` runs tests; `doCheck = false` was used. Nix builds are pure/offline once `cargoDeps` is fetched; using `cargoLock.lockFile`/`importCargoLock` instead would require `outputHashes` for every git-sourced package (dozens of Rune crates) — `cargoHash`/`fetchCargoVendor` avoids that. Keep `nixpkg/Cargo.lock` in sync when bumping Rune.
- Flake location gotcha: under a git repo, untracked flake files fail with `Path '.../flake.nix' ... is not tracked by Git`; either `git add` them or use `path:.` from a clean directory. Also `src` was restricted with `lib.fileset` so the 1.3 GB `target/` and 372 MB reference clone are not copied into the Nix store.

## 7. Risks / unknowns

1. **No GPU/Vulkan path tested.** `/dev/dri` is absent in this sandbox and no software Vulkan ICD is installed; only `CpuPainter` fallback ran. Real GPU rendering, windowed startup, and Vulkan on niri/radeon are unverified. Expectation: works (Rune supports wgpu Vulkan on Linux; `gles` feature is the GL fallback if desired), but test on the real session.
2. **Live Wayland integration not exercised** (per instructions not to disturb the session):
   - **Overlay**: layer-shell (`zwlr_layer_shell_v1`) should work on niri (Rune has explicit niri support in the codebase). Non-activating + click-through + `interactive(true)` + keyboard policy (`KeyPolicy::OnDemand` + `request_keys`/`inhibit_shortcuts`) need a live check. On compositors without layer-shell, Rune degrades (XWayland only if `x11` feature enabled + opt-in, else toplevel).
   - **Tray**: requires a StatusNotifierItem host. waybar/KDE work; GNOME needs extension. In niri (no built-in bar), verify waybar's tray module is present; otherwise `Tray::new` succeeds but nothing is visible (`host_shown()` returns false).
   - **Global shortcuts**: Wayland needs `xdg-desktop-portal` with a GlobalShortcuts-capable backend on niri (e.g. xdg-desktop-portal-gnome/hyprland or niri's own portal); first launch shows a consent dialog and the user may remap; `global_shortcut_hold` release events depend on portal support. Hold-to-talk reliability and the activation token path must be validated live. X11 grab fallback is absent in Wayland-only builds.
   - **Tray/global shortcut/tray menus over D-Bus** were compile-verified only.
3. **Docs drift / pre-release churn**: `crates/rune/README.md` mentions `App::tray` and `App::shortcuts` which do not exist; `examples/overlay/README.md` says "macOS status items are not implemented" while `tray.rs` implements them now; the overlay README's "Native boundaries" refers to the winit `run_windows` path. Rely on source at the pinned rev (`crates/rune/src`), not README prose. API/semver is 0.0.1 pre-release; pin exact rev + `check_rune_pins.py` on every bump.
4. **Build cost**: cold cargo release build 5m37s (host) / 6m52s compile inside Nix (+ vendor fetch). No warnings. Use source/binary caching in CI (target cache or Nix cache); local incremental rebuilds of an app are ~10 s. The Nix FOD vendor hash changes when Cargo.lock/Rune rev changes.
5. **Binary size**: 65 MB unstripped / 51 MB stripped with `tooling` + `accessibility` + `dbus` + `svg` + `png` + `embedded-fonts`, default release profile. `tooling` adds ~3.5 MB (and pulls rune-preview); if production doesn't need `--snap`, gate `tooling` behind a cargo feature/dev profile. Rune's own `[profile.release]` (opt-level "s", thin LTO, strip, per-crate overrides) is not inherited; copy it into the app workspace root to reclaim size (didn't measure here).
6. **Headless stderr noise**: when no GPU adapter exists, every headless run prints two `rune: no GPU … falling back to CpuPainter` lines to stderr. Exit code is still 0; don't treat stderr as failure in scripts. `--snap` is CPU-painted here; with a real Vulkan adapter it will use the real GPU renderer (possibly different PNG bytes/font AA; pin `--scale`/`--theme` in golden tests).
7. **`--snap` is not a full screen capture**: it renders the app's window/overlay offscreen at `--size` (points) × `--scale` (default 2). Virtual display for window selection is 1920×1080 @2× (overlay README). Overlay PNGs keep transparency (verified: 21 alpha levels in `hud.png`).
8. **Feature pitfalls**: forgetting `dbus` silently disables tray + Wayland shortcuts (returns `Unsupported`); forgetting `tooling` in release makes `--snap` fail (release app parses no Rune flags); forgetting `x11` is desired for X11-free linking but means no XWayland clipboard/overlay fallback. Enable `native-file-dialog` only if file pickers are needed (implies dbus). `accessibility` can be dropped to save binary/compile if Orca isn't needed. No `wayland` feature exists to toggle — just don't enable `x11`.
9. **libxkbcommon / libwayland-client runtime dependency**: they're dlopen'd, so `ldd` doesn't show them; on a minimal host missing them, Wayland window creation would fail at runtime. Nix `buildInputs` include them and `vulkan-loader`/`libGL`/fontconfig/freetype (some may be unnecessary at link time but harmless).
10. **`single_instance` + `on_open_url`** and login-item live behavior (XDG autostart file writing, socket forwarding, D-Bus name) are source-verified/compile-verified only; test interactively, especially in Flatpak or with `DBusActivatable=true` desktop entries.
11. **A11y live AT-SPI** not tested; `--tree` JSON accessibility output verified.

## 8. Recommendation

**Proceed with Rune at pin `62d28a389b5c0dda28a3720425ff5ebf5bb42b18` for Memoria's UI**, using the git-dependency setup as written (no vendoring needed):

1. Root workspace `Cargo.toml`:
   ```toml
   [workspace.dependencies]
   rune = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18", default-features = false, features = ["accessibility", "cpu-boot", "dbus", "embedded-fonts", "png", "svg"] }
   # add "tooling" for dev/CI or a separate feature if release needs --snap/--tree
   [patch.crates-io]
   wgpu = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18" }
   wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18" }
   naga = { git = "https://github.com/anomalyco/rune", rev = "62d28a389b5c0dda28a3720425ff5ebf5bb42b18" }
   ```
   Commit `Cargo.lock`; run `scripts/check_rune_pins.py` on bumps (copy `scripts/check_rune_pins.py` into the repo).
2. For Nix: copy the `nixpkg/flake.nix` pattern (`rustPlatform.buildRustPackage` + `cargoHash` + `fileset` src; install from `target/x86_64-unknown-linux-gnu/release/`), keep `Cargo.lock` in sync, and re-run once to update `cargoHash` when deps change. Pin nixpkgs to a commit with rustc 1.99.1+ (the registry's weekly `c555305…` has 1.99.1).
3. Verify live on niri next (highest-value unknowns): (a) real Wayland window + Vulkan vs CPU fallback startup, (b) `App::overlay` layer-shell HUD appearance/click-through/keyboard, (c) tray in waybar, (d) GlobalShortcuts portal consent + press/release for hold-to-talk. If tray or GlobalShortcuts is blocked by the niri desktop setup, fallback is a normal window/tray-less hotkey or X11/XWayland path (requires enabling `x11`).
4. Keep the spike's `apps/hello` + `--snap` pattern as the CI visual smoke test; expect `rune: no GPU … falling back to CpuPainter` stderr on GPU-less runners.

## 9. Reproduce (shell)

```sh
export CARGO_HOME=/home/mei/Documents/.memoria-spikes/cargo-home
export XDG_CACHE_HOME=/home/mei/Documents/.vd-nix/cache TMPDIR=/home/mei/Documents/.vd-nix/tmp
cd /home/mei/Documents/.memoria-spikes/rune

# Cold build (~5m37s)
cargo build --release -p hello
cargo build --release -p overlay-smoke          # incremental ~10 s

# Headless snapshots (work with no display env / no GPU)
env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/hello --snap out/hello-on.png --scene on
env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/overlay-smoke --list-windows
env -u WAYLAND_DISPLAY -u DISPLAY ./target/release/overlay-smoke --window hud --snap out/hud.png

# Pin check
git -C rune-src show HEAD:Cargo.toml > rune-Cargo.toml
python3 rune-src/scripts/check_rune_pins.py --rune-manifest rune-Cargo.toml --manifest Cargo.toml --lock Cargo.lock

# Nix (flake source must be visible; path: avoids git-tracking and the target/ + rune-src/ trees)
cd nixpkg && nix build path:. --no-link --print-out-paths
```

### File map

- `Cargo.toml`, `Cargo.lock` — spike workspace (git-dependency + git patches), features used.
- `apps/hello/` — minimal app (from `examples/hello`); built binary `target/release/hello` (65 MB).
- `apps/overlay-smoke/` — compile smoke for `App::overlay`/`OverlaySpec`, `Tray`/`TraySpec`/`TrayIcon`/`TrayItem`/`TrayEvent`, `App::global_shortcut_named`/`global_shortcut_hold`, `SharedWindowSpec`, `single_instance`, `login_item::{enable_with, login_item_status, LoginItemOptions}`; binary `target/release/overlay-smoke` (66 MB).
- `flake.nix` (root copy), `nixpkg/` — self-contained Nix flake (`flake.nix`, `flake.lock`, Cargo workspace copies) that built successfully; `nix-build-1.log` (hash probe), `nix-build-2.log` (install path failure), `nix-build-3.log` (final).
- `out/` — `hello-on.png`, `hello-off.png`, `hud.png` (transparent overlay), `overlay-main.png`, `second.png`, `tree.json`, `small.png`, `nix-hello.png` (Nix-built, identical to `hello-on.png`), `nix-hud.png`, logs.
- `build-hello.log`, `build-overlay.log` — cargo build logs.
- `rune-src/` — shallow pinned reference clone (not needed to build; used for reading source/README/examples and pin check). `rune-Cargo.toml` — extracted at pin for `check_rune_pins.py`.
- `gitpatch-probe/` — README-git-patch resolution probe. `pathprobe/` — path-dep/page-patch fallback resolution probe (metadata only).
