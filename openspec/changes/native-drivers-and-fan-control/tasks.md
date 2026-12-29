# Tasks

## 1. License & Core Domain Extensions (`rrgb-core`)

- [x] 1.1 Update workspace `Cargo.toml` to `GPL-3.0-or-later`, replace `rrgb-plugin-host` with `rrgb-drivers` and `rrgb-cooling`, remove `rquickjs`/`walkdir`, and update `LICENSE`; verify `cargo metadata --no-deps` succeeds.
- [x] 1.2 Add built-in LED component presets, cooling sensor/fan models, multi-point `FanCurve` + `FanControlConfig` + `SensorAggregation`, and cooling IPC requests in `crates/rrgb-core`; verify `cargo test -p rrgb-core` passes.

## 2. Native Rust Device-Family Drivers (`rrgb-drivers`)

- [x] 2.1 Implement `HidTransport`/`RealHidTransport`/`MockHidTransport` and `HardwareDriver` trait in `crates/rrgb-drivers/src/hid.rs` and `driver.rs`; verify unit tests pass.
- [x] 2.2 Implement Wave 1 built-in native drivers: ASUS Aura USB HID (`asus_aura.rs`), Corsair Commander Core/XT unified RGB+Fan+Temp (`corsair_commander_core.rs`), Corsair Lighting Node/Pro (`corsair_node.rs`), NZXT RGB & Fan Hub (`nzxt.rs`), Lian Li Uni Fan (`lian_li.rs`), Razer Chroma (`razer.rs`), Logitech HID++ (`logitech.rs`), and WLED UDP (`wled.rs`); verify protocol packet unit tests pass (`cargo test -p rrgb-drivers`).

## 3. Hardware Sensors & Fan Curve Engine (`rrgb-cooling`)

- [x] 3.1 Implement dynamic `nvapi64.dll` GPU telemetry & fan control backend (`crates/rrgb-cooling/src/nvapi.rs`) plus PawnIO availability detector (`pawnio.rs`); verify `cargo test -p rrgb-cooling` passes.
- [x] 3.2 Implement `FanCurveEngine` (`crates/rrgb-cooling/src/curve.rs`) with multi-point linear interpolation, `Max`/`Average` mixed sensor aggregation, hysteresis, ramp smoothing, and Auto failsafe; verify unit tests cover curve math, hysteresis deadband, and smoothing (`cargo test -p rrgb-cooling`).

## 4. Daemon & UI Integration (`rrgb-daemon`, `rrgb-ui`)

- [x] 4.1 Rewire `rrgb-daemon` to use `rrgb-drivers` and `rrgb-cooling`, remove SignalRGB folder config/IPC, poll sensors & apply fan curves at 1 Hz, and restore Auto fan mode on exit/suspend; verify `cargo test -p rrgb-daemon` passes.
- [x] 4.2 Update `rrgb-ui` to remove SignalRGB folder detection, add the interactive **Cooling & Fans** tab (live sensors, interactive fan curve editor, mode/source/hysteresis controls), and add WLED host config in Settings; verify `cargo build --workspace --release` succeeds.

## 5. Verification & Documentation

- [x] 5.1 Run `cargo test --workspace`, build release binaries, verify live hardware detection & measured RAM footprint on Windows, update `README.md`, and push to GitHub.
