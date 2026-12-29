use crate::driver::{
    ChannelSpec, CoolingTelemetry, DeviceRuntimeContext, HardwareDriver, MatchedDriver,
    standard_rgb_parameters,
};
use crate::hid::{HidConnection, HidEndpointInfo};
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, ColorOrder, DeviceSnapshot, DeviceStatus, FanChannelSnapshot,
    FanControlMode, LayoutPlacement, Rgb, SensorKind, SensorReading,
};

pub const VENDOR_ID: u16 = 0x1B1C;
pub const PRODUCT_IDS: &[u16] = &[0x0C1C, 0x0C2A, 0x0C32];

const CMD_HEADER: u8 = 0x08;
const EP_FAN_SPEEDS: u8 = 0x17;
const EP_FAN_DUTY: u8 = 0x18;
const EP_LED_COUNT_4PIN: u8 = 0x1E;
const EP_PUMP_LED_COUNT: u8 = 0x20;
const EP_TEMPS: u8 = 0x21;
const EP_LED_DATA: u8 = 0x22;
const HANDLE_RGB: u8 = 0x00;
const HANDLE_COOLING: u8 = 0x01;
const FAN_CHANNELS: usize = 6;
const SLOT_LEDS_PER_PORT: usize = 34;
const MAX_LEDS: usize = 238;

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "corsair-commander-core".into(),
        name: "Corsair Commander Core / Core XT (RGB + Fans)".into(),
        vendor: "Corsair".into(),
        transport: "USB HID".into(),
        supports_fans: true,
        supported_pid_count: PRODUCT_IDS.len(),
    }
}

pub fn matches(ep: &HidEndpointInfo) -> bool {
    ep.vendor_id == VENDOR_ID
        && PRODUCT_IDS.contains(&ep.product_id)
        && ep.interface == 0
        && (ep.usage_page >= 0xFF00 || ep.usage_page == 0)
}

pub fn create(ep: &HidEndpointInfo, conn: Box<dyn HidConnection>) -> MatchedDriver {
    let model = match ep.product_id {
        0x0C2A => "Corsair Commander Core XT",
        0x0C32 => "Corsair Commander Core (Rev 2)",
        _ => "Corsair Commander Core",
    };

    MatchedDriver {
        driver: Box::new(CorsairCommanderCoreDriver {
            conn,
            ep: ep.clone(),
            model_name: model.into(),
            report_size: 97,
            pump_leds: 21,
            fan_duties: [None; FAN_CHANNELS],
            last_rpms: [None; FAN_CHANNELS],
        }),
        default_placement: LayoutPlacement {
            x: 160.0,
            y: 120.0,
            scale: 5.0,
            rotation_deg: 0.0,
            enabled: true,
        },
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec!["iCUE.exe".into(), "Corsair.Service.exe".into()],
    }
}

pub struct CorsairCommanderCoreDriver {
    conn: Box<dyn HidConnection>,
    ep: HidEndpointInfo,
    model_name: String,
    report_size: usize,
    pump_leds: usize,
    fan_duties: [Option<f32>; FAN_CHANNELS],
    last_rpms: [Option<u32>; FAN_CHANNELS],
}

impl CorsairCommanderCoreDriver {
    fn write_cmd(&mut self, payload: &[u8]) -> Result<()> {
        let mut pkt = Vec::with_capacity(2 + payload.len());
        pkt.push(0x00); // Report ID 0
        pkt.push(CMD_HEADER);
        pkt.extend_from_slice(payload);
        if self.conn.write_report(&pkt, self.report_size).is_err() && self.report_size == 97 {
            self.report_size = 65;
            self.conn.write_report(&pkt, self.report_size)?;
        }
        Ok(())
    }

    fn read_response(&mut self) -> Result<Vec<u8>> {
        let raw = self.conn.read_report(self.report_size, 80)?;
        if raw.is_empty() {
            return Ok(raw);
        }
        if raw.len() + 1 == self.report_size {
            let mut aligned = Vec::with_capacity(self.report_size);
            aligned.push(0x00);
            aligned.extend_from_slice(&raw);
            return Ok(aligned);
        }
        Ok(raw)
    }

    fn set_software_mode(&mut self, enabled: bool) -> Result<()> {
        let mode = if enabled { 0x02 } else { 0x01 };
        self.write_cmd(&[0x01, 0x03, 0x00, mode])?;
        let _ = self.read_response();
        Ok(())
    }

    fn close_handle(&mut self, handle: u8) {
        let _ = self.write_cmd(&[0x05, 0x01, handle]);
        let _ = self.read_response();
    }

    fn open_handle(&mut self, handle: u8, endpoint: u8) -> Result<()> {
        self.close_handle(handle);
        self.write_cmd(&[0x0D, handle, endpoint])?;
        let _ = self.read_response();
        Ok(())
    }

