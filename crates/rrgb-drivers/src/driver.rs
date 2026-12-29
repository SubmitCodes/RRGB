use crate::hid::{HidConnection, HidEndpointInfo};
use crate::vendors;
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, ChannelInfo, ColorOrder, ComponentDef, ControllableParameter,
    DeviceSnapshot, DeviceStatus, FanChannelSnapshot, LayoutPlacement, ParamValue, Rgb,
    SensorReading, SubdeviceInfo, builtin_component_presets,
};
use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

const MAX_LOGS: usize = 40;

#[derive(Debug, Default, Clone)]
pub struct CoolingTelemetry {
    pub sensors: Vec<SensorReading>,
    pub fans: Vec<FanChannelSnapshot>,
}

#[derive(Debug, Clone)]
pub struct ChannelSpec {
    pub name: String,
    pub max_leds: u32,
}

/// Shared state owned by a native driver worker for canvas sampling, parameters, and channels.
pub struct DeviceRuntimeContext {
    pub placement: LayoutPlacement,
    pub subdevice_placements: BTreeMap<String, LayoutPlacement>,
    pub channel_specs: Vec<ChannelSpec>,
    pub channel_components: BTreeMap<String, Vec<String>>,
    pub component_catalog: BTreeMap<String, ComponentDef>,
    pub parameters: Vec<ControllableParameter>,
    pub parameter_values: BTreeMap<String, ParamValue>,
    pub logs: VecDeque<String>,
    pub identify_until: Option<Instant>,
}

impl DeviceRuntimeContext {
    pub fn new(
        placement: LayoutPlacement,
        subdevice_placements: BTreeMap<String, LayoutPlacement>,
        channel_components: BTreeMap<String, Vec<String>>,
        parameters: Vec<ControllableParameter>,
        initial_params: BTreeMap<String, ParamValue>,
    ) -> Self {
        let mut catalog = BTreeMap::new();
        for preset in builtin_component_presets() {
            catalog.insert(preset.label().to_string(), preset);
        }
        let mut values = BTreeMap::new();
        for p in &parameters {
            if let Some(def) = &p.default {
                values.insert(p.property.clone(), def.clone());
            }
        }
        for (k, v) in initial_params {
            values.insert(k, v);
        }
        Self {
            placement,
            subdevice_placements,
            channel_specs: Vec::new(),
            channel_components,
            component_catalog: catalog,
            parameters,
            parameter_values: values,
            logs: VecDeque::new(),
            identify_until: None,
        }
    }

