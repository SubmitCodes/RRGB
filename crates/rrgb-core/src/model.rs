use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Packed 8-bit RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        if s.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn scale(self, factor: f32) -> Self {
        let f = factor.clamp(0.0, 1.0);
        Self {
            r: ((self.r as f32) * f).round().clamp(0.0, 255.0) as u8,
            g: ((self.g as f32) * f).round().clamp(0.0, 255.0) as u8,
            b: ((self.b as f32) * f).round().clamp(0.0, 255.0) as u8,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: (self.r as f32 + (other.r as f32 - self.r as f32) * t).round() as u8,
            g: (self.g as f32 + (other.g as f32 - self.g as f32) * t).round() as u8,
            b: (self.b as f32 + (other.b as f32 - self.b as f32) * t).round() as u8,
        }
    }

    pub fn to_array(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }
}

/// Byte ordering used by LED strips and SignalRGB channel APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ColorOrder {
    #[default]
    Rgb,
    Rbg,
    Grb,
    Gbr,
    Brg,
    Bgr,
}

impl ColorOrder {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "RGB" => Self::Rgb,
            "RBG" => Self::Rbg,
            "GRB" => Self::Grb,
            "GBR" => Self::Gbr,
            "BRG" => Self::Brg,
            "BGR" => Self::Bgr,
            _ => Self::Rgb,
        }
    }

    pub fn reorder(self, c: Rgb) -> [u8; 3] {
        match self {
            Self::Rgb => [c.r, c.g, c.b],
            Self::Rbg => [c.r, c.b, c.g],
            Self::Grb => [c.g, c.r, c.b],
            Self::Gbr => [c.g, c.b, c.r],
            Self::Brg => [c.b, c.r, c.g],
            Self::Bgr => [c.b, c.g, c.r],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginTransportKind {
    Hid,
    Smbus,
    Serial,
    Network,
    Unknown(String),
}

impl PluginTransportKind {
    pub fn from_plugin_type(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("hid") | Some("usb") => Self::Hid,
            Some("smbus") | Some("i2c") => Self::Smbus,
            Some("serial") => Self::Serial,
            Some("network") | Some("udp") | Some("wled") => Self::Network,
            Some(other) => Self::Unknown(other.to_string()),
        }
    }
}

/// SignalRGB `Components/*.json` LED strip / fan / AIO definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentDef {
    #[serde(rename = "ProductName", default)]
    pub product_name: String,
    #[serde(rename = "DisplayName", default)]
    pub display_name: String,
    #[serde(rename = "Brand", default)]
    pub brand: String,
    #[serde(rename = "Type", default)]
    pub kind: String,
    #[serde(rename = "LedCount", default)]
    pub led_count: u32,
    #[serde(rename = "Width", default = "default_dim")]
    pub width: u32,
    #[serde(rename = "Height", default = "default_dim")]
    pub height: u32,
    #[serde(rename = "LedMapping", default)]
    pub led_mapping: Vec<u32>,
    #[serde(rename = "LedCoordinates", default)]
    pub led_coordinates: Vec<[f32; 2]>,
    #[serde(rename = "LedNames", default)]
    pub led_names: Vec<String>,
    #[serde(rename = "ImageUrl", default)]
    pub image_url: Option<String>,
}

fn default_dim() -> u32 {
    1
}

