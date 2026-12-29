use crate::driver::{
    ChannelSpec, DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, DeviceSnapshot, DeviceStatus, LayoutPlacement, Rgb,
};

pub const VENDOR_ID: u16 = 0x1B1C;
pub const PRODUCT_IDS: &[u16] = &[0x0C0B, 0x0C10, 0x0C1A];
const PACKET_SIZE: usize = 65;

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "corsair-lighting-node".into(),
        name: "Corsair Lighting Node Pro / Core / Commander Pro".into(),
        vendor: "Corsair".into(),
        transport: "USB HID".into(),
        supports_fans: false,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID && PRODUCT_IDS.contains(&ep.product_id) && ep.interface <= 0
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    let name = match ep.product_id {
        0x0C0B => "Corsair Lighting Node Pro",
        0x0C10 => "Corsair Commander Pro",
        _ => "Corsair Lighting Node Core",
    };
    let channels = if ep.product_id == 0x0C1A { 1 } else { 2 };
    MatchedDriver {
        driver: Box::new(CorsairNodeDriver {
            conn,
            ep: ep.clone(),
            name: name.into(),
            channel_count: channels,
        }),
        default_placement: LayoutPlacement::default(),
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec!["iCUE.exe".into()],
    }
}

pub struct CorsairNodeDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
    name: String,
    channel_count: usize,
}

impl CorsairNodeDriver {
    fn write_channel(&mut self, ch: u8, leds: &[Rgb]) -> Result<()> {
        if leds.is_empty() {
            return Ok(());
        }
        // Standard Corsair legacy channel protocol sends R, G, B planes (50 LEDs per packet)
        for plane in 0..3u8 {
            let mut offset = 0usize;
            while offset < leds.len() {
                let count = (leds.len() - offset).min(50);
                let mut pkt = vec![0x00, 0x32, ch, offset as u8, count as u8, plane];
                for c in &leds[offset..offset + count] {
                    pkt.push(match plane {
                        0 => c.r,
                        1 => c.g,
                        _ => c.b,
                    });
                }
                self.conn.write_report(&pkt, PACKET_SIZE)?;
                offset += count;
            }
        }
        self.conn.write_report(&[0x00, 0x33, 0xFF], PACKET_SIZE)?;
        Ok(())
    }
}

impl HardwareDriver for CorsairNodeDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        ctx.channel_specs.clear();
        for ch in 0..self.channel_count {
            let _ = self
                .conn
                .write_report(&[0x00, 0x37, ch as u8], PACKET_SIZE);
            let _ = self
                .conn
                .write_report(&[0x00, 0x38, ch as u8, 0x02], PACKET_SIZE);
            ctx.channel_specs.push(ChannelSpec {
                name: format!("Channel {}", ch + 1),
                max_leds: 204,
            });
        }
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        for ch in 0..self.channel_count {
            let name = format!("Channel {}", ch + 1);
            let leds = ctx.sample_channel_leds(&name, frame, brightness, None);
            if !leds.is_empty() {
                self.write_channel(ch as u8, &leds)?;
            }
        }
        Ok(())
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let c = ctx.shutdown_color(suspending);
        for ch in 0..self.channel_count {
            let name = format!("Channel {}", ch + 1);
            let n = ctx.channel_led_count(&name) as usize;
            if n > 0 {
                let _ = self.write_channel(ch as u8, &vec![c; n]);
            }
        }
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
            driver_name: "corsair-lighting-node".into(),
            vendor: "Corsair".into(),
            vendor_id: self.ep.vendor_id,
            product_id: self.ep.product_id,
            device_type: "lightingcontroller".into(),
            size: [4, 4],
            led_names: vec![],
            led_positions: vec![],
            placement: ctx.placement.clone(),
            channels: ctx.channel_infos(),
            subdevices: ctx.subdevice_infos(),
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec!["iCUE.exe".into()],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}
