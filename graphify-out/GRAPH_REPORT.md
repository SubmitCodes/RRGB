# Graph Report - RRGB  (2026-12-29)

## Corpus Check
- 43 files · ~24,953 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 5 file(s) not represented in the graph (top: (none) 5)

## Summary
- 667 nodes · 1251 edges · 34 communities (28 shown, 6 thin omitted)
- Extraction: 99% EXTRACTED · 1% INFERRED · 0% AMBIGUOUS · INFERRED: 17 edges (avg confidence: 0.86)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `976ca2c8`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- runtime.rs
- HidEndpointInfo
- Rgb
- discovery.rs
- tray.rs
- sample_hid_keyboard.js
- config.yaml
- Decisions
- DaemonSupervisor
- ADDED Requirements
- ipc_server.rs
- AppConfig
- supervisor.rs
- win_sys.rs
- ipc.rs
- ADDED Requirements
- IpcRequest
- ADDED Requirements
- rrgb-ui/src/main.rs
- DaemonStateSnapshot
- WorkerCommand
- layout.rs
- RrgbApp
- rrgb-daemon/src/main.rs
- client.rs
- ColorOrder
- DaemonClient
- Tasks
- RRGB
- settings.rs
- rrgb-core
- AGENTS.md

## God Nodes (most connected - your core abstractions)
1. `DaemonSupervisor` - 34 edges
2. `IpcRequest` - 28 edges
3. `HidEndpointInfo` - 27 edges
4. `ParamValue` - 22 edges
5. `DaemonStateSnapshot` - 22 edges
6. `LayoutPlacement` - 21 edges
7. `Rgb` - 21 edges
8. `DaemonClient` - 21 edges
9. `parse_plugin_metadata()` - 20 edges
10. `CanvasFrame` - 20 edges

## Surprising Connections (you probably didn't know these)
- `Scenario: Projecting device LEDs onto the canvas` --references--> `LedPositions()`  [INFERRED]
  openspec/changes/core-rgb-engine/specs/spatial-canvas/spec.md → plugins/samples/sample_hid_keyboard.js
- `Risks / Trade-offs` --references--> `ConflictingProcesses()`  [INFERRED]
  openspec/changes/core-rgb-engine/design.md → plugins/samples/sample_hid_keyboard.js
- `direct_hid_plugin_renders_canvas_forced_and_shutdown()` --calls--> `parse_plugin_metadata()`  [INFERRED]
  crates/rrgb-plugin-host/src/runtime.rs → crates/rrgb-plugin-host/src/discovery.rs
- `channel_controller_samples_components_and_handles_fan_stubs()` --calls--> `parse_plugin_metadata()`  [INFERRED]
  crates/rrgb-plugin-host/src/runtime.rs → crates/rrgb-plugin-host/src/discovery.rs
- `runaway_plugin_loop_is_interrupted_cleanly()` --calls--> `parse_plugin_metadata()`  [INFERRED]
  crates/rrgb-plugin-host/src/runtime.rs → crates/rrgb-plugin-host/src/discovery.rs

## Import Cycles
- 2-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/canvas.rs`
- 2-file cycle: `crates/rrgb-plugin-host/src/hid.rs -> crates/rrgb-plugin-host/src/lib.rs -> crates/rrgb-plugin-host/src/hid.rs`
- 2-file cycle: `crates/rrgb-plugin-host/src/discovery.rs -> crates/rrgb-plugin-host/src/runtime.rs -> crates/rrgb-plugin-host/src/discovery.rs`
- 2-file cycle: `crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs`
- 2-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 2-file cycle: `crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs`
- 2-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/config.rs`
- 3-file cycle: `crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs`
- 3-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 3-file cycle: `crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/effects.rs`
- 3-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/canvas.rs`
- 3-file cycle: `crates/rrgb-plugin-host/src/discovery.rs -> crates/rrgb-plugin-host/src/hid.rs -> crates/rrgb-plugin-host/src/lib.rs -> crates/rrgb-plugin-host/src/discovery.rs`
- 3-file cycle: `crates/rrgb-plugin-host/src/hid.rs -> crates/rrgb-plugin-host/src/lib.rs -> crates/rrgb-plugin-host/src/runtime.rs -> crates/rrgb-plugin-host/src/hid.rs`
- 4-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/ipc.rs -> crates/rrgb-core/src/config.rs`
- 4-file cycle: `crates/rrgb-core/src/canvas.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/canvas.rs`
- 4-file cycle: `crates/rrgb-core/src/config.rs -> crates/rrgb-core/src/effects.rs -> crates/rrgb-core/src/model.rs -> crates/rrgb-core/src/lib.rs -> crates/rrgb-core/src/config.rs`

## Communities (34 total, 6 thin omitted)

