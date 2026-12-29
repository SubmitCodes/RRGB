# Design

## Context

See [proposal.md](proposal.md) for motivation and scope. RRGB is a greenfield Windows-only Rust workspace (`x86_64-pc-windows-msvc`, `rustc` 1.100+) designed as an ultra-lightweight alternative to SignalRGB. Local inspection of SignalRGB 2.5.86 confirms that ~480 supported devices are driven by standalone ES-module `.js` plugins calling a compact host API (`device.*` for HID/channels/subdevices/fans, `bus.*` for SMBus, `serial.*`, `Service.*`) paired with `Components/*.json` LED strip/fan definitions.

No `graphify-out/graph.json` exists yet; this design defines an acyclic crate dependency graph from day one so `graphify cycles` stays empty as the codebase grows.

## Goals / Non-Goals

**Goals:**
- Keep daemon idle memory under ~20 MB RSS and combined daemon + open UI under ~50 MB RSS (zero Chromium, WebView2, Electron, or Qt).
- Run real SignalRGB-format USB HID `.js` plugins (including multi-channel controllers, subdevices, and `Components/*.json`) unmodified.
- Guarantee fault isolation: a misbehaving plugin or slow HID write on one USB device must never stall or crash other devices or the UI.
- Establish clean trait boundaries (`EffectRenderer`, `DeviceTransport`, `SensorFanProvider` placeholder) so Changes 2–5 (PawnIO/SuperIO fan control, SMBus/Serial/UDP, DXGI/WASAPI/WGSL, Macros/LCDs) plug in without refactoring core crates.

**Non-Goals:**
- Executing SignalRGB `.html` Canvas/WebGL effect files (would re-introduce a browser engine and defeat the RAM goal).
- Hardware SMBus/SuperIO/NVAPI fan control, Serial, and Network/UDP device transports (scheduled for Changes 2 and 3; fan/temp `device.*` methods are stubbed safely here).
- Bundling or committing SignalRGB's proprietary plugin or component files in this repository.
- Linux or macOS support in this milestone.

## Architecture & Crate Graph

The workspace uses four strictly acyclic crates (no circular imports possible):

```
                +--------------+
                |  rrgb-core   |  Shared models, 2D canvas, native effects,
                |              |  config schema, IPC message types
                +------+-------+
                       |
          +------------+------------+
          |                         |
          v                         v
+-------------------+      +------------------+
| rrgb-plugin-host  |      |     rrgb-ui      |  Native egui/eframe client
| QuickJS + hidapi  |      |  Named Pipe IPC  |  Closes completely -> 0 MB
+---------+---------+      +------------------+
          |
          v
+-------------------+
|    rrgb-daemon    |  Render loop, device supervisor, tray icon,
|  Named Pipe srv   |  Windows power events, config persistence
+-------------------+
```

## Decisions

### 1. Embedded QuickJS (`rquickjs`) for SignalRGB `.js` Plugin Compatibility
- **Decision:** Embed QuickJS via `rquickjs` inside `rrgb-plugin-host`, creating one isolated QuickJS runtime/context per active device worker thread (and a short-lived metadata scanner runtime during plugin indexing).
- **Rationale:** QuickJS adds ~1–2 MB RAM per process, starts in sub-milliseconds, supports ES modules (`export function ...`), and lets RRGB immediately tap into hundreds of existing SignalRGB `.js` plugins rather than hand-porting ~480 vendor protocols.
- **Alternatives considered:**
  - *Pure Rust native drivers (OpenRGB-style):* Zero JS overhead, but multi-year maintenance burden to approach SignalRGB's device matrix.
  - *V8 / Deno Core:* Far higher RAM footprint (~40–80 MB baseline) and heavy binary size, defeating the low-RAM goal.
  - *Boa (pure Rust JS):* No C dependency, but slower and higher memory usage than QuickJS for 30–60 FPS per-device `Render()` loops.

### 2. SignalRGB Plugin Shim & Global Parameter Binding Strategy
- **Decision:** When loading a `.js` plugin:
  1. Parse/evaluate it as an ES module in QuickJS.
  2. Probe exported metadata functions (`Name`, `VendorId`, `ProductId`, `DeviceType`, `Type`, `Size`, `DefaultPosition`, `DefaultScale`, `LedNames`, `LedPositions`, `SubdeviceController`, `ConflictingProcesses`, `ControllableParameters`, `ImageUrl`). Normalize `VendorId()` / `ProductId()` whether returned as a number or array of numbers.
  3. Inject every `ControllableParameters()` entry's `property` name onto `globalThis` (since SignalRGB plugins reference `LightingMode`, `forcedColor`, `shutdownColor`, `RGBconfig0`, etc. as bare globals via `/* global ... */` comments). When a parameter changes, update `globalThis[prop]` and invoke `on<Property>Changed()` if exported.
  4. Provide a complete `device` object on `globalThis` bridging HID I/O, color sampling, channels, subdevices, and safe no-op stubs for fan/temperature APIs (`fanControlDisabled() => true`).
- **Rationale:** Matches observed behavior across all 480 local SignalRGB plugins (8,303 `device.*` calls, `/* global */` parameter bindings).
- **Alternatives considered:** Rewriting plugin JS source via regex/AST transforms before execution — brittle and unnecessary when `globalThis` bindings work natively in QuickJS.

