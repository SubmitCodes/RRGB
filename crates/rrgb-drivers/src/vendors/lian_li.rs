use crate::driver::{
    ChannelSpec, DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, ColorOrder, DeviceSnapshot, DeviceStatus, LayoutPlacement, Rgb,
};

pub const VENDOR_ID: u16 = 0x0CF2;
pub const PRODUCT_IDS: &[u16] = &[0xA100, 0xA101, 0xA102, 0xA200];

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "lian-li-unifan".into(),
        name: "Lian Li Uni Fan SL / AL / SL-Infinity / Strimer".into(),
        vendor: "Lian Li".into(),
        transport: "USB HID".into(),
        supports_fans: false,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID && PRODUCT_IDS.contains(&ep.product_id) && ep.interface <= 0
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    MatchedDriver {
        driver: Box::new(LianLiDriver {
            conn,
            ep: ep.clone(),
        }),
        default_placement: LayoutPlacement::default(),
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec!["L-Connect 3.exe".into()],
    }
}

pub struct LianLiDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
}

impl LianLiDriver {
    fn write_channel(&mut self, ch: u8, leds: &[Rgb]) -> Result<()> {
        if leds.is_empty() {
            return Ok(());
        }
        let mut pkt = vec![0xE0, 0x30 + ch];
        for c in leds.iter().take(64) {
            pkt.extend_from_slice(&ColorOrder::Rbg.reorder(*c));
        }
        self.conn.write_report(&pkt, 353)?;
        self.conn
            .write_report(&[0xE0, 0x10 + ch, 0x01, 0x00, 0x00, 0x00], 65)?;
        Ok(())
    }
}

impl HardwareDriver for LianLiDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        ctx.channel_specs = (1..=4)
            .map(|i| ChannelSpec {
                name: format!("Port {i}"),
                max_leds: 64,
            })
            .collect();
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        for ch in 0..4u8 {
            let leds = ctx.sample_channel_leds(&format!("Port {}", ch + 1), frame, brightness, None);
            if !leds.is_empty() {
                self.write_channel(ch, &leds)?;
            }
        }
        Ok(())
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let c = ctx.shutdown_color(suspending);
        for ch in 0..4u8 {
            let n = ctx.channel_led_count(&format!("Port {}", ch + 1)) as usize;
            if n > 0 {
                let _ = self.write_channel(ch, &vec![c; n]);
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
            name: "Lian Li Uni Fan Controller".into(),
            driver_name: "lian-li-unifan".into(),
            vendor: "Lian Li".into(),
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
            conflicting_processes: vec!["L-Connect 3.exe".into()],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}