### Community 0 - "runtime.rs"
Cohesion: 0.06
Nodes (24): ComponentDef, ParamValue, Bool, Number, String, attach_signalrgb_loader(), sleep_ms_bounded(), BridgeState (+16 more)

### Community 1 - "HidEndpointInfo"
Cohesion: 0.07
Nodes (13): HidConnection, HidEndpointInfo, HidTransport, mock_hid_records_writes_and_feature_reports(), MockHidConnection, MockHidTraffic, MockHidTransport, pad_packet() (+5 more)

### Community 2 - "Rgb"
Cohesion: 0.09
Nodes (20): CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame, downscale_rgb_produces_expected_length(), spatial_projection_handles_translation_scale_and_rotation(), breathing_reaches_peak_at_half_cycle(), BuiltInEffectRenderer, EffectConfig (+12 more)

### Community 3 - "discovery.rs"
Cohesion: 0.19
Nodes (22): main(), call_bool(), call_export(), call_f32(), call_f32_pair(), call_parameters(), call_point_list(), call_string() (+14 more)

### Community 4 - "tray.rs"
Cohesion: 0.07
Nodes (5): generate_tray_icon(), launch_ui_binary(), POWER_SUPERVISOR, power_wnd_proc(), run_tray_and_power_loop()

### Community 5 - "sample_hid_keyboard.js"
Cohesion: 0.07
Nodes (17): ADDED Requirements, Purpose, Requirement: 2D virtual canvas and spatial LED projection, Requirement: Built-in native procedural RGB effects, Requirement: Deterministic frame pacing, Scenario: Applying global brightness and blackout, Scenario: Placing a subdevice independently, Scenario: Projecting device LEDs onto the canvas (+9 more)

### Community 6 - "config.yaml"
Cohesion: 0.09
Nodes (22): refresh-graphify, guidance, guidance, context, lifecycle, actions, triggers, operations (+14 more)

### Community 7 - "Decisions"
Cohesion: 0.09
Nodes (20): 1. Embedded QuickJS (`rquickjs`) for SignalRGB `.js` Plugin Compatibility, 2. SignalRGB Plugin Shim & Global Parameter Binding Strategy, 3. Per-Device Worker Threads for HID I/O & Fault Isolation, 4. Fast CPU RGBA/RGB Canvas Buffer for Change 1 (`EffectRenderer` Trait), 5. Split Daemon + Native `egui`/`eframe` UI over Windows Named Pipes, 6. Configuration & Plugin Directory Sourcing, Architecture & Crate Graph, Context (+12 more)

### Community 8 - "DaemonSupervisor"
Cohesion: 0.24
Nodes (4): supervisor_discovers_renders_and_hot_unplugs_mock_hid_device(), Shutdown, current_process_rss_bytes(), running_process_names()

### Community 9 - "ADDED Requirements"
Cohesion: 0.10
Nodes (19): ADDED Requirements, Purpose, Requirement: Plugin and component discovery, Requirement: Plugin lifecycle, fault isolation, and controllable parameters, Requirement: SignalRGB-compatible `device.*` host API, Requirement: USB HID device enumeration and endpoint matching, Scenario: Channels, subdevices, and dynamic device layout, Scenario: Compatibility stubs for fan and sensor APIs (+11 more)

### Community 10 - "ipc_server.rs"
Cohesion: 0.14
Nodes (9): IpcResponse, Error, Ok, Pong, PreviewFrame, State, handle_client(), send_req() (+1 more)

### Community 11 - "AppConfig"
Cohesion: 0.11
Nodes (8): AppConfig, config_round_trips_toml(), ConfigError, Io, TomlDe, TomlSer, default_brightness(), default_target_fps()

### Community 12 - "supervisor.rs"
Cohesion: 0.18
Nodes (3): DaemonSupervisor, DeviceWorkerHandle, FrameBroadcast

### Community 13 - "win_sys.rs"
Cohesion: 0.07
Nodes (3): read_bios_reg_string(), SignalRgbLoader, SignalRgbResolver

### Community 14 - "ipc.rs"
Cohesion: 0.08
Nodes (30): encode_frame(), ipc_framing_round_trips_requests_and_responses(), IpcError, FrameTooLarge, Io, Json, MAX_IPC_FRAME_BYTES, read_frame_sync() (+22 more)

### Community 15 - "ADDED Requirements"
Cohesion: 0.13
Nodes (14): ADDED Requirements, Purpose, Requirement: Background daemon ownership and single-instance operation, Requirement: Local Windows Named Pipe IPC protocol, Requirement: Persistent configuration and Windows tray integration, Requirement: Windows power and session awareness, Scenario: Launching a second daemon instance, Scenario: Persisting and restoring state across restarts (+6 more)