impl ComponentDef {
    pub fn label(&self) -> &str {
        if !self.display_name.is_empty() {
            &self.display_name
        } else {
            &self.product_name
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Number(f64),
    String(String),
}

impl ParamValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            Self::String(s) => s.parse().ok(),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::String(s) => match s.to_ascii_lowercase().as_str() {
                "true" | "1" => Some(true),
                "false" | "0" => Some(false),
                _ => None,
            },
            Self::Number(n) => Some(*n != 0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControllableParameter {
    pub property: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type", default)]
    pub param_type: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub default: Option<ParamValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutPlacement {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub enabled: bool,
}

impl Default for LayoutPlacement {
    fn default() -> Self {
        Self {
            x: 160.0,
            y: 100.0,
            scale: 4.0,
            rotation_deg: 0.0,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub name: String,
    pub max_leds: u32,
    pub assigned_components: Vec<String>,
    pub total_leds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubdeviceInfo {
    pub id: String,
    pub name: String,
    pub size: [u32; 2],
    pub led_names: Vec<String>,
    pub led_positions: Vec<[f32; 2]>,
    pub placement: LayoutPlacement,
    pub channel_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceStatus {
    Running,
    Paused,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    pub id: String,
    pub name: String,
    pub plugin_name: String,
    pub plugin_path: PathBuf,
    pub vendor_id: u16,
    pub product_id: u16,
    pub device_type: String,
    pub size: [u32; 2],
    pub led_names: Vec<String>,
    pub led_positions: Vec<[f32; 2]>,
    pub placement: LayoutPlacement,
    pub channels: Vec<ChannelInfo>,
    pub subdevices: Vec<SubdeviceInfo>,
    pub parameters: Vec<ControllableParameter>,
    pub parameter_values: BTreeMap<String, ParamValue>,
    pub conflicting_processes: Vec<String>,
    pub active_conflicts: Vec<String>,
    pub status: DeviceStatus,
    pub frame_rate_target: Option<u32>,
    pub recent_logs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginLoadStatus {
    Loaded,
    Deferred(String),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDiagnostic {
    pub file_path: PathBuf,
    pub name: Option<String>,
    pub transport: PluginTransportKind,
    pub status: PluginLoadStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DaemonMetrics {
    pub actual_fps: f32,
    pub target_fps: u32,
    pub rss_bytes: u64,
    pub active_devices: usize,
    pub loaded_plugins: usize,
    pub deferred_plugins: usize,
    pub failed_plugins: usize,
    pub loaded_components: usize,
    pub paused: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hex_and_color_order_round_trip() {
        let c = Rgb::from_hex("#12aB34").unwrap();
        assert_eq!(c, Rgb::new(0x12, 0xab, 0x34));
        assert_eq!(c.to_hex(), "#12ab34");
        assert_eq!(ColorOrder::parse("grb").reorder(c), [0xab, 0x12, 0x34]);
        assert_eq!(ColorOrder::parse("BGR").reorder(c), [0x34, 0xab, 0x12]);
        assert_eq!(c.scale(0.5), Rgb::new(9, 86, 26));
    }

    #[test]
    fn component_def_deserializes_signalrgb_json() {
        let json = r#"{
            "ProductName": "Aerocool Duo 12",
            "DisplayName": "Aerocool Duo 12 - 16 LED",
            "Brand": "Aerocool",
            "Type": "Fan",
            "LedCount": 16,
            "Width": 8,
            "Height": 8,
            "LedMapping": [0, 1],
            "LedCoordinates": [[3, 0], [4, 0]],
            "LedNames": ["Led 1", "Led 2"]
        }"#;
        let def: ComponentDef = serde_json::from_str(json).unwrap();
        assert_eq!(def.label(), "Aerocool Duo 12 - 16 LED");
        assert_eq!(def.led_count, 16);
        assert_eq!(def.led_coordinates.len(), 2);
    }

    #[test]
    fn device_snapshot_round_trips_json() {
        let mut params = BTreeMap::new();
        params.insert("LightingMode".into(), ParamValue::String("Canvas".into()));
        params.insert("speed".into(), ParamValue::Number(5.0));
        params.insert("invert".into(), ParamValue::Bool(true));

        let snap = DeviceSnapshot {
            id: "hid:046d:c21c:0".into(),
            name: "Logitech G13".into(),
            plugin_name: "Logitech G13".into(),
            plugin_path: PathBuf::from("plugins/logitech_g13.js"),
            vendor_id: 0x046d,
            product_id: 0xc21c,
            device_type: "keyboard".into(),
            size: [1, 1],
            led_names: vec!["Full Zone".into()],
            led_positions: vec![[0.0, 0.0]],
            placement: LayoutPlacement::default(),
            channels: vec![],
            subdevices: vec![],
            parameters: vec![ControllableParameter {
                property: "LightingMode".into(),
                group: "lighting".into(),
                label: "Lighting Mode".into(),
                description: "Source".into(),
                param_type: "combobox".into(),
                min: None,
                max: None,
                values: vec!["Canvas".into(), "Forced".into()],
                default: Some(ParamValue::String("Canvas".into())),
            }],
            parameter_values: params,
            conflicting_processes: vec!["lghub.exe".into()],
            active_conflicts: vec![],
            status: DeviceStatus::Running,
            frame_rate_target: Some(30),
            recent_logs: vec![],
        };

        let encoded = serde_json::to_string(&snap).unwrap();
        let decoded: DeviceSnapshot = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, snap);
    }
}