### 3. Per-Device Worker Threads for HID I/O & Fault Isolation
- **Decision:** Run the 2D canvas render loop on a single lightweight scheduler thread that publishes an immutable `Arc<CanvasFrame>` (`320x200x3` = 192 KB) at the target FPS. Each matched USB HID device runs on its own lightweight OS worker thread holding its QuickJS context and `hidapi::HidDevice` handle, reading the latest `Arc<CanvasFrame>` snapshot on each tick.
- **Rationale:** Many SignalRGB plugins call `device.pause(10)` or perform blocking `device.read()` calls with timeouts; running devices on isolated threads prevents a slow mouse or stalled USB hub from dropping FPS across keyboards, RAM, or fans. `rquickjs::Context` is `!Send` anyway, so one thread per device fits QuickJS's threading model naturally with zero mutex contention inside JS.
- **Alternatives considered:** Single-threaded cooperative loop over all devices — one `device.pause(50)` call would cap the entire PC to <20 FPS.

### 4. Fast CPU RGBA/RGB Canvas Buffer for Change 1 (`EffectRenderer` Trait)
- **Decision:** Render the `320x200` spatial canvas on the CPU into a flat RGB buffer (`192 KB` — fits entirely in L2 cache!) behind an `EffectRenderer` trait.
- **Rationale:** Computing 64,000 pixels in Rust SIMD/release mode takes < 0.3 ms per frame (< 1% of a single core at 30 FPS), uses near-zero RAM, avoids GPU context allocation in the headless daemon, and requires zero GPU-to-CPU readback when plugins call `device.color(x, y)`. The `EffectRenderer` trait cleanly accommodates `wgpu` WGSL shaders and DXGI Desktop Duplication in Change 4.
- **Alternatives considered:** Creating a `wgpu` GPU device inside `rrgb-daemon` in Change 1 — adds ~20–40 MB driver overhead in the background daemon even for simple Rainbow/Solid effects.

### 5. Split Daemon + Native `egui`/`eframe` UI over Windows Named Pipes
- **Decision:** Ship two cooperating binaries (`rrgb-daemon.exe` and `rrgb-ui.exe`) communicating over `\\.\pipe\rrgb` using length-prefixed JSON messages (over `tokio::net::windows::named_pipe`). Use `eframe`/`egui` for `rrgb-ui.exe` and `tray-icon` + hidden Win32 message window (`windows-sys`) in `rrgb-daemon.exe` for tray events and `WM_POWERBROADCAST` suspend/resume notifications.
- **Rationale:** When the user closes `rrgb-ui.exe`, the OS reclaims 100% of GUI/OpenGL/DirectX window memory (~25–35 MB), leaving only the ~10–20 MB daemon running in the tray. `egui` makes the interactive 2D layout canvas (pan/drag/scale/rotate + live texture preview) and dynamic `ControllableParameters` inspector straightforward to build cleanly in pure Rust.
- **Alternatives considered:**
  - *Single process with hidden window:* GPU/UI memory stays resident even when minimized to tray.
  - *Tauri / WebView2:* Pulls in Edge/Chromium WebView2 (~80–150 MB RAM), contradicting the core motivation.

### 6. Configuration & Plugin Directory Sourcing
- **Decision:** Store config in `%APPDATA%\RRGB\config.toml`. Support an ordered list of plugin directories and component directories, plus an explicit user-triggered "Detect local SignalRGB folders" helper that inspects `%LOCALAPPDATA%\VortxEngine\app-*\Signal-x64\{Plugins,Components}` (picking the newest version) and `%USERPROFILE%\Documents\WhirlwindFX\{Plugins,Components}`. Ship 1–2 minimal MIT-licensed sample/mock HID plugins in `plugins/` for automated tests and smoke verification.
- **Rationale:** Respects licensing boundaries (no third-party proprietary files in git) while giving SignalRGB users instant one-click migration on their own PC.

## Risks / Trade-offs

- **[Risk] QuickJS / SignalRGB host API edge cases across 480 diverse plugins** → Mitigation: Implement the top ~35 most-used `device.*` methods verified by static scan across all 480 plugins, add a plugin compatibility test harness that parses and smoke-checks plugins in isolation, and log any missing method calls with exact plugin + method names so gaps can be filled quickly.
- **[Risk] Conflicting RGB software (e.g., SignalRGB itself, Armoury Crate, iCUE, G Hub) holding exclusive HID access** → Mitigation: Surface `ConflictingProcesses()` warnings in the UI and report clear HID open-failure diagnostics per device rather than silently failing.
- **[Risk] Runaway plugin JS loop (`while (true) {}`) hanging a worker thread** → Mitigation: Install a QuickJS interrupt handler with a per-call timeout (e.g., 500 ms for `Render`, 5 s for `Initialize`) that terminates and quarantines a misbehaving plugin instance cleanly.
- **[Risk] USB hot-plug polling overhead or missed unplugs** → Mitigation: Poll USB HID enumeration every ~2 seconds (or react to `WM_DEVICECHANGE` with debounce) on the supervisor task, diffing by HID device path so unchanged devices are never touched.
- **[Risk] `rquickjs` C compilation on Windows MSVC** → Mitigation: Verify `rquickjs` with `bindgen`/prebuilt features compiles cleanly on `x86_64-pc-windows-msvc` as Task 1 before building higher layers.