    pub fn log(&mut self, msg: impl Into<String>) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.pop_front();
        }
        self.logs.push_back(msg.into());
    }

    pub fn param_str(&self, key: &str) -> Option<&str> {
        self.parameter_values.get(key).and_then(|v| v.as_str())
    }

    pub fn forced_color(&self) -> Option<Rgb> {
        if let Some(until) = self.identify_until {
            let now = Instant::now();
            if now < until {
                let rem_ms = until.duration_since(now).as_millis();
                return Some(if (rem_ms / 180) % 2 == 0 {
                    Rgb::new(255, 255, 255)
                } else {
                    Rgb::new(79, 140, 255)
                });
            }
        }
        if !self.placement.enabled {
            return Some(Rgb::BLACK);
        }
        if self.param_str("LightingMode") == Some("Forced") {
            let hex = self.param_str("forcedColor").unwrap_or("#4f8cff");
            return Some(Rgb::from_hex(hex).unwrap_or(Rgb::new(79, 140, 255)));
        }
        None
    }

    pub fn shutdown_color(&self, suspending: bool) -> Rgb {
        if suspending {
            return Rgb::BLACK;
        }
        let hex = self.param_str("shutdownColor").unwrap_or("#000000");
        Rgb::from_hex(hex).unwrap_or(Rgb::BLACK)
    }

    pub fn color_order(&self, param_key: &str, default: ColorOrder) -> ColorOrder {
        self.param_str(param_key)
            .map(ColorOrder::parse)
            .unwrap_or(default)
    }

    pub fn channel_led_count(&self, channel_name: &str) -> u32 {
        let Some(spec) = self.channel_specs.iter().find(|c| c.name == channel_name) else {
            return 0;
        };
        let assigned = self
            .channel_components
            .get(channel_name)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let sum: u32 = assigned
            .iter()
            .filter_map(|label| self.component_catalog.get(label))
            .map(|c| c.led_count)
            .sum();
        sum.min(spec.max_leds)
    }

    pub fn sample_channel_leds(
        &self,
        channel_name: &str,
        frame: &CanvasFrame,
        brightness: f32,
        override_color: Option<Rgb>,
    ) -> Vec<Rgb> {
        let cap = self.channel_led_count(channel_name) as usize;
        if cap == 0 {
            return Vec::new();
        }
        if let Some(c) = override_color.or_else(|| self.forced_color()) {
            return vec![c.scale(brightness); cap];
        }
        let assigned = self
            .channel_components
            .get(channel_name)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        let mut out = Vec::with_capacity(cap);
        for (idx, comp_label) in assigned.iter().enumerate() {
            let Some(comp) = self.component_catalog.get(comp_label) else {
                continue;
            };
            let sub_id = format!("channel:{channel_name}:{idx}");
            let pl = self
                .subdevice_placements
                .get(&sub_id)
                .unwrap_or(&self.placement);
            let sz = [comp.width.max(1), comp.height.max(1)];
            for led_i in 0..(comp.led_count as usize) {
                if out.len() >= cap {
                    return out;
                }
                let coord = comp
                    .led_coordinates
                    .get(led_i)
                    .copied()
                    .unwrap_or([led_i as f32, 0.0]);
                out.push(frame.sample_device_led(pl, sz, coord, brightness));
            }
        }
        out
    }

    pub fn channel_infos(&self) -> Vec<ChannelInfo> {
        self.channel_specs
            .iter()
            .map(|spec| {
                let assigned = self
                    .channel_components
                    .get(&spec.name)
                    .cloned()
                    .unwrap_or_default();
                let total = self.channel_led_count(&spec.name);
                ChannelInfo {
                    name: spec.name.clone(),
                    max_leds: spec.max_leds,
                    assigned_components: assigned,
                    total_leds: total,
                }
            })
            .collect()
    }

    pub fn subdevice_infos(&self) -> Vec<SubdeviceInfo> {
        let mut out = Vec::new();
        let mut offset = 0usize;
        for spec in &self.channel_specs {
            if let Some(assigned) = self.channel_components.get(&spec.name) {
                for (i, label) in assigned.iter().enumerate() {
                    if let Some(comp) = self.component_catalog.get(label) {
                        let sub_id = format!("channel:{}:{i}", spec.name);
                        let placement = self
                            .subdevice_placements
                            .get(&sub_id)
                            .cloned()
                            .unwrap_or_else(|| LayoutPlacement {
                                x: (self.placement.x + 28.0 * (offset as f32 + 1.0))
                                    .clamp(20.0, 300.0),
                                y: self.placement.y,
                                scale: 4.0,
                                rotation_deg: 0.0,
                                enabled: true,
                            });
                        offset += 1;
                        out.push(SubdeviceInfo {
                            id: sub_id,
                            name: format!("{} - {}", spec.name, comp.label()),
                            size: [comp.width.max(1), comp.height.max(1)],
                            led_names: comp.led_names.clone(),
                            led_positions: comp.led_coordinates.clone(),
                            placement,
                            channel_name: Some(spec.name.clone()),
                        });
                    }
                }
            }
        }
        out
    }
}

