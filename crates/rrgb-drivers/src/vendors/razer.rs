use crate::driver::{
    DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{BuiltInDriverInfo, CanvasFrame, DeviceSnapshot, DeviceStatus, LayoutPlacement, Rgb};

pub const VENDOR_ID: u16 = 0x1532;
pub const PRODUCT_IDS: &[u16] = &[
    0x0078, 0x007A, 0x007C, 0x0084, 0x0085, 0x0088, 0x0098, 0x0099, 0x00B6, 0x0226, 0x024E,
    0x0257, 0x026B, 0x0C00, 0x0C01,
];

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "razer-chroma".into(),
        name: "Razer Chroma Peripherals (90-byte Protocol)".into(),
        vendor: "Razer".into(),
        transport: "USB HID".into(),
        supports_fans: false,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID && PRODUCT_IDS.contains(&ep.product_id) && ep.interface <= 0
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    let name = ep
        .product_string
        .clone()
        .unwrap_or_else(|| format!("Razer Device {:04X}", ep.product_id));
    MatchedDriver {
        driver: Box::new(RazerChromaDriver {
            conn,
            ep: ep.clone(),
            name,
        }),
        default_placement: LayoutPlacement {
            x: 240.0,
            y: 145.0,
            scale: 6.0,
            rotation_deg: 0.0,
            enabled: true,
        },
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec!["Razer Synapse 3.exe".into(), "RazerCentralService.exe".into()],
    }
}

pub struct RazerChromaDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
    name: String,
}

impl RazerChromaDriver {
    fn build_static_report(color: Rgb) -> [u8; 91] {
        // 1-byte report ID (0x00) + 90-byte Razer Chroma command packet with XOR CRC at byte 88
        let mut pkt = [0u8; 91];
        pkt[0] = 0x00; // Report ID
        pkt[2] = 0x1F; // Transaction ID
        pkt[6] = 0x09; // Data size
        pkt[7] = 0x0F; // Command class: extended matrix
        pkt[8] = 0x02; // Command ID: set effect
        pkt[9] = 0x01; // Varstore
        pkt[10] = 0x00; // LED ID
        pkt[11] = 0x01; // Static effect
        pkt[14] = 0x01; // 1 RGB triplet
        pkt[15] = color.r;
        pkt[16] = color.g;
        pkt[17] = color.b;
        let mut crc = 0u8;
        for b in &pkt[3..89] {
            crc ^= *b;
        }
        pkt[89] = crc;
        pkt
    }
}

impl HardwareDriver for RazerChromaDriver {
    fn initialize(&mut self, _ctx: &mut DeviceRuntimeContext) -> Result<()> {
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        let color = ctx
            .forced_color()
            .map(|c| c.scale(brightness))
            .unwrap_or_else(|| frame.sample_device_led(&ctx.placement, [1, 1], [0.0, 0.0], brightness));
        let pkt = Self::build_static_report(color);
        self.conn.send_feature_report(&pkt, 91)
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let pkt = Self::build_static_report(ctx.shutdown_color(suspending));
        let _ = self.conn.send_feature_report(&pkt, 91);
        Ok(())
    }

    fn snapshot(
        &self,
        id: &str,
        ctx: &DeviceRuntimeContext,
        active_conflicts: Vec<String>,
        status: DeviceStatus,
    ) -> DeviceSnapshot {
        DeviceSnapshot {
            id: id.into(),
            name: self.name.clone(),
            driver_name: "razer-chroma".into(),
            vendor: "Razer".into(),
            vendor_id: self.ep.vendor_id,
            product_id: self.ep.product_id,
            device_type: "peripheral".into(),
            size: [1, 1],
            led_names: vec!["Chroma Zone".into()],
            led_positions: vec![[0.0, 0.0]],
            placement: ctx.placement.clone(),
            channels: vec![],
            subdevices: vec![],
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec!["Razer Synapse 3.exe".into()],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}
