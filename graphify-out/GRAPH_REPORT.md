# Graph Report - RRGB  (2026-12-29)

## Corpus Check
- 62 files · ~33,241 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 5 file(s) not represented in the graph (top: (none) 5)

## Summary
- 927 nodes · 1891 edges · 57 communities (41 shown, 16 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 21 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `6b0cd760`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- driver.rs
- hid.rs
- Rgb
- DeviceSnapshot
- tray.rs
- ADDED Requirements
- config.yaml
- Decisions
- DeviceRuntimeContext
- ADDED Requirements
- ipc_server.rs
- config.rs
- DaemonSupervisor
- win_sys.rs
- ipc.rs
- ADDED Requirements
- nvapi.rs
- IpcRequest
- ADDED Requirements
- msi_gpu.rs
- DaemonStateSnapshot
- WorkerCommand
- layout.rs
- RrgbApp
- rrgb-daemon/src/main.rs
- supervisor.rs
- ColorOrder
- DaemonClient
- Tasks
- RRGB
- views/cooling.rs
- rrgb-core
- AGENTS.md
- nzxt.rs
- HidConnection
- curve.rs
- FanCurveConfig
- HardwareDriver
- CorsairCommanderCoreDriver
- asus_aura.rs
- Design
- corsair_commander_core.rs
- AsusAuraDriver
- RealHidConnection
- ADDED Requirements
- src/cooling.rs
- ADDED Requirements
- Tasks
- ActiveTab
- SensorKind
- NzxtHubDriver
- WledDriver
- LianLiDriver
- LogitechDriver
- CoolingTelemetry

## God Nodes (most connected - your core abstractions)
1. `DeviceRuntimeContext` - 68 edges
2. `HidEndpointInfo` - 49 edges
3. `IpcRequest` - 42 edges
4. `Rgb` - 42 edges
5. `CanvasFrame` - 38 edges
6. `DaemonSupervisor` - 36 edges
7. `HidConnection` - 36 edges
8. `DeviceSnapshot` - 31 edges
9. `DaemonStateSnapshot` - 29 edges
10. `HardwareDriver` - 27 edges

## Surprising Connections (you probably didn't know these)
- `discover_msi_gpus()` --calls--> `standard_rgb_parameters()`  [INFERRED]
  crates/rrgb-drivers/src/vendors/msi_gpu.rs → crates/rrgb-drivers/src/driver.rs
- `matches()` --references--> `HidEndpointInfo`  [EXTRACTED]
  crates/rrgb-drivers/src/vendors/corsair_node.rs → crates/rrgb-drivers/src/hid.rs
- `matches()` --references--> `HidEndpointInfo`  [EXTRACTED]
  crates/rrgb-drivers/src/vendors/lian_li.rs → crates/rrgb-drivers/src/hid.rs
- `matches()` --references--> `HidEndpointInfo`  [EXTRACTED]
  crates/rrgb-drivers/src/vendors/logitech.rs → crates/rrgb-drivers/src/hid.rs
- `matches()` --references--> `HidEndpointInfo`  [EXTRACTED]
  crates/rrgb-drivers/src/vendors/razer.rs → crates/rrgb-drivers/src/hid.rs

## Import Cycles
- 2-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/canvas.rs`
- 2-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs`
- 2-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/presets.rs -> crates/rrgb-core/src/lib.rs`
- 2-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs`
- 3-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/presets.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs`
- 3-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 3-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/canvas.rs`
- 4-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/config.rs`
- 4-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 4-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 4-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/config.rs`
- 4-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 4-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/effects.rs`
- 4-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 5-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`

## Communities (57 total, 16 thin omitted)

### Community 0 - "driver.rs"
Cohesion: 0.14
Nodes (11): ChannelInfo, ControllableParameter, device_snapshot_round_trips_json(), LayoutPlacement, ParamValue, Bool, Number, String (+3 more)

### Community 1 - "hid.rs"
Cohesion: 0.14
Nodes (7): HidEndpointInfo, HidTransport, MockHidConnection, MockHidTraffic, MockHidTransport, parse_windows_collection(), RealHidTransport

### Community 2 - "Rgb"
Cohesion: 0.08
Nodes (25): CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame, downscale_rgb_produces_expected_length(), spatial_projection_handles_translation_scale_and_rotation(), breathing_reaches_peak_at_half_cycle(), BuiltInEffectRenderer, EffectConfig (+17 more)

### Community 3 - "DeviceSnapshot"
Cohesion: 0.24
Nodes (5): DeviceSnapshot, DeviceStatus, Error, Paused, Running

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

### Community 9 - "ADDED Requirements"
Cohesion: 0.10
Nodes (19): ADDED Requirements, Purpose, Requirement: Plugin and component discovery, Requirement: Plugin lifecycle, fault isolation, and controllable parameters, Requirement: SignalRGB-compatible `device.*` host API, Requirement: USB HID device enumeration and endpoint matching, Scenario: Channels, subdevices, and dynamic device layout, Scenario: Compatibility stubs for fan and sensor APIs (+11 more)

### Community 10 - "ipc_server.rs"
Cohesion: 0.11
Nodes (11): IpcResponse, Error, Ok, Pong, PreviewFrame, State, handle_client(), ipc_named_pipe_round_trips_commands_and_preview() (+3 more)

### Community 11 - "config.rs"
Cohesion: 0.11
Nodes (16): AppConfig, config_round_trips_toml(), ConfigError, Io, TomlDe, TomlSer, default_brightness(), default_cooling_profiles() (+8 more)

### Community 12 - "DaemonSupervisor"
Cohesion: 0.11
Nodes (8): is_pawnio_installed(), DaemonSupervisor, DeviceWorkerHandle, FrameBroadcast, supervisor_matches_builtin_asus_aura_and_streams_rgb(), Shutdown, current_process_rss_bytes(), running_process_names()

### Community 14 - "ipc.rs"
Cohesion: 0.19
Nodes (10): encode_frame(), ipc_framing_round_trips_requests_and_responses(), IpcError, FrameTooLarge, Io, Json, MAX_IPC_FRAME_BYTES, read_frame_sync() (+2 more)

### Community 15 - "ADDED Requirements"
Cohesion: 0.13
Nodes (14): ADDED Requirements, Purpose, Requirement: Background daemon ownership and single-instance operation, Requirement: Local Windows Named Pipe IPC protocol, Requirement: Persistent configuration and Windows tray integration, Requirement: Windows power and session awareness, Scenario: Launching a second daemon instance, Scenario: Persisting and restoring state across restarts (+6 more)

### Community 16 - "nvapi.rs"
Cohesion: 0.06
Nodes (33): EnumPhysicalGpusFn, FanCoolersControlFn, FanCoolersStatusFn, GetFullNameFn, GetTachReadingFn, GetThermalSettingsFn, GpuEntry, ID_ENUM_PHYSICAL_GPUS (+25 more)

### Community 17 - "IpcRequest"
Cohesion: 0.08
Nodes (24): IpcRequest, ApplyFanAccentToAll, ApplyFanModeToAll, CalibrateFan, CreateCoolingProfile, DeleteCoolingProfile, DeleteFanCurve, GetPreviewFrame (+16 more)

### Community 18 - "ADDED Requirements"
Cohesion: 0.14
Nodes (13): ADDED Requirements, Purpose, Requirement: Decoupled native UI lifecycle, Requirement: Device inspector and dynamic parameter editor, Requirement: Effects panel and plugin directory settings, Requirement: Interactive 2D layout canvas editor, Scenario: Closing the UI window, Scenario: Detecting an existing local SignalRGB plugin directory (+5 more)

### Community 19 - "msi_gpu.rs"
Cohesion: 0.08
Nodes (24): discover_msi_gpus(), DiscoveredMsiGpu, discovers_msi_gpu_on_current_machine_without_crashing(), EnumGpusFn, GetFullNameFn, GetPciIdsFn, I2cWriteExFn, ID_ENUM_PHYSICAL_GPUS (+16 more)

### Community 20 - "DaemonStateSnapshot"
Cohesion: 0.18
Nodes (8): DaemonStateSnapshot, current_ui_rss_bytes(), DevicesViewState, show(), edit_palette(), show(), SettingsViewState, show()

### Community 21 - "WorkerCommand"
Cohesion: 0.29
Nodes (7): WorkerCommand, Resume, SetChannelComponents, SetFanDuty, SetParam, SetPlacement, Suspend

### Community 22 - "layout.rs"
Cohesion: 0.17
Nodes (6): CanvasItem, item_screen_rect(), LayoutViewState, show(), draw_float_sparkline(), show()

### Community 25 - "supervisor.rs"
Cohesion: 0.11
Nodes (5): CalibrationJob, CalibrationPhase, FindingStall, FindingStart, MAX_HISTORY_SAMPLES

### Community 26 - "ColorOrder"
Cohesion: 0.20
Nodes (7): ColorOrder, Bgr, Brg, Gbr, Grb, Rbg, Rgb

### Community 27 - "DaemonClient"
Cohesion: 0.13
Nodes (3): CREATE_NO_WINDOW, DaemonClient, launch_daemon_binary()

### Community 28 - "Tasks"
Cohesion: 0.22
Nodes (8): 1. Workspace Scaffolding & Build Verification, 2. Core Models, 2D Spatial Canvas & Native Effects (`rrgb-core`), 3. QuickJS SignalRGB Plugin Host & HID Runtime (`rrgb-plugin-host`), 4. Background Daemon, Tray, Power Events & Named Pipe IPC (`rrgb-daemon`), 5. Native Desktop UI (`rrgb-ui`), 6. End-to-End Integration, Memory Budget & Documentation, Tasks, Workflow follow-up

### Community 29 - "RRGB"
Cohesion: 0.29
Nodes (6): Architecture, Building & Running, License, Roadmap, RRGB, Workspace Crates

### Community 30 - "views/cooling.rs"
Cohesion: 0.21
Nodes (16): CoolingSnapshot, FanChannelSnapshot, SparklineStyle, Area, Bar, Line, AppearanceModalState, CoolingViewState (+8 more)

### Community 31 - "rrgb-core"
Cohesion: 0.60
Nodes (5): rrgb-cooling, rrgb-core, rrgb-daemon, rrgb-drivers, rrgb-ui

### Community 34 - "nzxt.rs"
Cohesion: 0.10
Nodes (21): WledHostConfig, BuiltInDriverInfo, driver_info(), driver_info(), driver_info(), matches(), PACKET_SIZE, PRODUCT_IDS (+13 more)

### Community 35 - "HidConnection"
Cohesion: 0.17
Nodes (14): MatchedDriver, standard_rgb_parameters(), HidConnection, create(), create(), create(), create(), create() (+6 more)

### Community 36 - "curve.rs"
Cohesion: 0.22
Nodes (5): aggregate_temperature(), FanCurveEngine, mixed_sensors_hysteresis_and_smoothing_behave_predictably(), temp_sensor(), SensorReading

### Community 37 - "FanCurveConfig"
Cohesion: 0.13
Nodes (10): CurvePoint, CurveType, Linear, Smooth, Stepped, fan_curve_supports_linear_smooth_and_stepped(), FanCurveConfig, SensorAggregation (+2 more)

### Community 40 - "asus_aura.rs"
Cohesion: 0.13
Nodes (14): asus_aura_streams_mainboard_rog_eye_on_direct_channel_4(), CFG_12V_HEADERS, CFG_ARGB_CHANNELS, CFG_MAINBOARD_TOTAL_LEDS, CMD_CONFIG, CMD_DIRECT, CMD_FIRMWARE, CMD_PREFIX (+6 more)

### Community 41 - "Design"
Cohesion: 0.14
Nodes (12): Context, Crate Graph (Strictly Acyclic), Decisions, Design, Goals / Non-Goals, Capabilities, Impact, Modified Capabilities (+4 more)

### Community 42 - "corsair_commander_core.rs"
Cohesion: 0.08
Nodes (21): DriverRegistry, CMD_HEADER, EP_FAN_DUTY, EP_FAN_SPEEDS, EP_LED_COUNT_4PIN, EP_LED_DATA, EP_PUMP_LED_COUNT, EP_TEMPS (+13 more)

### Community 45 - "ADDED Requirements"
Cohesion: 0.20
Nodes (9): ADDED Requirements, Purpose, Requirement: Hardware sensor and fan channel discovery, Requirement: Multi-point fan curves, mixed sources, hysteresis, and smoothing, Requirement: Safety failsafe on daemon shutdown, Scenario: Daemon exits while manual curves are active, Scenario: Evaluating a custom fan curve with mixed sensors, Scenario: Reading live GPU and USB controller telemetry (+1 more)

### Community 46 - "src/cooling.rs"
Cohesion: 0.27
Nodes (4): default_accent_hex(), default_stall_speed(), default_start_speed(), FanSettings

### Community 47 - "ADDED Requirements"
Cohesion: 0.22
Nodes (8): ADDED Requirements, Purpose, Requirement: Built-in LED component presets, Requirement: Built-in standalone device-family drivers, Scenario: Assigning built-in fans or strips to an ARGB channel, Scenario: Auto-detecting ASUS Aura and Corsair Commander Core hardware, Scenario: Broad major-vendor USB HID and WLED support, Spec Delta

### Community 48 - "Tasks"
Cohesion: 0.29
Nodes (6): 1. License & Core Domain Extensions (`rrgb-core`), 2. Native Rust Device-Family Drivers (`rrgb-drivers`), 3. Hardware Sensors & Fan Curve Engine (`rrgb-cooling`), 4. Daemon & UI Integration (`rrgb-daemon`, `rrgb-ui`), 5. Verification & Documentation, Tasks

### Community 49 - "ActiveTab"
Cohesion: 0.29
Nodes (7): ActiveTab, Cooling, Devices, Effects, Layout, Monitoring, Settings

### Community 50 - "SensorKind"
Cohesion: 0.40
Nodes (5): SensorKind, DutyPercent, FanRpm, LoadPercent, Temperature

## Knowledge Gaps
- **79 isolated node(s):** `SetParam`, `SetPlacement`, `SetChannelComponents`, `SetFanDuty`, `Suspend` (+74 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 391 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **16 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `DeviceRuntimeContext` connect `DeviceRuntimeContext` to `driver.rs`, `hid.rs`, `Rgb`, `DeviceSnapshot`, `msi_gpu.rs`, `supervisor.rs`, `nzxt.rs`, `HidConnection`, `HardwareDriver`, `CorsairCommanderCoreDriver`, `asus_aura.rs`, `corsair_commander_core.rs`, `AsusAuraDriver`, `NzxtHubDriver`, `WledDriver`, `LianLiDriver`, `LogitechDriver`?**
  _High betweenness centrality (0.072) - this node is a cross-community bridge._
- **What connects `SetParam`, `SetPlacement`, `SetChannelComponents` to the rest of the system?**
  _79 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `driver.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.14285714285714285 - nodes in this community are weakly interconnected._
- **Why does `DaemonStateSnapshot` connect `DaemonStateSnapshot` to `Rgb`, `DeviceSnapshot`, `ipc_server.rs`, `config.rs`, `DaemonSupervisor`, `ipc.rs`, `layout.rs`, `RrgbApp`, `supervisor.rs`, `DaemonClient`, `views/cooling.rs`, `nzxt.rs`?**
  _High betweenness centrality (0.066) - this node is a cross-community bridge._
- **Should `hid.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.14285714285714285 - nodes in this community are weakly interconnected._
- **Why does `IpcRequest` connect `IpcRequest` to `driver.rs`, `Rgb`, `ipc_server.rs`, `config.rs`, `DaemonSupervisor`, `ipc.rs`, `DaemonStateSnapshot`, `layout.rs`, `supervisor.rs`, `DaemonClient`, `nzxt.rs`, `FanCurveConfig`, `src/cooling.rs`?**
  _High betweenness centrality (0.060) - this node is a cross-community bridge._
- **Should `Rgb` be split into smaller, more focused modules?**
  _Cohesion score 0.08069381598793364 - nodes in this community are weakly interconnected._