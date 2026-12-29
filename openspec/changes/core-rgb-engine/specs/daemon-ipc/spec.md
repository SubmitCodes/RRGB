# Spec Delta

## Purpose

Defines the Windows background daemon lifecycle, persistent configuration, system tray control, power-event handling, and the local Windows Named Pipe IPC protocol that decouples the UI from lighting execution.

## ADDED Requirements

### Requirement: Background daemon ownership and single-instance operation
The daemon SHALL run independently of the desktop UI, own all hardware handles, plugin sessions, and the lighting render loop, and prevent duplicate daemon instances from racing for the same USB HID devices.

#### Scenario: UI exits while daemon continues running
- **WHEN** the user closes the desktop UI window
- **THEN** the UI process exits completely while the daemon continues rendering effects and driving connected RGB devices without interruption

#### Scenario: Launching a second daemon instance
- **WHEN** a second instance of the daemon starts while one is already running
- **THEN** the new instance detects the existing daemon and exits cleanly without opening or disrupting HID handles

### Requirement: Local Windows Named Pipe IPC protocol
The daemon SHALL expose a local Windows Named Pipe endpoint (`\\.\pipe\rrgb`) accepting framed JSON requests and returning structured responses plus optional live preview/state updates.

#### Scenario: Querying and mutating state over IPC
- **WHEN** a client connects to `\\.\pipe\rrgb` and sends requests to list devices, inspect plugin parameters, update a parameter, move a canvas item, switch effects, attach a channel component, reload plugins, or change global settings
- **THEN** the daemon applies the mutation atomically, persists updated configuration, and returns an acknowledgement or structured error

#### Scenario: Streaming low-bandwidth canvas preview frames
- **WHEN** the UI subscribes to live preview updates over IPC
- **THEN** the daemon streams downscaled canvas preview frames and device status deltas while subscribed, and stops streaming immediately when the client disconnects

### Requirement: Persistent configuration and Windows tray integration
The daemon SHALL persist user settings (plugin directories, active effect and parameters, layout placements, per-device parameter overrides, channel components, and brightness/FPS) to disk and provide a Windows system tray icon with quick controls.

#### Scenario: Persisting and restoring state across restarts
- **WHEN** the user changes layout positions, active effect, brightness, or device parameters and later restarts the daemon
- **THEN** the daemon restores the saved configuration automatically on startup

#### Scenario: System tray quick actions
- **WHEN** the user interacts with the Windows system tray icon
- **THEN** the tray menu provides actions to open the UI, pause/resume lighting, reload plugins, and cleanly quit the daemon

### Requirement: Windows power and session awareness
The daemon SHALL listen for Windows power suspend/resume events so lighting responds cleanly to system sleep.

#### Scenario: System enters sleep and resumes
- **WHEN** Windows notifies the daemon of system suspend
- **THEN** the daemon invokes `Shutdown(true)` on active plugins and pauses rendering, and upon resume re-initializes active devices and resumes the active effect