    fn read_endpoint_bytes(&mut self, endpoint: u8) -> Result<Vec<u8>> {
        self.open_handle(HANDLE_COOLING, endpoint)?;
        self.write_cmd(&[0x08, HANDLE_COOLING])?;
        let resp = self.read_response()?;
        self.close_handle(HANDLE_COOLING);
        Ok(resp)
    }

    /// Configure all 6 physical 4-pin RGB fan ports to QL (34-LED) stride grouping so
    /// each fan port always starts at a predictable 34-LED offset in the RGB stream.
    fn configure_34led_fan_ports(&mut self) -> Result<()> {
        let mut payload = vec![0x06, HANDLE_COOLING, 0x11, 0x00, 0x00, 0x00, 0x0D, 0x00, 0x07];
        for idx in 0..7u8 {
            payload.push(0x01);
            // Slot 0 = pump/header, slots 1..6 = 0x06 (QL 34-LED grouping)
            payload.push(if idx == 0 { 0x01 } else { 0x06 });
        }
        self.open_handle(HANDLE_COOLING, EP_LED_COUNT_4PIN)?;
        self.write_cmd(&payload)?;
        let _ = self.read_response();
        self.close_handle(HANDLE_COOLING);
        Ok(())
    }

    /// Query connected Capellix/LCD pump LED count from endpoint 0x20.
    fn detect_pump_leds(&mut self) -> usize {
        if let Ok(buf) = self.read_endpoint_bytes(EP_PUMP_LED_COUNT) {
            if buf.len() > 9 {
                let count = buf[9] as usize;
                if matches!(count, 16 | 21 | 24 | 29 | 33) {
                    return count;
                }
                if count == 0 {
                    return 0;
                }
            }
        }
        // Safe default for Capellix AIO on 0x0C1C (Core XT 0x0C2A has no pump header)
        if self.ep.product_id == 0x0C2A { 0 } else { 21 }
    }

    fn write_rgb_stream(&mut self, leds: &[Rgb]) -> Result<()> {
        let count = leds.len().min(MAX_LEDS);
        if count == 0 {
            return Ok(());
        }
        let mut rgb_bytes = Vec::with_capacity(count * 3);
        for c in &leds[..count] {
            rgb_bytes.extend_from_slice(&ColorOrder::Rgb.reorder(*c));
        }

        let total_len = (rgb_bytes.len() + 2) as u16;
        let max_first = self.report_size.saturating_sub(10);
        let first_take = rgb_bytes.len().min(max_first);

        let mut first = Vec::with_capacity(8 + first_take);
        first.extend_from_slice(&[
            0x06,
            HANDLE_RGB,
            (total_len & 0xFF) as u8,
            (total_len >> 8) as u8,
            0x00,
            0x00,
            0x12,
            0x00,
        ]);
        first.extend_from_slice(&rgb_bytes[..first_take]);
        self.write_cmd(&first)?;
        let _ = self.read_response();

        let mut offset = first_take;
        let max_cont = self.report_size.saturating_sub(4);
        while offset < rgb_bytes.len() {
            let take = (rgb_bytes.len() - offset).min(max_cont);
            let mut cont = Vec::with_capacity(2 + take);
            cont.extend_from_slice(&[0x07, HANDLE_RGB]);
            cont.extend_from_slice(&rgb_bytes[offset..offset + take]);
            self.write_cmd(&cont)?;
            let _ = self.read_response();
            offset += take;
        }
        Ok(())
    }

    fn push_fan_duties(&mut self) -> Result<()> {
        let mut entries = Vec::new();
        for (ch, duty_opt) in self.fan_duties.iter().enumerate() {
            if let Some(duty) = duty_opt {
                let d = duty.round().clamp(0.0, 100.0) as u16;
                entries.push(ch as u8);
                entries.push((d & 0xFF) as u8);
                entries.push((d >> 8) as u8);
            }
        }
        if entries.is_empty() {
            return Ok(());
        }
        let fan_count = (entries.len() / 3) as u8;
        let data_len = (1 + entries.len()) as u16;
        self.open_handle(HANDLE_COOLING, EP_FAN_DUTY)?;
        let mut payload = Vec::with_capacity(7 + entries.len());
        payload.extend_from_slice(&[
            0x06,
            HANDLE_COOLING,
            (data_len & 0xFF) as u8,
            (data_len >> 8) as u8,
            0x00,
            0x00,
            fan_count,
        ]);
        payload.extend_from_slice(&entries);
        self.write_cmd(&payload)?;
        let _ = self.read_response();
        self.close_handle(HANDLE_COOLING);
        Ok(())
    }

