# Proposal

## Why

SignalRGB supports hundreds of RGB peripherals and controllers, but its desktop app bundles two browser engines (QtWebEngine/Chromium and Ultralight/WebKit) alongside Qt6, consuming 500 MB–1.5 GB+ of RAM just to drive lighting and fan curves. RRGB aims to deliver SignalRGB-class device compatibility and tooling on Windows in native Rust at a fraction of the memory footprint (target ~15–45 MB active, < 20 MB headless in tray).

This first change establishes RRGB's core foundation: a split background daemon and closeable native Rust UI, a lightweight embedded QuickJS plugin host capable of running SignalRGB-compatible `.js` USB HID plugins and `Components/*.json` definitions, a 2D spatial lighting canvas, and built-in native Rust effects.

## What Changes

- Introduce the RRGB Rust Cargo workspace (`rrgb-core`, `rrgb-plugin-host`, `rrgb-daemon`, `rrgb-ui`) targeting Windows (`x86_64-pc-windows-msvc`).
- Add a SignalRGB-compatible QuickJS plugin runtime (`rrgb-plugin-host`) that discovers user-configured or local `.js` device plugins and `Components/*.json` definitions, enumerates USB HID endpoints via `hidapi`, evaluates plugin `Validate(endpoint)` hooks, and runs `Initialize()`, `Render()`, and `Shutdown(SystemSuspending)` against a Rust-implemented `device.*` host API (with safe no-op stubs for fan/temperature APIs reserved for Change 2).
- Add a 2D spatial lighting canvas and native Rust effect engine (`rrgb-core`) supporting device/subdevice placement (position, scale, rotation), per-LED color sampling, global brightness, configurable frame rate, and starter native effects (Solid Color, Rainbow Wave, Gradient, Breathing).
- Add a Windows background daemon (`rrgb-daemon`) with a system tray icon, persistent TOML/JSON configuration, graceful shutdown/suspend lighting behavior, and a Windows Named Pipe IPC server (`\\.\pipe\rrgb`).
- Add a native `egui`/`eframe` desktop UI (`rrgb-ui`) with zero embedded browser/WebView that connects to `rrgb-daemon` over Named Pipes to manage plugin paths, inspect detected devices, adjust plugin `ControllableParameters`, arrange devices on an interactive 2D layout canvas, and configure active effects.

## Capabilities

### New Capabilities
- `plugin-runtime`: Discovery, loading, HID endpoint matching, lifecycle execution, `Components/*.json` support, and `device.*` host API compatibility for SignalRGB-format `.js` device plugins via embedded QuickJS.
- `spatial-canvas`: 2D virtual coordinate canvas, device/subdevice LED projection, brightness/FPS pacing, and native Rust procedural RGB effect rendering.
- `daemon-ipc`: Windows background engine owning the render loop, device I/O, persistent state, system tray lifecycle, and local Named Pipe IPC for decoupled UI clients.
- `native-desktop-ui`: Native Rust desktop interface for device inspection, plugin parameter editing, interactive 2D canvas layout editing, effect selection, and plugin source configuration.

### Modified Capabilities
<!-- None — greenfield repository with no existing specs. -->

## Impact

- **Greenfield repository**: No `graphify-out/graph.json` or existing Rust source exists yet; this change creates the initial workspace layout and establishes the architectural hubs (`rrgb-core` shared types/canvas, `rrgb-plugin-host` QuickJS + HID bridge, `rrgb-daemon` runtime hub, `rrgb-ui` client).
- **Dependencies**: Rust toolchain (`rustc` 1.100+), `rquickjs` (embedded QuickJS), `hidapi` (Windows USB HID), `tokio` (async daemon + Windows Named Pipes), `eframe`/`egui` (native UI), `tray-icon` (Windows system tray), `serde`/`toml`/`serde_json` (config and IPC).
- **External assets**: RRGB will **not** commit or bundle SignalRGB's proprietary plugin files in git; users can point RRGB at any local plugin/component folders (including an existing local SignalRGB installation or open-source community plugins) alongside minimal open-source built-in test plugins.
- **Planned follow-up changes**: Hardware sensors & fan control via PawnIO/SuperIO/NVAPI + USB fan plugin bridge (Change 2), SMBus/Serial/Network plugins (Change 3), DXGI Screen Ambience / WASAPI Audio / WGSL shaders (Change 4), and Monitoring/Profiles/Macros/LCDs/Conflict detection (Change 5).
