# Spec Delta

## Purpose

Defines standalone built-in Rust RGB and USB cooling device-family drivers, automatic hardware detection, and built-in LED component presets with zero external plugin dependencies.

## ADDED Requirements

### Requirement: Built-in standalone device-family drivers
RRGB SHALL detect and drive supported USB HID and network RGB devices using built-in native Rust drivers without requiring any external plugin folders or third-party software installations.

#### Scenario: Auto-detecting ASUS Aura and Corsair Commander Core hardware
- **WHEN** an ASUS Aura USB HID motherboard controller (`0x0B05:0x19AF` and sibling Gen1/Gen2 PIDs) or Corsair Commander Core / Core XT (`0x1B1C:0x0C1C`, `0x0C2A`, `0x0C32`) is connected
- **THEN** the driver registry matches the device automatically, initializes direct RGB control, and renders colors sampled from the 2D spatial canvas

#### Scenario: Broad major-vendor USB HID and WLED support
- **WHEN** supported devices from Corsair Node/Pro, NZXT RGB & Fan hubs, Lian Li Uni Fan, Razer Chroma, Logitech HID++, or configured WLED UDP endpoints are present
- **THEN** the corresponding built-in Rust driver manages their LEDs using the same spatial canvas and effect pipeline

### Requirement: Built-in LED component presets
RRGB SHALL include built-in LED strip, fan, and AIO component presets so ARGB header channels can be configured immediately without external JSON files.

#### Scenario: Assigning built-in fans or strips to an ARGB channel
- **WHEN** a user assigns built-in presets (such as 8/12/16/24/34-LED fans or 10/15/30/60-LED ARGB strips) to an ASUS Aura or Corsair channel
- **THEN** each assigned component appears as an independently movable subdevice on the 2D spatial canvas and drives the corresponding LEDs
