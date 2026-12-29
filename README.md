# RRGB

An ultra-lightweight, native Rust RGB & hardware controller for Windows designed to run **SignalRGB-compatible `.js` device plugins** and `Components/*.json` definitions without bundling Chromium, WebKit, or Qt.

## Measured Footprint (Windows x64 Release)

| Process | Binary Size | Working Set (RSS) |
| --- | --- | --- |
| `rrgb-daemon.exe` (background engine + tray) | 3.11 MB | **~15.3 MB** |
| `rrgb-ui.exe` (native `egui` window) | 4.40 MB | Drops to **0 MB** on window close |

When the UI window is closed, `rrgb-ui.exe` exits completely (releasing all GPU/OpenGL driver working set) while `rrgb-daemon.exe` continues rendering effects and driving USB HID devices from the Windows system tray at ~15 MB RAM.

## Architecture

```
+-------------------------------------------------------------------+
|  rrgb-ui.exe (Native egui/eframe client — closes to 0 MB RAM)     |
+-------------------------------+-----------------------------------+
                                |  Windows Named Pipe (\\.\pipe\rrgb)
                                v
+-------------------------------------------------------------------+
|  rrgb-daemon.exe (Background engine + Windows tray + power hooks) |
|  - 320x200 2D spatial canvas & native Rust effects (10-60 FPS)    |
|  - Isolated per-device worker threads with USB HID hot-plug       |
|  - Embedded QuickJS (rquickjs) SignalRGB plugin host (~1-2 MB)    |
|  - Native Windows USB HID (hidapi windows-native)                 |
+-------------------------------------------------------------------+
```

### Workspace Crates
- `crates/rrgb-core` — Shared domain models, `320x200` 2D spatial canvas & LED projection, built-in native effects (`Solid`, `RainbowWave`, `LinearGradient`, `Breathing`), persistent TOML config (`%APPDATA%\RRGB\config.toml`), and length-prefixed JSON Named Pipe IPC protocol.
- `crates/rrgb-plugin-host` — Embedded QuickJS (`rquickjs`) runtime implementing SignalRGB's `device.*` host API, `@SignalRGB/*` built-in ES module shims, `Components/*.json` loader, `Validate(endpoint)` matching, and Windows `hidapi` / mock HID transports.
- `crates/rrgb-daemon` — Single-instance Windows background daemon, deterministic render loop, per-device fault-isolated workers, system tray menu, and `WM_POWERBROADCAST` suspend/resume handling.
- `crates/rrgb-ui` — Native `egui` desktop interface with Devices inspector (dynamic `ControllableParameters` + ARGB channel component assignment), interactive 2D Layout Canvas, Effects editor, and Settings/Diagnostics.

## Building & Running

Requires Rust (`x86_64-pc-windows-msvc`):

```powershell
# Run full test suite
cargo test --workspace

# Build optimized release binaries
cargo build --workspace --release

# Launch UI (automatically starts rrgb-daemon.exe if not already running)
.\target\release\rrgb-ui.exe
```

You can also run the daemon standalone in the tray or headless:

```powershell
.\target\release\rrgb-daemon.exe
# or without tray icon:
.\target\release\rrgb-daemon.exe --headless
```

## Loading SignalRGB-Compatible Plugins & Components

RRGB does **not** bundle proprietary third-party plugins in this repository. Two MIT sample plugins and a sample component live in `plugins/samples/` for testing.

To use your own or locally installed SignalRGB plugins & components:
1. Open **Settings** in `rrgb-ui.exe`.
2. Click **Detect Local SignalRGB Folders** (or manually add any `.js` plugin / `.json` component directories).
3. Click **Reload Plugins Now**.

You can also test scanning any plugin directory from the CLI:

```powershell
cargo run -p rrgb-plugin-host --example scan_smoke -- "<path-to-plugins>" "<path-to-components>"
```

## Roadmap

- **Change 1 (`core-rgb-engine`) — Complete:** Rust workspace, QuickJS SignalRGB HID plugin host, `Components/*.json`, 2D spatial canvas, native effects, tray daemon + Named Pipe IPC, native `egui` UI.
- **Change 2 — Hardware Sensors & Fan Control:** PawnIO + SuperIO (Nuvoton/ITE) motherboard PWM fan headers, NVAPI/ADL GPU sensors & fans, USB fan controller plugin bridge (`createFanControl`/`getFanlevel`/`setRPM`), custom multi-point curves, hysteresis, and crash failsafe.
- **Change 3 — SMBus, Serial & Network Devices:** Full `bus.*`, `serial.*`, and `Service.*` host APIs for DDR4/DDR5 RAM, GPU I2C, motherboards, WLED, Hue, Govee, and Nanoleaf.
- **Change 4 — Advanced Effects:** DXGI Desktop Duplication Screen Ambience, WASAPI loopback Audio Visualizer (FFT), and WGSL custom shaders.
- **Change 5 — Full Toolset:** Monitoring dashboard, per-app profiles & lock-screen hooks, QuickJS macros/hotkeys, native LCD widget renderer, and expanded conflict management.

## License

MIT — see [LICENSE](LICENSE).