    /// Build the full hardware LED buffer: Pump LEDs followed by up to 6 fan ports,
    /// each strictly padded to 34 LEDs so Port 2 starts at offset +34, Port 3 at +68, etc.
    fn build_full_led_buffer(
        &self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
        override_color: Option<Rgb>,
    ) -> Vec<Rgb> {
        let mut leds = Vec::with_capacity(MAX_LEDS);

        // 1. Pump LEDs
        if self.pump_leds > 0 {
            if let Some(forced) = override_color.or_else(|| ctx.forced_color()) {
                leds.resize(self.pump_leds, forced.scale(brightness));
            } else {
                let sz = [8, 8];
                for i in 0..self.pump_leds {
                    let angle = (i as f32 / self.pump_leds as f32) * std::f32::consts::TAU;
                    let pos = [4.0 + 3.2 * angle.cos(), 4.0 + 3.2 * angle.sin()];
                    leds.push(frame.sample_device_led(&ctx.placement, sz, pos, brightness));
                }
            }
        }

        // 2. Each connected fan on "RGB Hub (Ports 1-6)" occupies a fixed 34-LED hardware slot
        let assigned = ctx
            .channel_components
            .get("RGB Hub (Ports 1-6)")
            .map(|v| v.as_slice())
            .unwrap_or(&[]);

        for (idx, comp_label) in assigned.iter().take(FAN_CHANNELS).enumerate() {
            let Some(comp) = ctx.component_catalog.get(comp_label) else {
                continue;
            };
            let sub_id = format!("channel:RGB Hub (Ports 1-6):{idx}");
            let pl = ctx
                .subdevice_placements
                .get(&sub_id)
                .unwrap_or(&ctx.placement);
            let sz = [comp.width.max(1), comp.height.max(1)];
            let count = (comp.led_count as usize).min(SLOT_LEDS_PER_PORT);

            for led_i in 0..count {
                let c = if let Some(forced) = override_color.or_else(|| ctx.forced_color()) {
                    forced.scale(brightness)
                } else {
                    let coord = comp
                        .led_coordinates
                        .get(led_i)
                        .copied()
                        .unwrap_or([led_i as f32, 0.0]);
                    frame.sample_device_led(pl, sz, coord, brightness)
                };
                leds.push(c);
            }
            // Zero-pad remainder of the 34-LED physical fan port slot
            for _ in count..SLOT_LEDS_PER_PORT {
                leds.push(Rgb::BLACK);
            }
        }

        leds.truncate(MAX_LEDS);
        leds
    }
}

