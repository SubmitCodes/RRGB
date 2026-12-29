# Proposal

## Why

RRGB should work 100% standalone out of the box without requiring SignalRGB to be installed or pointing at external plugin folders. Removing the QuickJS runtime and external `.js` plugin scanning also eliminates script startup overhead, cuts daemon memory footprint further, and allows unified native Rust drivers that control both RGB lighting and USB fan/pump channels directly.

## What Changes

- **BREAKING**: Remove `rrgb-plugin-host` (QuickJS engine), external `.js` plugin folder scanning, and SignalRGB folder detection from settings and IPC.
- Switch project license to `GPL-3.0-or-later` to enable compatible open-source hardware protocol support alongside OpenRGB and liquidctl standards.
- Introduce `crates/rrgb-drivers` with built-in native Rust device-family drivers and built-in LED component presets (generic ARGB strips, fans, pumps) so hardware works immediately with zero external files.
  - Wave 1 drivers: ASUS Aura USB HID motherboards (`0x0B05`), Corsair Commander Core / Core XT (`0x1B1C`, unified RGB + 6 PWM fans + coolant temp), Corsair Lighting Node Pro / Core / Commander Pro, NZXT Smart Device V2 / RGB & Fan Controller, Lian Li Uni Fan, Razer Chroma HID, Logitech HID++, and WLED UDP network devices.
- Introduce `crates/rrgb-cooling` providing a hardware sensor hub (NVIDIA NVAPI GPU temps/fans + USB cooling controller channels + optional PawnIO status) and a fan curve control engine (multi-point curves, mixed temp sources, hysteresis, smoothing, and crash/exit BIOS/Auto failsafe).
- Update `rrgb-daemon` and `rrgb-ui` to run built-in native drivers, expose cooling/sensor IPC commands, and add an interactive **Cooling & Fans** tab with live sensor charts and draggable fan curves.

## Capabilities

### New Capabilities
- `native-drivers`: Standalone built-in Rust RGB and USB cooling device-family drivers, HID/UDP discovery, and built-in LED component presets.
- `fan-control`: Hardware temperature/RPM monitoring (NVAPI GPU + USB fan hubs), custom multi-point fan curves, mixed sensor sources, hysteresis/smoothing, and safety failsafe on exit.

### Modified Capabilities
- `daemon-ipc`: Replace plugin directory IPC commands with native driver enumeration and cooling/fan-curve IPC requests.
- `native-desktop-ui`: Remove external plugin directory settings and add the interactive Cooling & Fan Curve Editor tab.

## Impact

- Replaces `crates/rrgb-plugin-host` with `crates/rrgb-drivers` and `crates/rrgb-cooling`.
- Drops `rquickjs` and `walkdir` dependencies, reducing binary size and daemon idle RAM.
