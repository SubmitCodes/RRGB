use crate::driver::{
    DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{BuiltInDriverInfo, CanvasFrame, DeviceSnapshot, DeviceStatus, LayoutPlacement, Rgb};

pub const VENDOR_ID: u16 = 0x046D;
pub const PRODUCT_IDS: &[u16] = &[
    0xC084, 0xC08B, 0xC08C, 0xC08D, 0xC092, 0xC093, 0xC336, 0xC339, 0xC33C, 0xC33F,
];

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "logitech-lightsync".into(),
        name: "Logitech Lightsync HID++ Peripherals".into(),
        vendor: "Logitech".into(),
        transport: "USB HID".into(),
        supports_fans: false,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID
        && PRODUCT_IDS.contains(&ep.product_id)
        && ep.usage_page == 0xFF00
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    let name = ep
        .product_string
        .clone()
        .unwrap_or_else(|| format!("Logitech G {:04X}", ep.product_id));
    MatchedDriver {
        driver: Box::new(LogitechDriver {
            conn,
            ep: ep.clone(),
            name,
        }),
        default_placement: LayoutPlacement {
            x: 245.0,
            y: 135.0,
            scale: 5.0,
            rotation_deg: 0.0,
            enabled: true,
        },
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec!["lghub.exe".into(), "lghub_agent.exe".into()],
    }
}

pub struct LogitechDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
    name: String,
}

impl LogitechDriver {
    fn send_color(&mut self, color: Rgb) -> Result<()> {
        // HID++ 2.0 long report (20 bytes) RGB effect static command
        let pkt = [
            0x11, 0xFF, 0x0E, 0x3C, 0x00, 0x01, color.r, color.g, color.b, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        self.conn.write_report(&pkt, 20)?;
        Ok(())
    }
}

impl HardwareDriver for LogitechDriver {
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
        self.send_color(color)
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let _ = self.send_color(ctx.shutdown_color(suspending));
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
            driver_name: "logitech-lightsync".into(),
            vendor: "Logitech".into(),
            vendor_id: self.ep.vendor_id,
            product_id: self.ep.product_id,
            device_type: "peripheral".into(),
            size: [1, 1],
            led_names: vec!["Lightsync Zone".into()],
            led_positions: vec![[0.0, 0.0]],
            placement: ctx.placement.clone(),
            channels: vec![],
            subdevices: vec![],
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec!["lghub.exe".into()],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}