impl HardwareDriver for CorsairCommanderCoreDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        self.conn.clear_read_buffer();
        self.set_software_mode(true)?;
        let _ = self.configure_34led_fan_ports();
        self.pump_leds = self.detect_pump_leds();
        self.open_handle(HANDLE_RGB, EP_LED_DATA)?;
        ctx.channel_specs = vec![ChannelSpec {
            name: "RGB Hub (Ports 1-6)".into(),
            max_leds: (FAN_CHANNELS * SLOT_LEDS_PER_PORT) as u32,
        }];
        ctx.log(format!(
            "{} initialized: {} pump LEDs, 6x34-LED RGB ports, 6 PWM fans ({}-byte reports)",
            self.model_name, self.pump_leds, self.report_size
        ));
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        let leds = self.build_full_led_buffer(frame, brightness, ctx, None);
        self.write_rgb_stream(&leds)
    }

    fn poll_cooling(&mut self, device_id: &str) -> CoolingTelemetry {
        let mut tel = CoolingTelemetry::default();

        if let Ok(buf) = self.read_endpoint_bytes(EP_TEMPS) {
            if buf.len() >= 10 {
                let count = (buf[6] as usize).min(2);
                for i in 0..count {
                    let base = 7 + i * 3;
                    if base + 2 < buf.len() && buf[base] == 0x00 {
                        let raw = u16::from_le_bytes([buf[base + 1], buf[base + 2]]);
                        let temp_c = raw as f32 / 10.0;
                        if (5.0..=110.0).contains(&temp_c) {
                            let label = if i == 0 {
                                format!("{} Coolant Temp", self.model_name)
                            } else {
                                format!("{} Temp Probe {}", self.model_name, i + 1)
                            };
                            tel.sensors.push(SensorReading {
                                id: format!("{device_id}:temp:{i}"),
                                name: label,
                                source: self.model_name.clone(),
                                kind: SensorKind::Temperature,
                                value: temp_c,
                                unit: "C".into(),
                                min_val: temp_c,
                                max_val: temp_c,
                                history: Vec::new(),
                            });
                        }
                    }
                }
            }
        }

        if let Ok(buf) = self.read_endpoint_bytes(EP_FAN_SPEEDS) {
            if buf.len() >= 9 {
                let count = (buf[6] as usize).min(FAN_CHANNELS);
                for i in 0..count {
                    let base = 7 + i * 2;
                    if base + 1 < buf.len() {
                        let rpm = u16::from_le_bytes([buf[base], buf[base + 1]]) as u32;
                        self.last_rpms[i] = (rpm > 0 && rpm < 12000).then_some(rpm);
                    }
                }
            }
        }

        for i in 0..FAN_CHANNELS {
            let default_label = if i == 0 && self.pump_leds > 0 {
                format!("{} Pump", self.model_name)
            } else {
                format!("{} Fan {}", self.model_name, i + 1)
            };
            tel.fans.push(FanChannelSnapshot {
                id: format!("{device_id}:fan:{i}"),
                device_id: device_id.to_string(),
                name: default_label,
                source: self.model_name.clone(),
                rpm: self.last_rpms[i],
                current_duty_pct: self.fan_duties[i],
                target_duty_pct: self.fan_duties[i],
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
        self.fan_duties[channel_idx] = duty_pct.map(|d| d.clamp(0.0, 100.0));
        if self.fan_duties.iter().all(|d| d.is_none()) {
            return Ok(());
        }
        self.push_fan_duties()
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let color = ctx.shutdown_color(suspending);
        let leds = self.build_full_led_buffer(&CanvasFrame::default(), 1.0, ctx, Some(color));
        let _ = self.write_rgb_stream(&leds);
        self.close_handle(HANDLE_RGB);
        self.fan_duties = [None; FAN_CHANNELS];
        let _ = self.set_software_mode(false);
        Ok(())
    }

    fn snapshot(
        &self,
        id: &str,
        ctx: &DeviceRuntimeContext,
        active_conflicts: Vec<String>,
        status: DeviceStatus,
    ) -> DeviceSnapshot {
        let led_positions: Vec<[f32; 2]> = (0..self.pump_leds)
            .map(|i| {
                let a = (i as f32 / self.pump_leds.max(1) as f32) * std::f32::consts::TAU;
                [4.0 + 3.2 * a.cos(), 4.0 + 3.2 * a.sin()]
            })
            .collect();
        let led_names = (1..=self.pump_leds)
            .map(|i| format!("Pump LED {i}"))
            .collect();
        DeviceSnapshot {
            id: id.to_string(),
            name: self.model_name.clone(),
            driver_name: "corsair-commander-core".into(),
            vendor: "Corsair".into(),
            vendor_id: self.ep.vendor_id,
            product_id: self.ep.product_id,
            device_type: "cooling_controller".into(),
            size: [8, 8],
            led_names,
            led_positions,
            placement: ctx.placement.clone(),
            channels: ctx.channel_infos(),
            subdevices: ctx.subdevice_infos(),
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec!["iCUE.exe".into(), "Corsair.Service.exe".into()],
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
    fn commander_core_pads_each_fan_port_to_34_leds_and_restores_hardware_mode() {
        let ep = HidEndpointInfo {
            path: "mock://corsair".into(),
            vendor_id: 0x1B1C,
            product_id: 0x0C1C,
            interface: 0,
            usage: 1,
            usage_page: 0xFF42,
            collection: 0,
            serial_number: None,
            product_string: None,
            manufacturer_string: None,
        };
        assert!(matches(&ep));
        let conn = MockHidConnection::new(ep.clone());
        let traffic = conn.traffic_handle();
        let mut matched = create(&ep, Box::new(conn));
        let mut ch_comps = BTreeMap::new();
        ch_comps.insert(
            "RGB Hub (Ports 1-6)".into(),
            vec![
                "ARGB Fan - 8 LED (Corsair SP/ML)".into(),
                "ARGB Fan - 8 LED (Corsair SP/ML)".into(),
                "ARGB Fan - 8 LED (Corsair SP/ML)".into(),
            ],
        );
        let mut ctx = DeviceRuntimeContext::new(
            matched.default_placement,
            BTreeMap::new(),
            ch_comps,
            matched.default_parameters,
            BTreeMap::new(),
        );
        matched.driver.initialize(&mut ctx).unwrap();
        let mut frame = CanvasFrame::default();
        frame.fill(Rgb::new(0, 128, 255));
        matched.driver.render(&frame, 1.0, &ctx).unwrap();
        matched.driver.shutdown(false, &ctx).unwrap();

        let writes = &traffic.lock().unwrap().writes;
        // Configured 34-LED port grouping on endpoint 0x1E
        assert!(writes.iter().any(|p| p[1..5] == [0x08, 0x0D, 0x01, 0x1E]));
        // Software mode entered and Hardware mode restored on shutdown
        assert!(writes.iter().any(|p| p[1..6] == [0x08, 0x01, 0x03, 0x00, 0x02]));
        assert!(writes.iter().any(|p| p[1..6] == [0x08, 0x01, 0x03, 0x00, 0x01]));
    }
}
