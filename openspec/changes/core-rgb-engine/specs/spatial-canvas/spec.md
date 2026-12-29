# Spec Delta

## Purpose

Defines the 2D virtual lighting canvas, device and subdevice spatial projection, brightness and frame-rate control, and built-in native procedural RGB effects.

## ADDED Requirements

### Requirement: 2D virtual canvas and spatial LED projection
The spatial canvas SHALL maintain a 2D virtual coordinate space (default `320x200` units) where each device and subdevice has a persisted position, scale, rotation, and enabled state, and SHALL project every device LED coordinate into canvas coordinates for color sampling.

#### Scenario: Projecting device LEDs onto the canvas
- **WHEN** a device with `Size() = [w, h]` and `LedPositions()` is placed at `(x, y)` with scale `s` and rotation `theta`
- **THEN** sampling `device.color(lx, ly)` maps `(lx, ly)` through the device's transform into canvas coordinates (clamped to canvas bounds) and returns the canvas RGB pixel at that location

#### Scenario: Placing a subdevice independently
- **WHEN** a lighting controller creates a subdevice or a user attaches an LED component from `Components/*.json` to a channel
- **THEN** the subdevice receives its own movable, scalable, rotatable placement on the 2D canvas independent of the parent controller

### Requirement: Built-in native procedural RGB effects
The canvas engine SHALL render built-in procedural effects natively without a browser engine, supporting at least Solid Color, Rainbow Wave, Linear Gradient, and Breathing with live parameter updates.

#### Scenario: Switching effects and tuning parameters
- **WHEN** the user selects an active effect and adjusts its parameters (such as speed, angle/direction, scale, or palette colors)
- **THEN** the canvas renders subsequent frames using the updated effect parameters immediately without restarting devices

#### Scenario: Applying global brightness and blackout
- **WHEN** the user changes global brightness (`0%` to `100%`) or pauses lighting
- **THEN** all canvas-sampled RGB outputs scale proportionally by the brightness factor (or output `#000000` when paused)

### Requirement: Deterministic frame pacing
The canvas engine SHALL advance effect time and render frames at a configurable target frame rate (default `30 FPS`, configurable between `10` and `60 FPS`) without busy-spinning CPU threads.

#### Scenario: Respecting target frame rate
- **WHEN** the target frame rate is set to `30 FPS`
- **THEN** the render loop produces frames at approximately 33.3 ms intervals and sleeps between ticks to minimize idle CPU utilization
