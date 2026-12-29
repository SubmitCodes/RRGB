use crate::driver::{
    ChannelSpec, DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, ColorOrder, ControllableParameter, DeviceSnapshot,
    DeviceStatus, LayoutPlacement, ParamValue, Rgb,
};

pub const VENDOR_ID: u16 = 0x0B05;
pub const PRODUCT_IDS: &[u16] = &[
    0x1867, 0x1872, 0x1889, 0x18A3, 0x18A5, 0x18F3, 0x1939, 0x193F, 0x19AF, 0x1A52,
];

const PACKET_SIZE: usize = 65;
const CMD_PREFIX: u8 = 0xEC;
const CMD_SET_MODE: u8 = 0x35;
const CMD_DIRECT: u8 = 0x40;
const CMD_FIRMWARE: u8 = 0x82;
const CMD_CONFIG: u8 = 0xB0;

// ASUS Aura config table indices (0xEC 0xB0 response)
const CFG_ARGB_CHANNELS: usize = 6;
const CFG_MAINBOARD_TOTAL_LEDS: usize = 31;
const CFG_12V_HEADERS: usize = 33;

// In 0xEC 0x40 Direct Mode, mainboard + 12V headers live on direct channel 4 (commit 0x84),
// while 5V ARGB headers live on direct channels 0, 1, 2... (commit 0x80 | ch).
const DIRECT_MAINBOARD_CHANNEL: u8 = 0x04;

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "asus-aura-usb".into(),
        name: "ASUS Aura USB Motherboard & ARGB".into(),
        vendor: "ASUS".into(),
        transport: "USB HID".into(),
        supports_fans: false,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID
        && PRODUCT_IDS.contains(&ep.product_id)
        && (ep.usage_page >= 0xFF00 || ep.interface == -1 || ep.interface == 0 || ep.interface == 2)
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    let params = standard_rgb_parameters(vec![
        ControllableParameter {
            property: "MainboardOrder".into(),
            group: "lighting".into(),
            label: "Mainboard Color Order".into(),
            description: "RGB byte order for onboard motherboard zones (ROG logo / VRM)".into(),
            param_type: "combobox".into(),
            min: None,
            max: None,
            values: vec![
                "RGB".into(),
                "GRB".into(),
                "BGR".into(),
                "RBG".into(),
                "BRG".into(),
                "GBR".into(),
            ],
            default: Some(ParamValue::String("RGB".into())),
        },
        ControllableParameter {
            property: "ArgbOrder".into(),
            group: "lighting".into(),
            label: "ARGB Header Color Order".into(),
            description: "RGB byte order for 5V addressable headers".into(),
            param_type: "combobox".into(),
            min: None,
            max: None,
            values: vec![
                "RGB".into(),
                "GRB".into(),
                "BGR".into(),
                "RBG".into(),
                "BRG".into(),
                "GBR".into(),
            ],
            default: Some(ParamValue::String("RGB".into())),
        },
    ]);

    MatchedDriver {
        driver: Box::new(AsusAuraDriver {
            conn,
            ep: ep.clone(),
            firmware: String::new(),
            mainboard_leds: 4,
            rgb_12v_headers: 1,
            argb_channels: 3,
        }),
        default_placement: LayoutPlacement {
            x: 160.0,
            y: 95.0,
            scale: 7.0,
            rotation_deg: 0.0,
            enabled: true,
        },
        default_parameters: params,
        conflicting_processes: vec![
            "LightingService.exe".into(),
            "ArmouryCrate.exe".into(),
            "AuraService.exe".into(),
        ],
    }
}

pub struct AsusAuraDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
    firmware: String,
    mainboard_leds: usize,
    rgb_12v_headers: usize,
    argb_channels: usize,
}

impl AsusAuraDriver {
    fn set_channel_direct(&mut self, mode_channel: u8) -> Result<()> {
        self.conn.write_report(
            &[CMD_PREFIX, CMD_SET_MODE, mode_channel, 0x00, 0x00, 0xFF],
            PACKET_SIZE,
        )?;
        Ok(())
    }

