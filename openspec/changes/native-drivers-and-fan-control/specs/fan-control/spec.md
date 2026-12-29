# Spec Delta

## Purpose

Defines real-time hardware temperature and fan RPM monitoring, unified USB and GPU fan speed control, custom multi-point fan curves with hysteresis and smoothing, and exit safety failsafe behavior.

## ADDED Requirements

### Requirement: Hardware sensor and fan channel discovery
The cooling subsystem SHALL poll temperatures and fan RPMs from NVIDIA GPUs via `nvapi64.dll` and from connected USB fan controllers (such as Corsair Commander Core and NZXT hubs) at a steady interval (~1 Hz).

#### Scenario: Reading live GPU and USB controller telemetry
- **WHEN** an NVIDIA GPU or Corsair Commander Core is present
- **THEN** the cooling engine publishes live temperature sensors (GPU core, coolant probe) and controllable fan channels (GPU fans, Commander Core PWM channels 1–6) with current RPM and duty percentage

### Requirement: Multi-point fan curves, mixed sources, hysteresis, and smoothing
Each controllable fan channel SHALL support Auto/Firmware mode, Fixed Duty mode, or Curve mode driven by one or more temperature sensors (`Max` or `Average` aggregation) with configurable hysteresis and ramp rate smoothing.

#### Scenario: Evaluating a custom fan curve with mixed sensors
- **WHEN** a fan channel is bound to a multi-point curve using `Max(GPU Core, Coolant)` with hysteresis and smoothing
- **THEN** the engine interpolates target duty cycle smoothly without oscillating on 1–2 C temperature jitter and applies the duty to the hardware channel

### Requirement: Safety failsafe on daemon shutdown
The cooling engine SHALL restore hardware/firmware automatic fan control when the daemon exits cleanly or shuts down.

#### Scenario: Daemon exits while manual curves are active
- **WHEN** the user quits the daemon
- **THEN** all controlled GPU and USB fan channels are returned to firmware/auto control before handles are released
