# Graph Report - RRGB  (2026-12-29)

## Corpus Check
- 60 files · ~27,888 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 5 file(s) not represented in the graph (top: (none) 5)

## Summary
- 808 nodes · 1658 edges · 53 communities (42 shown, 11 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 21 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `098a56ff`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- ParamValue
- hid.rs
- Rgb
- DeviceRuntimeContext
- tray.rs
- ADDED Requirements
- config.yaml
- Decisions
- DaemonSupervisor
- ADDED Requirements
- ipc_server.rs
- AppConfig
- supervisor.rs
- ipc.rs
- ADDED Requirements
- nvapi.rs
- IpcRequest
- ADDED Requirements
- ActiveTab
- devices.rs
- WorkerCommand
- layout.rs
- RrgbApp
- rrgb-daemon/src/main.rs
- client.rs
- model.rs
- DaemonClient
- Tasks
- RRGB
- settings.rs
- rrgb-core
- AGENTS.md
- nzxt.rs
- HidConnection
- curve.rs
- src/cooling.rs
- HidEndpointInfo
- CorsairCommanderCoreDriver
- asus_aura.rs
- Design
- corsair_commander_core.rs
- NvApiBackend
- RealHidConnection
- ADDED Requirements
- config.rs
- ADDED Requirements
- Tasks
- views/effects.rs
- SensorKind
- FanControlMode
- GpuEntry

## God Nodes (most connected - your core abstractions)
1. `DeviceRuntimeContext` - 62 edges
2. `HidEndpointInfo` - 50 edges
3. `Rgb` - 37 edges
4. `IpcRequest` - 36 edges
5. `HidConnection` - 36 edges
6. `CanvasFrame` - 35 edges
7. `DaemonSupervisor` - 34 edges
8. `DeviceSnapshot` - 29 edges
9. `DaemonStateSnapshot` - 25 edges
10. `HardwareDriver` - 25 edges

## Surprising Connections (you probably didn't know these)
- `driver_info()` --references--> `BuiltInDriverInfo`  [EXTRACTED]
  crates/rrgb-drivers/src/vendors/wled.rs → crates/rrgb-core/src/model.rs
- `create()` --calls--> `standard_rgb_parameters()`  [INFERRED]
  crates/rrgb-drivers/src/vendors/wled.rs → crates/rrgb-drivers/src/driver.rs
- `aggregate_temperature()` --references--> `FanCurveConfig`  [EXTRACTED]
  crates/rrgb-cooling/src/curve.rs → crates/rrgb-core/src/cooling.rs
- `FrameBroadcast` --references--> `CanvasFrame`  [EXTRACTED]
  crates/rrgb-daemon/src/supervisor.rs → crates/rrgb-core/src/canvas.rs
- `IpcRequest` --references--> `WledHostConfig`  [EXTRACTED]
  crates/rrgb-core/src/ipc.rs → crates/rrgb-core/src/config.rs

## Import Cycles
- 2-file cycle: `crates/rrgb-cooling/src/curve.rs -> crates/rrgb-cooling/src/lib.rs -> crates/rrgb-cooling/src/curve.rs`
- 2-file cycle: `crates/rrgb-cooling/src/lib.rs -> crates/rrgb-cooling/src/nvapi.rs -> crates/rrgb-cooling/src/lib.rs`
- 2-file cycle: `crates/rrgb-core/src/cooling.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/cooling.rs`
- 2-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/canvas.rs`
- 2-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs`
- 2-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/presets.rs -> crates/rrgb-core/src/lib.rs`
- 2-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs`
- 2-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 2-file cycle: `crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/cooling.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/cooling.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/cooling.rs`
- 3-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs`
- 3-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/presets.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs`
- 3-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 3-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/canvas.rs`
- 3-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs`

## Communities (53 total, 11 thin omitted)

### Community 0 - "ParamValue"
Cohesion: 0.33
Nodes (4): ParamValue, Bool, Number, String

### Community 1 - "hid.rs"
Cohesion: 0.13
Nodes (6): HidTransport, MockHidConnection, MockHidTraffic, MockHidTransport, parse_windows_collection(), RealHidTransport

### Community 2 - "Rgb"
Cohesion: 0.11
Nodes (19): CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame, downscale_rgb_produces_expected_length(), spatial_projection_handles_translation_scale_and_rotation(), breathing_reaches_peak_at_half_cycle(), BuiltInEffectRenderer, EffectConfig (+11 more)

### Community 3 - "DeviceRuntimeContext"
Cohesion: 0.06
Nodes (18): WledHostConfig, DeviceSnapshot, DeviceStatus, Error, Paused, Running, SubdeviceInfo, DeviceRuntimeContext (+10 more)

### Community 4 - "tray.rs"
Cohesion: 0.07
Nodes (5): generate_tray_icon(), launch_ui_binary(), POWER_SUPERVISOR, power_wnd_proc(), run_tray_and_power_loop()

### Community 5 - "ADDED Requirements"
Cohesion: 0.17
Nodes (11): ADDED Requirements, Purpose, Requirement: 2D virtual canvas and spatial LED projection, Requirement: Built-in native procedural RGB effects, Requirement: Deterministic frame pacing, Scenario: Applying global brightness and blackout, Scenario: Placing a subdevice independently, Scenario: Projecting device LEDs onto the canvas (+3 more)

### Community 6 - "config.yaml"
Cohesion: 0.09
Nodes (22): refresh-graphify, guidance, guidance, context, lifecycle, actions, triggers, operations (+14 more)

### Community 7 - "Decisions"
Cohesion: 0.10
Nodes (19): 1. Embedded QuickJS (`rquickjs`) for SignalRGB `.js` Plugin Compatibility, 2. SignalRGB Plugin Shim & Global Parameter Binding Strategy, 3. Per-Device Worker Threads for HID I/O & Fault Isolation, 4. Fast CPU RGBA/RGB Canvas Buffer for Change 1 (`EffectRenderer` Trait), 5. Split Daemon + Native `egui`/`eframe` UI over Windows Named Pipes, 6. Configuration & Plugin Directory Sourcing, Architecture & Crate Graph, Context (+11 more)

### Community 8 - "DaemonSupervisor"
Cohesion: 0.23
Nodes (4): supervisor_matches_builtin_asus_aura_and_streams_rgb(), Shutdown, current_process_rss_bytes(), running_process_names()

### Community 9 - "ADDED Requirements"
Cohesion: 0.10
Nodes (19): ADDED Requirements, Purpose, Requirement: Plugin and component discovery, Requirement: Plugin lifecycle, fault isolation, and controllable parameters, Requirement: SignalRGB-compatible `device.*` host API, Requirement: USB HID device enumeration and endpoint matching, Scenario: Channels, subdevices, and dynamic device layout, Scenario: Compatibility stubs for fan and sensor APIs (+11 more)

### Community 10 - "ipc_server.rs"
Cohesion: 0.14
Nodes (9): IpcResponse, Error, Ok, Pong, PreviewFrame, State, handle_client(), send_req() (+1 more)

### Community 11 - "AppConfig"
Cohesion: 0.23
Nodes (7): AppConfig, config_round_trips_toml(), ConfigError, Io, TomlDe, TomlSer, default_fan_curves()

### Community 12 - "supervisor.rs"
Cohesion: 0.12
Nodes (6): is_pawnio_installed(), CoolingSnapshot, DaemonSupervisor, DeviceWorkerHandle, FrameBroadcast, CoolingTelemetry

### Community 14 - "ipc.rs"
Cohesion: 0.21
Nodes (9): encode_frame(), ipc_framing_round_trips_requests_and_responses(), IpcError, FrameTooLarge, Io, Json, MAX_IPC_FRAME_BYTES, read_frame_sync() (+1 more)

### Community 15 - "ADDED Requirements"
Cohesion: 0.13
Nodes (14): ADDED Requirements, Purpose, Requirement: Background daemon ownership and single-instance operation, Requirement: Local Windows Named Pipe IPC protocol, Requirement: Persistent configuration and Windows tray integration, Requirement: Windows power and session awareness, Scenario: Launching a second daemon instance, Scenario: Persisting and restoring state across restarts (+6 more)

### Community 16 - "nvapi.rs"
Cohesion: 0.08
Nodes (24): EnumPhysicalGpusFn, GetFullNameFn, ID_ENUM_PHYSICAL_GPUS, ID_GPU_CLIENT_FAN_COOLERS_GET_CONTROL, ID_GPU_CLIENT_FAN_COOLERS_GET_STATUS, ID_GPU_CLIENT_FAN_COOLERS_SET_CONTROL, ID_GPU_GET_FULL_NAME, ID_GPU_GET_TACH_READING (+16 more)

### Community 17 - "IpcRequest"
Cohesion: 0.12
Nodes (17): IpcRequest, DeleteFanCurve, GetPreviewFrame, GetState, Ping, RescanDevices, SetBrightness, SetChannelComponents (+9 more)

### Community 18 - "ADDED Requirements"
Cohesion: 0.14
Nodes (13): ADDED Requirements, Purpose, Requirement: Decoupled native UI lifecycle, Requirement: Device inspector and dynamic parameter editor, Requirement: Effects panel and plugin directory settings, Requirement: Interactive 2D layout canvas editor, Scenario: Closing the UI window, Scenario: Detecting an existing local SignalRGB plugin directory (+5 more)

### Community 19 - "ActiveTab"
Cohesion: 0.33
Nodes (6): ActiveTab, Cooling, Devices, Effects, Layout, Settings

### Community 21 - "WorkerCommand"
Cohesion: 0.29
Nodes (7): WorkerCommand, Resume, SetChannelComponents, SetFanDuty, SetParam, SetPlacement, Suspend

### Community 22 - "layout.rs"
Cohesion: 0.17
Nodes (7): LayoutPlacement, CoolingViewState, show(), temp_color(), CanvasItem, item_screen_rect(), show()

### Community 23 - "RrgbApp"
Cohesion: 0.16
Nodes (3): main(), RrgbApp, LayoutViewState

### Community 24 - "rrgb-daemon/src/main.rs"
Cohesion: 0.20
Nodes (5): PIPE_NAME, ipc_named_pipe_round_trips_commands_and_preview(), run_ipc_server(), main(), SingleInstanceGuard

### Community 26 - "model.rs"
Cohesion: 0.10
Nodes (16): ChannelInfo, ColorOrder, Bgr, Brg, Gbr, Grb, Rbg, Rgb (+8 more)

### Community 28 - "Tasks"
Cohesion: 0.22
Nodes (8): 1. Workspace Scaffolding & Build Verification, 2. Core Models, 2D Spatial Canvas & Native Effects (`rrgb-core`), 3. QuickJS SignalRGB Plugin Host & HID Runtime (`rrgb-plugin-host`), 4. Background Daemon, Tray, Power Events & Named Pipe IPC (`rrgb-daemon`), 5. Native Desktop UI (`rrgb-ui`), 6. End-to-End Integration, Memory Budget & Documentation, Tasks, Workflow follow-up

### Community 29 - "RRGB"
Cohesion: 0.29
Nodes (6): Architecture, Building & Running, License, Roadmap, RRGB, Workspace Crates

### Community 30 - "settings.rs"
Cohesion: 0.60
Nodes (4): DaemonStateSnapshot, current_ui_rss_bytes(), SettingsViewState, show()

### Community 31 - "rrgb-core"
Cohesion: 0.60
Nodes (5): rrgb-cooling, rrgb-core, rrgb-daemon, rrgb-drivers, rrgb-ui

### Community 34 - "nzxt.rs"
Cohesion: 0.10
Nodes (19): BuiltInDriverInfo, driver_info(), driver_info(), driver_info(), PACKET_SIZE, PRODUCT_IDS, VENDOR_ID, driver_info() (+11 more)

### Community 35 - "HidConnection"
Cohesion: 0.17
Nodes (13): ControllableParameter, MatchedDriver, standard_rgb_parameters(), HidConnection, create(), create(), create(), create() (+5 more)

### Community 36 - "curve.rs"
Cohesion: 0.20
Nodes (7): aggregate_temperature(), FanCurveEngine, mixed_sensors_hysteresis_and_smoothing_behave_predictably(), temp_sensor(), NvApiTelemetry, FanChannelSnapshot, SensorReading

### Community 37 - "src/cooling.rs"
Cohesion: 0.16
Nodes (6): CurvePoint, fan_curve_interpolates_and_clamps(), FanCurveConfig, SensorAggregation, Average, Max

### Community 38 - "HidEndpointInfo"
Cohesion: 0.29
Nodes (10): DriverRegistry, HidEndpointInfo, asus_aura_initializes_and_streams_direct_rgb(), matches(), matches(), matches(), matches(), matches() (+2 more)

### Community 40 - "asus_aura.rs"
Cohesion: 0.15
Nodes (10): ChannelSpec, MAX_LOGS, CMD_CONFIG, CMD_DIRECT, CMD_FIRMWARE, CMD_PREFIX, CMD_SET_MODE, PACKET_SIZE (+2 more)

### Community 41 - "Design"
Cohesion: 0.14
Nodes (12): Context, Crate Graph (Strictly Acyclic), Decisions, Design, Goals / Non-Goals, Capabilities, Impact, Modified Capabilities (+4 more)

### Community 42 - "corsair_commander_core.rs"
Cohesion: 0.15
Nodes (11): CMD_HEADER, EP_FAN_DUTY, EP_FAN_SPEEDS, EP_LED_DATA, EP_TEMPS, FAN_CHANNELS, HANDLE_COOLING, HANDLE_RGB (+3 more)

### Community 43 - "NvApiBackend"
Cohesion: 0.20
Nodes (6): FanCoolersControlFn, FanCoolersStatusFn, GetTachReadingFn, GetThermalSettingsFn, nvapi_polls_safely_on_current_machine(), NvApiBackend

### Community 45 - "ADDED Requirements"
Cohesion: 0.20
Nodes (9): ADDED Requirements, Purpose, Requirement: Hardware sensor and fan channel discovery, Requirement: Multi-point fan curves, mixed sources, hysteresis, and smoothing, Requirement: Safety failsafe on daemon shutdown, Scenario: Daemon exits while manual curves are active, Scenario: Evaluating a custom fan curve with mixed sensors, Scenario: Reading live GPU and USB controller telemetry (+1 more)

### Community 47 - "ADDED Requirements"
Cohesion: 0.22
Nodes (8): ADDED Requirements, Purpose, Requirement: Built-in LED component presets, Requirement: Built-in standalone device-family drivers, Scenario: Assigning built-in fans or strips to an ARGB channel, Scenario: Auto-detecting ASUS Aura and Corsair Commander Core hardware, Scenario: Broad major-vendor USB HID and WLED support, Spec Delta

### Community 48 - "Tasks"
Cohesion: 0.29
Nodes (6): 1. License & Core Domain Extensions (`rrgb-core`), 2. Native Rust Device-Family Drivers (`rrgb-drivers`), 3. Hardware Sensors & Fan Curve Engine (`rrgb-cooling`), 4. Daemon & UI Integration (`rrgb-daemon`, `rrgb-ui`), 5. Verification & Documentation, Tasks

### Community 50 - "SensorKind"
Cohesion: 0.40
Nodes (5): SensorKind, DutyPercent, FanRpm, LoadPercent, Temperature

### Community 51 - "FanControlMode"
Cohesion: 0.50
Nodes (4): FanControlMode, Auto, Curve, Fixed

## Knowledge Gaps
- **63 isolated node(s):** `Io`, `TomlDe`, `TomlSer`, `Temperature`, `FanRpm` (+58 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 337 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **11 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `DeviceRuntimeContext` connect `DeviceRuntimeContext` to `ParamValue`, `hid.rs`, `supervisor.rs`, `layout.rs`, `model.rs`, `nzxt.rs`, `HidConnection`, `HidEndpointInfo`, `CorsairCommanderCoreDriver`, `asus_aura.rs`, `corsair_commander_core.rs`?**
  _High betweenness centrality (0.069) - this node is a cross-community bridge._
- **What connects `Io`, `TomlDe`, `TomlSer` to the rest of the system?**
  _63 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `hid.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.13 - nodes in this community are weakly interconnected._
- **Why does `IpcRequest` connect `IpcRequest` to `ParamValue`, `Rgb`, `DeviceRuntimeContext`, `DaemonSupervisor`, `ipc_server.rs`, `supervisor.rs`, `ipc.rs`, `devices.rs`, `layout.rs`, `RrgbApp`, `client.rs`, `DaemonClient`, `settings.rs`, `src/cooling.rs`, `views/effects.rs`, `FanControlMode`?**
  _High betweenness centrality (0.063) - this node is a cross-community bridge._
- **Should `Rgb` be split into smaller, more focused modules?**
  _Cohesion score 0.11025641025641025 - nodes in this community are weakly interconnected._
- **Why does `DaemonSupervisor` connect `supervisor.rs` to `hid.rs`, `tray.rs`, `DaemonSupervisor`, `ipc_server.rs`, `AppConfig`, `rrgb-daemon/src/main.rs`?**
  _High betweenness centrality (0.062) - this node is a cross-community bridge._
- **Should `DeviceRuntimeContext` be split into smaller, more focused modules?**
  _Cohesion score 0.05745814307458143 - nodes in this community are weakly interconnected._