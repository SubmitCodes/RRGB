# Spec Delta

## Purpose

Defines the SignalRGB-compatible JavaScript device plugin runtime, covering plugin and component discovery, USB HID device matching, isolated lifecycle execution, controllable parameters, and the `device.*` host API contract.

## ADDED Requirements

### Requirement: Plugin and component discovery
The runtime SHALL scan all configured plugin directories recursively for `.js` device plugins and all configured component directories recursively for `.json` LED component definitions without requiring proprietary plugins to be bundled with the application.

#### Scenario: Loading plugins from user-configured directories
- **WHEN** one or more valid plugin directories are configured and a scan runs
- **THEN** the runtime indexes every valid `.js` plugin by its exported metadata (`Name`, `VendorId`, `ProductId`, `DeviceType`, `Type`) and records parse or load diagnostics for malformed files without aborting the scan

#### Scenario: Loading LED component definitions
- **WHEN** component directories contain `.json` files with `DisplayName`, `LedCount`, `Width`, `Height`, `LedMapping`, `LedCoordinates`, and `LedNames`
- **THEN** the runtime registers those components so users can attach them to lighting controller channels

#### Scenario: Ignoring non-HID plugin types in core milestone
- **WHEN** a discovered plugin exports `Type()` returning `"SMBUS"`, `"serial"`, or `"network"` (unsupported in the core HID milestone)
- **THEN** the runtime classifies the plugin as recognized-but-deferred rather than reporting a fatal load error

### Requirement: USB HID device enumeration and endpoint matching
The runtime SHALL enumerate attached Windows USB HID interfaces, match them against indexed HID plugins by vendor ID and product ID (supporting single numeric IDs and arrays of IDs), and evaluate each plugin's `Validate(endpoint)` export to select the target interface.

#### Scenario: Matching a connected USB HID device
- **WHEN** an attached HID interface matches a plugin's `VendorId()` and `ProductId()` and `Validate({ interface, usage, usage_page, collection })` returns truthy
- **THEN** the runtime opens the HID interface, instantiates an isolated plugin session for that device, and invokes `Initialize()`

#### Scenario: Hot-plug attach and detach
- **WHEN** a supported USB HID device is plugged in or unplugged while the daemon is running
- **THEN** the runtime detects the topology change, initializes newly attached matching devices, and cleanly shuts down and removes disconnected devices without affecting other active devices

### Requirement: SignalRGB-compatible `device.*` host API
Each active HID plugin instance SHALL execute inside an isolated JavaScript context exposing a `device` host object compatible with SignalRGB HID plugins.

#### Scenario: HID packet and feature report I/O
- **WHEN** a plugin calls `device.write(packet, size)`, `device.read(packet, size)`, `device.send_report(packet, size)`, `device.get_report(packet, size)`, `device.set_endpoint(usage, usage_page, interface, collection)`, `device.clearReadBuffer()`, `device.getLastReadSize()`, `device.getHidEndpoints()`, or `device.getHidInfo()`
- **THEN** the runtime performs the corresponding zero-padded Windows HID report transfer or endpoint query and returns the expected byte array, count, or metadata object

#### Scenario: Sampling colors from the spatial canvas
- **WHEN** a plugin calls `device.color(x, y)`, `device.subdeviceColor(id, x, y)`, `device.createColorArray(hex, count, mode, order)`, or `device.channel(name).getColors(order)` during `Render()`
- **THEN** the runtime returns RGB color values sampled from the active spatial canvas (or forced override color) in the requested channel order (`RGB`, `GRB`, `BGR`, etc.)

#### Scenario: Channels, subdevices, and dynamic device layout
- **WHEN** a plugin calls `device.addChannel`, `device.SetLedLimit`, `device.createSubdevice`, `device.setSubdeviceName`, `device.setSubdeviceSize`, `device.setSubdeviceLeds`, `device.removeSubdevice`, `device.setControllableLeds`, `device.setSize`, `device.setName`, or `device.setFrameRateTarget`
- **THEN** the runtime updates the device's active channels, subdevices, LED layout, or frame pacing target and exposes the updated topology to the spatial canvas and UI

#### Scenario: Compatibility stubs for fan and sensor APIs
- **WHEN** an RGB-and-fan HID plugin invokes `device.createFanControl`, `device.removeFanControl`, `device.getFanlevel`, `device.getNormalizedFanlevel`, `device.setRPM`, `device.fanControlDisabled`, `device.createTemperatureSensor`, `device.removeTemperatureSensor`, or `device.SetTemperature`
- **THEN** the runtime handles the call without throwing an exception (reporting `fanControlDisabled() === true` until the fan control capability is enabled) so the device's RGB lighting continues to function normally

### Requirement: Plugin lifecycle, fault isolation, and controllable parameters
The runtime SHALL inject declared `ControllableParameters()` defaults and persisted user overrides as script globals, invoke change hooks on updates, drive `Render()` periodically, isolate script faults per device, and invoke `Shutdown(SystemSuspending)` on exit or OS suspend.

#### Scenario: Updating a controllable parameter at runtime
- **WHEN** a user updates a parameter declared by `ControllableParameters()` (such as `LightingMode`, `forcedColor`, `shutdownColor`, or a vendor-specific setting)
- **THEN** the runtime updates the corresponding global binding in the plugin context, invokes `on<Property>Changed()` if exported, and persists the new value

#### Scenario: Isolating plugin errors and pauses
- **WHEN** a plugin throws a JavaScript exception, fails an HID write, or calls `device.pause(ms)`
- **THEN** the runtime logs the error against that device without blocking or crashing other devices' render loops

#### Scenario: Graceful shutdown and system suspend lighting
- **WHEN** the daemon exits cleanly or receives a Windows system suspend notification
- **THEN** the runtime calls `Shutdown(SystemSuspending)` on every active plugin before releasing HID handles so devices apply their shutdown or blackout color