### Community 17 - "IpcRequest"
Cohesion: 0.14
Nodes (14): IpcRequest, GetPreviewFrame, GetState, Ping, ReloadPlugins, SetBrightness, SetChannelComponents, SetDeviceParam (+6 more)

### Community 18 - "ADDED Requirements"
Cohesion: 0.14
Nodes (13): ADDED Requirements, Purpose, Requirement: Decoupled native UI lifecycle, Requirement: Device inspector and dynamic parameter editor, Requirement: Effects panel and plugin directory settings, Requirement: Interactive 2D layout canvas editor, Scenario: Closing the UI window, Scenario: Detecting an existing local SignalRGB plugin directory (+5 more)

### Community 19 - "rrgb-ui/src/main.rs"
Cohesion: 0.18
Nodes (5): ActiveTab, Devices, Effects, Layout, Settings

### Community 20 - "DaemonStateSnapshot"
Cohesion: 0.21
Nodes (6): DaemonStateSnapshot, DaemonMetrics, DevicesViewState, show(), edit_palette(), show()

### Community 21 - "WorkerCommand"
Cohesion: 0.33
Nodes (6): WorkerCommand, Resume, SetChannelComponents, SetParam, SetPlacement, Suspend

### Community 22 - "layout.rs"
Cohesion: 0.20
Nodes (4): CanvasItem, item_screen_rect(), LayoutViewState, show()

### Community 24 - "rrgb-daemon/src/main.rs"
Cohesion: 0.20
Nodes (5): PIPE_NAME, ipc_named_pipe_round_trips_commands_and_preview(), run_ipc_server(), main(), SingleInstanceGuard

### Community 26 - "ColorOrder"
Cohesion: 0.20
Nodes (7): ColorOrder, Bgr, Brg, Gbr, Grb, Rbg, Rgb

### Community 28 - "Tasks"
Cohesion: 0.22
Nodes (8): 1. Workspace Scaffolding & Build Verification, 2. Core Models, 2D Spatial Canvas & Native Effects (`rrgb-core`), 3. QuickJS SignalRGB Plugin Host & HID Runtime (`rrgb-plugin-host`), 4. Background Daemon, Tray, Power Events & Named Pipe IPC (`rrgb-daemon`), 5. Native Desktop UI (`rrgb-ui`), 6. End-to-End Integration, Memory Budget & Documentation, Tasks, Workflow follow-up

### Community 29 - "RRGB"
Cohesion: 0.22
Nodes (8): Architecture, Building & Running, License, Loading SignalRGB-Compatible Plugins & Components, Measured Footprint (Windows x64 Release), Roadmap, RRGB, Workspace Crates

### Community 30 - "settings.rs"
Cohesion: 0.70
Nodes (3): current_ui_rss_bytes(), SettingsViewState, show()

### Community 31 - "rrgb-core"
Cohesion: 0.67
Nodes (4): rrgb-core, rrgb-daemon, rrgb-plugin-host, rrgb-ui

## Knowledge Gaps
- **56 isolated node(s):** `Devices`, `Layout`, `Effects`, `Settings`, `Error` (+51 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 295 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **6 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `DaemonSupervisor` connect `supervisor.rs` to `HidEndpointInfo`, `discovery.rs`, `tray.rs`, `DaemonSupervisor`, `ipc_server.rs`, `AppConfig`, `rrgb-daemon/src/main.rs`?**
  _High betweenness centrality (0.059) - this node is a cross-community bridge._
- **What connects `Devices`, `Layout`, `Effects` to the rest of the system?**
  _56 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `runtime.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06093189964157706 - nodes in this community are weakly interconnected._
- **Why does `DaemonStateSnapshot` connect `DaemonStateSnapshot` to `runtime.rs`, `Rgb`, `DaemonSupervisor`, `ipc_server.rs`, `AppConfig`, `supervisor.rs`, `ipc.rs`, `rrgb-ui/src/main.rs`, `layout.rs`, `RrgbApp`, `client.rs`, `DaemonClient`, `settings.rs`?**
  _High betweenness centrality (0.054) - this node is a cross-community bridge._
- **Should `HidEndpointInfo` be split into smaller, more focused modules?**
  _Cohesion score 0.06688311688311688 - nodes in this community are weakly interconnected._
- **Why does `IpcRequest` connect `IpcRequest` to `runtime.rs`, `Rgb`, `DaemonSupervisor`, `ipc_server.rs`, `supervisor.rs`, `ipc.rs`, `DaemonStateSnapshot`, `layout.rs`, `client.rs`, `DaemonClient`, `settings.rs`?**
  _High betweenness centrality (0.050) - this node is a cross-community bridge._
- **Should `Rgb` be split into smaller, more focused modules?**
  _Cohesion score 0.09292929292929293 - nodes in this community are weakly interconnected._