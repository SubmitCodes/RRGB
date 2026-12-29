# Tasks

## 1. Workspace Scaffolding & Build Verification

- [x] 1.1 Create root `Cargo.toml` workspace (`crates/rrgb-core`, `crates/rrgb-plugin-host`, `crates/rrgb-daemon`, `crates/rrgb-ui`), `.gitignore`, and MIT `LICENSE`; verify `cargo metadata --no-deps` succeeds cleanly.
- [x] 1.2 Wire core dependencies (`rquickjs`, `hidapi`, `tokio`, `eframe`/`egui`, `tray-icon`, `windows-sys`, `serde`, `serde_json`, `toml`, `tracing`) in workspace `Cargo.toml` and verify `cargo check --workspace` compiles cleanly on `x86_64-pc-windows-msvc`.

## 2. Core Models, 2D Spatial Canvas & Native Effects (`rrgb-core`)

- [x] 2.1 Define shared domain types in `crates/rrgb-core/src/model.rs` (devices, channels, subdevices, `ComponentDef` for `Components/*.json`, `ControllableParameter` & typed values, layout placements, plugin diagnostics) and verify serde round-trip unit tests pass (`cargo test -p rrgb-core model`).
- [x] 2.2 Implement the `320x200` `CanvasFrame`, 2D spatial transform projection (`x`, `y`, `scale`, `rotation` -> clamped RGB sampling), global brightness scaling, and `EffectRenderer` trait with Solid Color, Rainbow Wave, Linear Gradient, and Breathing effects in `crates/rrgb-core/src/canvas.rs` and `crates/rrgb-core/src/effects.rs`; verify unit tests cover coordinate projection, rotation, brightness scaling, and color order conversion (`cargo test -p rrgb-core`).
- [x] 2.3 Define persistent configuration (`config.rs`, `%APPDATA%\RRGB\config.toml`) and length-prefixed JSON Named Pipe IPC protocol types (`ipc.rs`) with unit tests verifying default creation, save/load round-trip, and request/response/preview frame serialization (`cargo test -p rrgb-core`).

## 3. QuickJS SignalRGB Plugin Host & HID Runtime (`rrgb-plugin-host`)

- [x] 3.1 Implement recursive `.js` plugin scanner and `Components/*.json` loader (`crates/rrgb-plugin-host/src/discovery.rs`), indexing ES-module metadata (`Name`, `VendorId`, `ProductId`, `DeviceType`, `Type`, `Size`, `DefaultPosition`, `DefaultScale`, `LedNames`, `LedPositions`, `SubdeviceController`, `ConflictingProcesses`, `ControllableParameters`, `ImageUrl`) and classifying non-HID types (`SMBUS`, `serial`, `network`) as deferred; verify with unit tests against sample MIT fixture plugins (`cargo test -p rrgb-plugin-host discovery`).
- [x] 3.2 Implement the `HidTransport` abstraction (`crates/rrgb-plugin-host/src/hid.rs`) with a real Windows `hidapi` backend (report zero-padding, feature reports, endpoint switching, enumeration, hot-plug path diffing) and an in-memory `MockHidTransport` for deterministic testing; verify transport unit tests pass (`cargo test -p rrgb-plugin-host hid`).
- [x] 3.3 Implement the isolated per-device QuickJS runtime and SignalRGB-compatible `device.*` host API (`crates/rrgb-plugin-host/src/runtime.rs`): HID I/O (`write`, `read`, `send_report`, `get_report`, `set_endpoint`, `clearReadBuffer`, `getLastReadSize`, `getHidEndpoints`, `getHidInfo`), color sampling (`color`, `subdeviceColor`, `createColorArray`, `channel(name).getColors`), channels/subdevices (`addChannel`, `SetLedLimit`, `createSubdevice`, `setSubdevice*`, `removeSubdevice`), layout/metadata (`setControllableLeds`, `setSize`, `setName`, `setFrameRateTarget`, `addProperty`, `removeProperty`, `pause`, `log`), `ControllableParameters` global injection + `on<Property>Changed` hooks, per-call JS interrupt timeout, and safe no-op fan/temp stubs (`fanControlDisabled() === true`); verify with unit tests covering a direct-HID plugin, a multi-channel controller plugin with `Components`, parameter updates, `Shutdown(true/false)`, and timeout fault isolation (`cargo test -p rrgb-plugin-host runtime`).
- [x] 3.4 Add sample MIT-licensed fixture plugins in `plugins/samples/` and a smoke test that validates real plugin loading and `Validate(endpoint)` evaluation (plus optional local plugin directory smoke CLI subcommand); verify `cargo test -p rrgb-plugin-host` passes.

