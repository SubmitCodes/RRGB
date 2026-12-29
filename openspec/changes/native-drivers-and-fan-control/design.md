# Design

## Context

See [proposal.md](proposal.md). RRGB is transitioning to a 100% standalone pure Rust architecture under `GPL-3.0-or-later`, removing `rquickjs` and external plugin folder dependencies while introducing unified native RGB + Fan drivers and NVAPI cooling control.

## Goals / Non-Goals

**Goals:**
- Zero external plugin dependencies: built-in native Rust drivers and LED component presets work immediately on launch.
- Daemon idle RSS under ~15–20 MB even with active RGB rendering and cooling telemetry.
- Unified hardware ownership: a USB device like Corsair Commander Core is opened once and exposes both RGB and fan/temp control cleanly without HID contention.
- Safe fan control: firmware/auto restoration on exit and bounded duty ranges.

**Non-Goals:**
- Installing a kernel driver automatically (PawnIO detection is built in; full SuperIO/SMBus PawnIO register drivers remain a clean follow-up change once PawnIO is installed).

## Crate Graph (Strictly Acyclic)

```
             +------------+
             | rrgb-core  |  Models, Canvas, Effects, Cooling/Curve types,
             |            |  Built-in Component Presets, Config, IPC
             +-----+------+
                   |
       +-----------+-----------+
       |           |           |
       v           v           v
+-------------+ +-------------+ +-----------+
|rrgb-drivers | |rrgb-cooling | |  rrgb-ui  |
|HID + WLED   | |NVAPI + Curve| |egui client|
+------+------+ +------+------+ +-----------+
       |               |
       +-------+-------+
               v
        +-------------+
        | rrgb-daemon |
        +-------------+
```

## Decisions

1. **Unified `HardwareDriver` trait in `rrgb-drivers`:** Each device driver owns its HID handle on its worker thread and implements `render_rgb(&CanvasFrame, brightness)` plus optional `poll_cooling()` and `set_fan_duty(channel, mode)` so devices like Corsair Commander Core handle RGB, fan PWM, RPM, and liquid temperature without opening the same HID handle twice.
2. **Dynamic `nvapi64.dll` loading in `rrgb-cooling`:** Resolve `nvapi_QueryInterface` via Win32 `LoadLibraryW`/`GetProcAddress` with zero build-time CUDA/NVAPI SDK requirement, safely returning empty results on non-NVIDIA systems.
3. **Built-in `ComponentDef` presets in `rrgb-core`:** Ship a clean catalog of standard ARGB strips (10/15/30/60 LEDs), fans (8/12/16/24/34 LEDs), and AIO pumps compiled into the binary.
4. **Drop `rquickjs` & `rrgb-plugin-host`:** Eliminates C compilation overhead and ~25 MB of JS parsing heap.
