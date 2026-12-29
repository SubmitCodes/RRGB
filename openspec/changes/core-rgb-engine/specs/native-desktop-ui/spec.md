# Spec Delta

## Purpose

Defines the native Rust desktop UI client for inspecting and configuring RGB devices, arranging the 2D spatial lighting canvas, selecting effects, and managing plugin sources with minimal memory usage.

## ADDED Requirements

### Requirement: Decoupled native UI lifecycle
The desktop UI SHALL render natively without an embedded browser or WebView engine, connect to the running daemon over Named Pipe IPC (launching the daemon automatically if not running), and exit cleanly when its window is closed so UI memory drops to zero.

#### Scenario: Launching UI when daemon is stopped
- **WHEN** the user launches the desktop UI and no daemon is listening on `\\.\pipe\rrgb`
- **THEN** the UI starts the daemon in the background, waits for the IPC pipe to become ready, and populates the interface with live daemon state

#### Scenario: Closing the UI window
- **WHEN** the user closes the UI window
- **THEN** the UI disconnects from IPC and terminates its process while lighting continues running via the tray daemon

### Requirement: Device inspector and dynamic parameter editor
The UI SHALL display all detected devices and plugin load diagnostics, allow assigning `Components/*.json` items to lighting controller channels, and dynamically render controls for each device's `ControllableParameters()`.

#### Scenario: Editing device parameters
- **WHEN** the user selects a detected device and changes a color, combobox, number/slider, or boolean parameter declared in `ControllableParameters()`
- **THEN** the UI sends the parameter update over IPC and reflects the persisted value immediately

#### Scenario: Viewing plugin errors and conflicting processes
- **WHEN** a plugin fails to initialize or declares conflicting running Windows processes
- **THEN** the UI surfaces a clear per-device status badge and diagnostic message

### Requirement: Interactive 2D layout canvas editor
The UI SHALL display a live preview of the 2D spatial canvas with interactive overlays for every active device and subdevice so the user can drag to reposition, resize/scale, rotate, or toggle visibility.

#### Scenario: Dragging a device on the layout canvas
- **WHEN** the user drags a device or subdevice box across the 2D canvas preview
- **THEN** the UI sends updated coordinates to the daemon and the physical device's LED colors shift in real time to match its new canvas location

### Requirement: Effects panel and plugin directory settings
The UI SHALL provide views to select and customize built-in effects, adjust global brightness and target FPS, configure plugin and component directories (including one-click detection of a local SignalRGB install directory if present), and inspect live daemon FPS and RAM usage.

#### Scenario: Detecting an existing local SignalRGB plugin directory
- **WHEN** the user clicks "Detect local SignalRGB plugins" in Settings and a local VortxEngine/SignalRGB installation exists on the machine
- **THEN** the UI populates the detected `Plugins` and `Components` paths, saves them to the daemon, and triggers a plugin reload