## 4. Background Daemon, Tray, Power Events & Named Pipe IPC (`rrgb-daemon`)

- [x] 4.1 Implement single-instance Windows mutex guard, config load/save, canvas scheduler thread (deterministic FPS sleep loop publishing `Arc<CanvasFrame>`), and per-device worker supervisor with USB HID hot-plug polling and isolated error reporting (`crates/rrgb-daemon/src/supervisor.rs`); verify supervisor lifecycle tests with mock devices pass (`cargo test -p rrgb-daemon`).
- [x] 4.2 Implement the Windows Named Pipe IPC server (`\\.\pipe\rrgb`) in `crates/rrgb-daemon/src/ipc_server.rs` supporting all device/layout/effect/parameter/component/plugin-reload commands plus throttled downscaled canvas preview streaming to subscribed clients; verify with an automated Named Pipe client/server integration test (`cargo test -p rrgb-daemon ipc`).
- [x] 4.3 Implement Windows system tray icon (`tray-icon`) and hidden Win32 message window (`windows-sys`) handling tray actions (Open UI, Pause/Resume Lighting, Reload Plugins, Quit) and `WM_POWERBROADCAST` suspend/resume (`Shutdown(true)` on suspend, re-init on resume); verify `cargo build -p rrgb-daemon` succeeds and manual smoke check confirms tray + clean shutdown.

## 5. Native Desktop UI (`rrgb-ui`)

- [x] 5.1 Implement the Named Pipe IPC client with automatic `rrgb-daemon.exe` launch-if-stopped logic and clean disconnect-on-window-close lifecycle in `crates/rrgb-ui/src/client.rs` and `crates/rrgb-ui/src/main.rs`; verify `cargo check -p rrgb-ui` passes and UI connects cleanly to a running daemon.
- [x] 5.2 Build the **Devices** and **Effects** views in `crates/rrgb-ui/src/views/`: detected device list, plugin error/conflicting-process badges, channel component assignment (`Components/*.json`), dynamic `ControllableParameters` form controls (color picker, combobox, slider/number, boolean), and effect selector with live parameter, brightness, and FPS controls; verify `cargo test -p rrgb-ui` and UI compilation succeed.
- [x] 5.3 Build the interactive **2D Layout Canvas** and **Settings** views in `crates/rrgb-ui/src/views/`: live downscaled effect preview texture, draggable/scalable/rotatable device & subdevice bounding boxes with LED overlays, plugin/component directory management with one-click local SignalRGB path detection (`%LOCALAPPDATA%\VortxEngine` + `Documents\WhirlwindFX`), and live daemon FPS/RAM readout; verify `cargo build --workspace --release` succeeds cleanly.

## 6. End-to-End Integration, Memory Budget & Documentation

- [x] 6.1 Run full workspace test suite (`cargo test --workspace`) and release build (`cargo build --workspace --release`), launch `rrgb-daemon.exe` + `rrgb-ui.exe` on Windows, verify live plugin scanning + IPC control + UI close leaving daemon running, and record measured RSS memory footprints (headless daemon vs. daemon + open UI) against the `< 20 MB` / `< 50 MB` targets.
- [x] 6.2 Write `README.md` documenting RRGB's architecture, build/run steps, how to point RRGB at plugin/component directories, and the multi-phase roadmap; verify all documented commands run cleanly.

## Workflow follow-up

- After implementation and review are complete, run `/openspec-archive-change` to archive `core-rgb-engine` and trigger `graphify update .`.
