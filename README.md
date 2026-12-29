# RRGB

A 100% standalone, pure native Rust RGB & fan controller for Windows — zero external plugin dependencies, zero embedded browsers (no Chromium, WebView2, WebKit, or Qt).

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
|  - Built-in native Rust RGB & USB cooling drivers (hidapi + UDP)  |
|  - NVIDIA NVAPI GPU telemetry & fan control + curve engine        |
|  - Exit/suspend safety failsafe (restores firmware/auto fan mode) |
+-------------------------------------------------------------------+
```

### Workspace Crates
- `crates/rrgb-core` — Domain models, `320x200` 2D spatial canvas & LED transform projection, built-in LED component presets (fans, strips, AIO pumps), built-in native effects (`Solid`, `RainbowWave`, `LinearGradient`, `Breathing`), fan curve & sensor types, persistent TOML config (`%APPDATA%\RRGB\config.toml`), and Named Pipe IPC framing.
- `crates/rrgb-drivers` — Standalone native Rust device-family drivers:
  - **ASUS Aura USB Motherboards & ARGB Headers** (`0x0B05`)
  - **Corsair Commander Core / Core XT** (`0x1B1C` — unified RGB + 6 PWM fans + coolant temp)
  - **Corsair Lighting Node Pro / Core / Commander Pro** (`0x1B1C`)
  - **NZXT Smart Device V2 / RGB & Fan Controller** (`0x1E71` — RGB + fans)
  - **Lian Li Uni Fan SL / AL / SL-Infinity / Strimer** (`0x0CF2`)
  - **Razer Chroma Peripherals** (`0x1532`)
  - **Logitech Lightsync HID++ Peripherals** (`0x046D`)
  - **WLED Network Strips** (UDP DRGB)
- `crates/rrgb-cooling` — Dynamic `nvapi64.dll` NVIDIA GPU temperature & fan controller, PawnIO availability check, and multi-point `FanCurveEngine` (`Max`/`Average` mixed sensors, hysteresis, ramp up/down smoothing, Auto failsafe).
- `crates/rrgb-daemon` — Single-instance Windows tray daemon, deterministic render loop, 1 Hz cooling/fan supervisor, USB hot-plug polling, suspend/resume handling, and `\\.\pipe\rrgb` Named Pipe IPC server.
- `crates/rrgb-ui` — Native `egui` desktop UI with **Devices**, **Layout Canvas**, **Effects**, **Cooling & Fans**, and **Settings** tabs.

## Building & Running

Requires Rust (`x86_64-pc-windows-msvc`):

```powershell
# Run full test suite
cargo test --workspace

# Build optimized release binaries
cargo build --workspace --release

# Launch UI (automatically starts rrgb-daemon.exe in the system tray)
.\target\release\rrgb-ui.exe
```

## Roadmap

- **Phase 1 (Complete):** 100% standalone pure Rust core, Wave 1 native USB HID & WLED drivers, NVIDIA NVAPI GPU temps/fans, Corsair Commander Core & NZXT USB fan control, interactive fan curve editor, 2D spatial canvas, native effects.
- **Phase 2:** PawnIO motherboard SuperIO PWM fan headers (Nuvoton NCT679x / ITE IT86xx) & CPU package MSR temperatures, plus SMBus/I2C DDR4/DDR5 RAM & GPU RGB drivers.
- **Phase 3:** DXGI Desktop Duplication Screen Ambience, WASAPI loopback Audio Visualizer (FFT), and WGSL custom shaders.
- **Phase 4:** Expanded vendor driver families (MSI Mystic Light, Gigabyte RGB Fusion, SteelSeries, HyperX, Wooting, Keychron, Hue/Govee), per-app profiles, macros, and native AIO LCD widgets.

## License

GNU General Public License v3.0 or later (`GPL-3.0-or-later`) — see [LICENSE](LICENSE).