    fn send_direct_channel(
        &mut self,
        direct_channel: u8,
        leds: &[Rgb],
        order: ColorOrder,
    ) -> Result<()> {
        if leds.is_empty() {
            return Ok(());
        }
        let mut offset = 0usize;
        while offset < leds.len() {
            let chunk = (leds.len() - offset).min(20);
            let mut pkt = Vec::with_capacity(5 + chunk * 3);
            pkt.extend_from_slice(&[
                CMD_PREFIX,
                CMD_DIRECT,
                direct_channel,
                offset as u8,
                chunk as u8,
            ]);
            for c in &leds[offset..offset + chunk] {
                pkt.extend_from_slice(&order.reorder(*c));
            }
            self.conn.write_report(&pkt, PACKET_SIZE)?;
            offset += chunk;
        }
        self.conn
            .write_report(&[CMD_PREFIX, CMD_DIRECT, 0x80 | direct_channel], PACKET_SIZE)?;
        Ok(())
    }

    fn total_mainboard_and_12v_leds(&self) -> usize {
        (self.mainboard_leds + self.rgb_12v_headers).max(1)
    }

    fn mainboard_positions(&self) -> Vec<[f32; 2]> {
        (0..self.total_mainboard_and_12v_leds())
            .map(|i| [i as f32, 0.0])
            .collect()
    }
}