/// Standard parameters shared across built-in RGB drivers.
pub fn standard_rgb_parameters(extra: Vec<ControllableParameter>) -> Vec<ControllableParameter> {
    let mut out = vec![
        ControllableParameter {
            property: "LightingMode".into(),
            group: "lighting".into(),
            label: "Lighting Mode".into(),
            description: "Canvas follows the active effect; Forced locks to one color".into(),
            param_type: "combobox".into(),
            min: None,
            max: None,
            values: vec!["Canvas".into(), "Forced".into()],
            default: Some(ParamValue::String("Canvas".into())),
        },
        ControllableParameter {
            property: "forcedColor".into(),
            group: "lighting".into(),
            label: "Forced Color".into(),
            description: "Color used when Lighting Mode is set to Forced".into(),
            param_type: "color".into(),
            min: None,
            max: None,
            values: vec![],
            default: Some(ParamValue::String("#4f8cff".into())),
        },
        ControllableParameter {
            property: "shutdownColor".into(),
            group: "lighting".into(),
            label: "Shutdown Color".into(),
            description: "Color applied when RRGB exits".into(),
            param_type: "color".into(),
            min: None,
            max: None,
            values: vec![],
            default: Some(ParamValue::String("#000000".into())),
        },
    ];
    out.extend(extra);
    out
}

/// Unified native Rust trait for RGB and USB cooling hardware drivers.
pub trait HardwareDriver: Send {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()>;
    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()>;
    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()>;

    fn poll_cooling(&mut self, _device_id: &str) -> CoolingTelemetry {
        CoolingTelemetry::default()
    }

    /// Set a fan channel duty cycle (`Some(0.0..=100.0)`), or `None` to restore firmware/auto mode.
    fn apply_fan_duty(&mut self, _channel_idx: usize, _duty_pct: Option<f32>) -> Result<()> {
        Ok(())
    }

    fn snapshot(
        &self,
        id: &str,
        ctx: &DeviceRuntimeContext,
        active_conflicts: Vec<String>,
        status: DeviceStatus,
    ) -> DeviceSnapshot;
}

pub struct MatchedDriver {
    pub driver: Box<dyn HardwareDriver>,
    pub default_placement: LayoutPlacement,
    pub default_parameters: Vec<ControllableParameter>,
    pub conflicting_processes: Vec<String>,
}

/// Central registry of all built-in standalone native Rust drivers.
pub struct DriverRegistry;

impl DriverRegistry {
    pub fn builtin_infos() -> Vec<BuiltInDriverInfo> {
        vec![
            vendors::asus_aura::driver_info(),
            vendors::corsair_commander_core::driver_info(),
            vendors::corsair_dram::driver_info(),
            vendors::msi_gpu::driver_info(),
            vendors::corsair_node::driver_info(),
            vendors::nzxt::driver_info(),
            vendors::lian_li::driver_info(),
            vendors::razer::driver_info(),
            vendors::logitech::driver_info(),
            vendors::wled::driver_info(),
        ]
    }

    pub fn matches_hid(ep: &HidEndpointInfo) -> bool {
        vendors::asus_aura::matches(ep)
            || vendors::corsair_commander_core::matches(ep)
            || vendors::corsair_node::matches(ep)
            || vendors::nzxt::matches(ep)
            || vendors::lian_li::matches(ep)
            || vendors::razer::matches(ep)
            || vendors::logitech::matches(ep)
    }

    pub fn create_hid_driver(
        ep: &HidEndpointInfo,
        conn: Box<dyn HidConnection>,
    ) -> Option<MatchedDriver> {
        if vendors::asus_aura::matches(ep) {
            return Some(vendors::asus_aura::create(ep, conn));
        }
        if vendors::corsair_commander_core::matches(ep) {
            return Some(vendors::corsair_commander_core::create(ep, conn));
        }
        if vendors::corsair_node::matches(ep) {
            return Some(vendors::corsair_node::create(ep, conn));
        }
        if vendors::nzxt::matches(ep) {
            return Some(vendors::nzxt::create(ep, conn));
        }
        if vendors::lian_li::matches(ep) {
            return Some(vendors::lian_li::create(ep, conn));
        }
        if vendors::razer::matches(ep) {
            return Some(vendors::razer::create(ep, conn));
        }
        if vendors::logitech::matches(ep) {
            return Some(vendors::logitech::create(ep, conn));
        }
        None
    }
}
