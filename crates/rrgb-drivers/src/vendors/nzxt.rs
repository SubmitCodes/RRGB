use crate::driver::{
    ChannelSpec, CoolingTelemetry, DeviceRuntimeContext, HardwareDriver, MatchedDriver,
    standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, ColorOrder, DeviceSnapshot, DeviceStatus, FanChannelSnapshot,
    FanControlMode, LayoutPlacement, Rgb,
};

pub const VENDOR_ID: u16 = 0x1E71;
pub const PRODUCT_IDS: &[u16] = &[0x2006, 0x2009, 0x200D, 0x2011];
const PACKET_SIZE: usize = 64;
const FAN_CHANNELS: usize = 3;

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "nzxt-smart-hub".into(),
        name: "NZXT Smart Device V2 / RGB & Fan Controller".into(),
        vendor: "NZXT".into(),
        transport: "USB HID".into(),
        supports_fans: true,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID && PRODUCT_IDS.contains(&ep.product_id) && ep.interface <= 0
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    MatchedDriver {
        driver: Box::new(NzxtHubDriver {
            conn,
            ep: ep.clone(),
            duties: [None; FAN_CHANNELS],
        }),
        default_placement: LayoutPlacement::default(),
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec!["NZXT CAM.exe".into()],
    }
}

pub struct NzxtHubDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
    duties: [Option<f32>; FAN_CHANNELS],
}

impl NzxtHubDriver {
    fn write_channel_leds(&mut self, channel_mask: u8, leds: &[Rgb]) -> Result<()> {
        let count = leds.len().min(40);
        if count == 0 {
            return Ok(());
        }
        let mut pkt = vec![0x22, 0x10, channel_mask, 0x00];
        for c in leds.iter().take(20) {
            pkt.extend_from_slice(&ColorOrder::Grb.reorder(*c));
        }
        self.conn.write_report(&pkt, PACKET_SIZE)?;
        if count > 20 {
            let mut pkt2 = vec![0x22, 0x11, channel_mask, 0x00];
            for c in leds[20..count].iter() {
                pkt2.extend_from_slice(&ColorOrder::Grb.reorder(*c));
            }
            self.conn.write_report(&pkt2, PACKET_SIZE)?;
        }
        self.conn
            .write_report(&[0x22, 0xA0, channel_mask, 0x00, 0x01], PACKET_SIZE)?;
        Ok(())
    }
}

impl HardwareDriver for NzxtHubDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        ctx.channel_specs = vec![
            ChannelSpec {
                name: "RGB Channel 1".into(),
                max_leds: 40,
            },
            ChannelSpec {
                name: "RGB Channel 2".into(),
                max_leds: 40,
            },
        ];
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        for (idx, mask) in [(1usize, 0x01u8), (2usize, 0x02u8)] {
            let leds = ctx.sample_channel_leds(&format!("RGB Channel {idx}"), frame, brightness, None);
            if !leds.is_empty() {
                self.write_channel_leds(mask, &leds)?;
            }
        }
        Ok(())
    }

    fn poll_cooling(&mut self, device_id: &str) -> CoolingTelemetry {
        let mut tel = CoolingTelemetry::default();
        for i in 0..FAN_CHANNELS {
            tel.fans.push(FanChannelSnapshot {
                id: format!("{device_id}:fan:{i}"),
                device_id: device_id.into(),
                name: format!("NZXT Fan {}", i + 1),
                source: "NZXT Hub".into(),
                rpm: None,
                current_duty_pct: self.duties[i],
                target_duty_pct: self.duties[i],
                mode: FanControlMode::Auto,
                controllable: true,
                active_sensor_name: None,
                active_sensor_temp: None,
                rpm_history: Vec::new(),
                calibrating: false,
                calibration_stage: None,
                settings: Default::default(),
            });
        }
        tel
    }

    fn apply_fan_duty(&mut self, channel_idx: usize, duty_pct: Option<f32>) -> Result<()> {
        if channel_idx >= FAN_CHANNELS {
            return Ok(());
        }
        self.duties[channel_idx] = duty_pct.map(|d| d.clamp(0.0, 100.0));
        let duty = self.duties[channel_idx].unwrap_or(50.0).round() as u8;
        let mask = 1u8 << channel_idx;
        let mut pkt = vec![0x62, 0x01, mask, 0x00, 0x00, 0x00];
        pkt[3 + channel_idx] = duty;
        self.conn.write_report(&pkt, PACKET_SIZE)?;
        Ok(())
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let c = ctx.shutdown_color(suspending);
        let _ = self.write_channel_leds(0x01, &vec![c; 20]);
        let _ = self.write_channel_leds(0x02, &vec![c; 20]);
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
            name: "NZXT RGB & Fan Controller".into(),
            driver_name: "nzxt-smart-hub".into(),
            vendor: "NZXT".into(),
            vendor_id: self.ep.vendor_id,
            product_id: self.ep.product_id,
            device_type: "cooling_controller".into(),
            size: [4, 4],
            led_names: vec![],
            led_positions: vec![],
            placement: ctx.placement.clone(),
            channels: ctx.channel_infos(),
            subdevices: ctx.subdevice_infos(),
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec!["NZXT CAM.exe".into()],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}