impl HardwareDriver for AsusAuraDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        self.conn.clear_read_buffer();

        // Query firmware version
        let _ = self.conn.write_report(&[CMD_PREFIX, CMD_FIRMWARE], PACKET_SIZE);
        if let Ok(fw) = self.conn.read_report(PACKET_SIZE, 100) {
            if fw.len() > 2 && fw[0] == CMD_PREFIX && fw[1] == 0x02 {
                let s: String = fw[2..]
                    .iter()
                    .take_while(|&&b| b != 0)
                    .map(|&b| b as char)
                    .collect();
                let trimmed = s.trim().to_string();
                if !trimmed.is_empty() {
                    self.firmware = trimmed.clone();
                    ctx.log(format!("ASUS Aura firmware: {trimmed}"));
                }
            }
        }

        // Query hardware config table (0xEC 0xB0)
        let _ = self.conn.write_report(&[CMD_PREFIX, CMD_CONFIG], PACKET_SIZE);
        if let Ok(cfg) = self.conn.read_report(PACKET_SIZE, 100) {
            if cfg.len() > CFG_12V_HEADERS && cfg[0] == CMD_PREFIX && cfg[1] == 0x30 {
                let argb = (cfg[CFG_ARGB_CHANNELS] as usize).min(6);
                let total_mb = (cfg[CFG_MAINBOARD_TOTAL_LEDS] as usize).min(20);
                let headers_12v = (cfg[CFG_12V_HEADERS] as usize).min(4);
                let onboard = total_mb.saturating_sub(headers_12v).max(1);

                self.argb_channels = argb.max(1);
                self.mainboard_leds = onboard;
                self.rgb_12v_headers = headers_12v;
                ctx.log(format!(
                    "Config table parsed: {} onboard LEDs, {} 12V headers, {} ARGB headers",
                    self.mainboard_leds, self.rgb_12v_headers, self.argb_channels
                ));
            }
        }

        // Disable Gen2 auto-mode so Gen1 direct per-LED frames work cleanly
        let _ = self
            .conn
            .write_report(&[CMD_PREFIX, 0x52, 0x53, 0x00, 0x01], PACKET_SIZE);

        // SetMode channel 0 = Mainboard + 12V, channels 1..=argb_channels = 5V ARGB headers
        self.set_channel_direct(0)?;
        ctx.channel_specs.clear();
        for ch in 1..=self.argb_channels {
            self.set_channel_direct(ch as u8)?;
            ctx.channel_specs.push(ChannelSpec {
                name: format!("ARGB Header {ch}"),
                max_leds: 120,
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
        let mb_order = ctx.color_order("MainboardOrder", ColorOrder::Rgb);
        let argb_order = ctx.color_order("ArgbOrder", ColorOrder::Rgb);
        let total_mb = self.total_mainboard_and_12v_leds();
        let size = [total_mb as u32, 1];

        let mb_leds: Vec<Rgb> = if let Some(forced) = ctx.forced_color() {
            vec![forced.scale(brightness); total_mb]
        } else {
            self.mainboard_positions()
                .into_iter()
                .map(|pos| frame.sample_device_led(&ctx.placement, size, pos, brightness))
                .collect()
        };
        // Mainboard onboard LEDs (ROG Eye / VRM) + 12V headers live on direct channel 4 (commit 0x84)
        self.send_direct_channel(DIRECT_MAINBOARD_CHANNEL, &mb_leds, mb_order)?;

        // 5V ARGB headers live on direct channels 0, 1, 2... (commit 0x80 | ch)
        for ch in 0..self.argb_channels {
            let name = format!("ARGB Header {}", ch + 1);
            let leds = ctx.sample_channel_leds(&name, frame, brightness, None);
            if !leds.is_empty() {
                self.send_direct_channel(ch as u8, &leds, argb_order)?;
            }
        }
        Ok(())
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let color = ctx.shutdown_color(suspending);
        let mb_order = ctx.color_order("MainboardOrder", ColorOrder::Rgb);
        let argb_order = ctx.color_order("ArgbOrder", ColorOrder::Rgb);
        let _ = self.send_direct_channel(
            DIRECT_MAINBOARD_CHANNEL,
            &vec![color; self.total_mainboard_and_12v_leds()],
            mb_order,
        );
        for ch in 0..self.argb_channels {
            let name = format!("ARGB Header {}", ch + 1);
            let count = ctx.channel_led_count(&name) as usize;
            if count > 0 {
                let _ = self.send_direct_channel(ch as u8, &vec![color; count], argb_order);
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
        let led_positions = self.mainboard_positions();
        let mut led_names: Vec<String> = (1..=self.mainboard_leds)
            .map(|i| format!("Onboard Zone {i}"))
            .collect();
        for i in 1..=self.rgb_12v_headers {
            led_names.push(format!("12V RGB Header {i}"));
        }
        let name = if self.firmware.is_empty() {
            "ASUS Aura Motherboard".into()
        } else {
            format!("ASUS Aura Motherboard ({})", self.firmware)
        };
        DeviceSnapshot {
            id: id.to_string(),
            name,
            driver_name: "asus-aura-usb".into(),
            vendor: "ASUS".into(),
            vendor_id: self.ep.vendor_id,
            product_id: self.ep.product_id,
            device_type: "motherboard".into(),
            size: [self.total_mainboard_and_12v_leds() as u32, 1],
            led_names,
            led_positions,
            placement: ctx.placement.clone(),
            channels: ctx.channel_infos(),
            subdevices: ctx.subdevice_infos(),
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec![
                "LightingService.exe".into(),
                "ArmouryCrate.exe".into(),
            ],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::MockHidConnection;
    use std::collections::BTreeMap;

    #[test]
    fn asus_aura_streams_mainboard_rog_eye_on_direct_channel_4() {
        let ep = HidEndpointInfo {
            path: "mock://asus".into(),
            vendor_id: 0x0B05,
            product_id: 0x19AF,
            interface: 2,
            usage: 0x0001,
            usage_page: 0xFF72,
            collection: 0,
            serial_number: None,
            product_string: None,
            manufacturer_string: None,
        };
        assert!(matches(&ep));
        let conn = MockHidConnection::new(ep.clone());
        let traffic = conn.traffic_handle();
        let mut matched = create(&ep, Box::new(conn));
        let mut ctx = DeviceRuntimeContext::new(
            matched.default_placement,
            BTreeMap::new(),
            BTreeMap::new(),
            matched.default_parameters,
            BTreeMap::new(),
        );
        matched.driver.initialize(&mut ctx).unwrap();

        let mut frame = CanvasFrame::default();
        frame.fill(Rgb::new(10, 20, 30));
        matched.driver.render(&frame, 1.0, &ctx).unwrap();

        let writes = &traffic.lock().unwrap().writes;
        // Mainboard onboard LEDs (ROG Eye) MUST target direct channel 0x04 and commit 0x84
        assert!(writes
            .iter()
            .any(|p| p[0] == 0xEC && p[1] == 0x40 && p[2] == 0x04 && p[5..8] == [10, 20, 30]));
        assert!(writes.iter().any(|p| p[0] == 0xEC && p[1] == 0x40 && p[2] == 0x84));
    }
}
