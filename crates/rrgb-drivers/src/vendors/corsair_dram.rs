//! Native Corsair DRAM RGB driver over SMBus (PawnIO).
//!
//! Ported from OpenRGB's `CorsairDRAMController` (GPL-2.0-or-later -> GPL-3.0-or-later).
//! Covers Corsair Vengeance RGB Pro DDR4 (`CMW*`), Pro SL DDR4 (`CMH*`), RS DDR4,
//! Dominator Platinum/Titanium DDR4/DDR5, and Vengeance RGB DDR5.

use crate::driver::{
    DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use crate::smbus::SmbusInterface;
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, DeviceSnapshot, DeviceStatus, LayoutPlacement, Rgb,
};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const CORSAIR_VID: u16 = 0x1B1C;

const REG_RESET_BUFFER: u8 = 0x0B;
const REG_SET_BINARY_DATA: u8 = 0x20;
const REG_BINARY_START: u8 = 0x21;
const REG_STATUS: u8 = 0x30;
const REG_COLOR_BUFFER_BLOCK_1: u8 = 0x31;
const REG_COLOR_BUFFER_BLOCK_2: u8 = 0x32;
const REG_GET_BINARY_DATA: u8 = 0x40;
const REG_GET_CHECKSUM: u8 = 0x42;
const REG_GET_DEVICE_INFO: u8 = 0x61;
const REG_WRITE_CONFIGURATION: u8 = 0x82;
const ID_COLOR_DATA: u8 = 2;

const MIN_FRAME_INTERVAL: Duration = Duration::from_millis(66); // ~15 Hz SMBus cadence

#[derive(Debug, Clone, Copy)]
struct CorsairDramModel {
    name: &'static str,
    pids: &'static [u16],
    led_count: usize,
    reverse: bool,
}

const CORSAIR_DRAM_MODELS: &[CorsairDramModel] = &[
    CorsairDramModel {
        name: "Corsair Vengeance RGB Pro DDR4",
        pids: &[0x0100, 0x0101],
        led_count: 10,
        reverse: false,
    },
    CorsairDramModel {
        name: "Corsair Dominator Platinum RGB DDR4",
        pids: &[0x0200, 0x0201],
        led_count: 12,
        reverse: true,
    },
    CorsairDramModel {
        name: "Corsair Vengeance RGB Pro SL DDR4",
        pids: &[0x0300, 0x0301],
        led_count: 10,
        reverse: false,
    },
    CorsairDramModel {
        name: "Corsair Vengeance RGB RS DDR4",
        pids: &[0x0400, 0x0401],
        led_count: 6,
        reverse: false,
    },
    CorsairDramModel {
        name: "Corsair Dominator Platinum RGB DDR5",
        pids: &[0x0600, 0x0601],
        led_count: 12,
        reverse: true,
    },
    CorsairDramModel {
        name: "Corsair Dominator Titanium RGB DDR5",
        pids: &[0x0800, 0x0801, 0x0810, 0x0811],
        led_count: 12,
        reverse: true,
    },
    CorsairDramModel {
        name: "Corsair Vengeance RGB DDR5",
        pids: &[0x0700, 0x0701, 0x0900, 0x0901, 0x0910, 0x0911],
        led_count: 10,
        reverse: false,
    },
    CorsairDramModel {
        name: "Corsair Vengeance RGB RS DDR5",
        pids: &[0x0B00, 0x0B01],
        led_count: 6,
        reverse: false,
    },
];

pub struct DiscoveredCorsairDram {
    pub id: String,
    pub matched: MatchedDriver,
}

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "corsair-dram-smbus".into(),
        name: "Corsair Vengeance & Dominator RGB RAM".into(),
        vendor: "Corsair".into(),
        transport: "SMBus (PawnIO)".into(),
        supports_fans: false,
        supported_pid_count: 20,
    }
}

/// Standard SMBus CRC-8 (polynomial 0x07, init 0x00, non-reflected).
pub fn crc8_smbus(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            if (crc & 0x80) != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn test_corsair_dram_addr(bus: &dyn SmbusInterface, addr: u8) -> bool {
    let Ok(r43) = bus.read_byte_data(addr, 0x43) else {
        return false;
    };
    if !matches!(r43, 0x1A | 0x1B | 0x1C) {
        return false;
    }
    let Ok(r44) = bus.read_byte_data(addr, 0x44) else {
        return false;
    };
    matches!(r44, 0x01 | 0x03 | 0x04)
}

fn read_device_info(bus: &dyn SmbusInterface, addr: u8) -> (u16, u16, String, u8, CorsairDramModel) {
    let mut info = [0u8; 32];
    let _ = bus.write_byte_data(addr, REG_GET_DEVICE_INFO, 0x00);
    let _ = bus.write_byte_data(addr, REG_BINARY_START, 0x00);
    for slot in &mut info {
        if let Ok(b) = bus.read_byte_data(addr, REG_GET_BINARY_DATA) {
            *slot = b;
        }
    }
    let _ = bus.read_byte_data(addr, REG_GET_CHECKSUM);

    let vid = u16::from_le_bytes([info[0], info[1]]);
    let pid = u16::from_le_bytes([info[2], info[3]]);
    let fw = format!(
        "{}.{}.{}",
        info[9],
        info[8],
        u16::from_le_bytes([info[10], info[11]])
    );
    let protocol_ver = info[28];

    let model = CORSAIR_DRAM_MODELS
        .iter()
        .copied()
        .find(|m| m.pids.contains(&pid))
        .unwrap_or(CORSAIR_DRAM_MODELS[0]);

    (
        if vid == 0 { CORSAIR_VID } else { vid },
        pid,
        fw,
        protocol_ver,
        model,
    )
}

/// Probes all supplied SMBus host controllers for Corsair RGB DRAM sticks.
pub fn discover_corsair_dram(buses: &[Arc<dyn SmbusInterface>]) -> Vec<DiscoveredCorsairDram> {
    let mut out = Vec::new();
    let mut slot_counter = 0usize;

    let mut addrs: Vec<u8> = (0x58..=0x5F).collect();
    addrs.extend(0x18..=0x1F);

    for (bus_idx, bus) in buses.iter().enumerate() {
        for &addr in &addrs {
            if test_corsair_dram_addr(bus.as_ref(), addr) {
                let (vid, pid, fw, protocol_ver, model) = read_device_info(bus.as_ref(), addr);
                slot_counter += 1;
                let id = format!("smbus:corsair-dram:{bus_idx}:{addr:02x}");
                let name = format!("{} (Slot {})", model.name, slot_counter);
                let driver = CorsairDramDriver {
                    bus: Arc::clone(bus),
                    addr,
                    vid,
                    pid,
                    name,
                    firmware: fw,
                    protocol_version: protocol_ver,
                    led_count: model.led_count,
                    reverse: model.reverse,
                    use_word_fallback: false,
                    last_sent: Vec::new(),
                    last_write: Instant::now() - Duration::from_secs(1),
                };

                let placement = LayoutPlacement {
                    x: (210.0 + (slot_counter as f32 - 1.0) * 18.0).min(300.0),
                    y: 72.0,
                    scale: 5.5,
                    rotation_deg: 0.0,
                    enabled: true,
                };

                out.push(DiscoveredCorsairDram {
                    id,
                    matched: MatchedDriver {
                        driver: Box::new(driver),
                        default_placement: placement,
                        default_parameters: standard_rgb_parameters(vec![]),
                        conflicting_processes: vec![
                            "iCUE.exe".into(),
                            "Corsair.Service.exe".into(),
                            "SignalRgb.exe".into(),
                        ],
                    },
                });
            }
            thread::sleep(Duration::from_millis(6));
        }
    }

    out
}

pub struct CorsairDramDriver {
    bus: Arc<dyn SmbusInterface>,
    addr: u8,
    vid: u16,
    pid: u16,
    name: String,
    firmware: String,
    protocol_version: u8,
    led_count: usize,
    reverse: bool,
    use_word_fallback: bool,
    last_sent: Vec<Rgb>,
    last_write: Instant,
}

impl CorsairDramDriver {
    fn build_direct_packet(&self, colors: &[Rgb]) -> Vec<u8> {
        let packet_size = self.led_count * 3 + 2;
        let mut pkt = vec![0u8; packet_size];
        pkt[0] = self.led_count as u8;
        for i in 0..self.led_count {
            let src_idx = if self.reverse {
                self.led_count - 1 - i
            } else {
                i
            };
            let c = colors.get(src_idx).copied().unwrap_or(Rgb::BLACK);
            let off = i * 3 + 1;
            pkt[off] = c.r;
            pkt[off + 1] = c.g;
            pkt[off + 2] = c.b;
        }
        pkt[packet_size - 1] = crc8_smbus(&pkt[..packet_size - 1]);
        pkt
    }

    fn send_word_fallback(&self, pkt: &[u8]) -> Result<()> {
        let mut idx = 0usize;
        while idx < pkt.len() {
            let mut reg0: u8 = if idx == 0 { 0x90 } else { 0xA0 };
            let mut reg1: u8 = 0x00;
            let mut word0: u16 = pkt[idx] as u16;
            idx += 1;

            if idx < pkt.len() {
                word0 |= (pkt[idx] as u16) << 8;
                idx += 1;
            }
            if idx < pkt.len() {
                reg1 = 0xA0;
                reg0 |= pkt[idx] & 0x0F;
                reg1 |= (pkt[idx] & 0xF0) >> 4;
                idx += 1;
            }
            let mut word1: u16 = 0;
            if idx < pkt.len() {
                word1 = pkt[idx] as u16;
                idx += 1;
            }
            if idx < pkt.len() {
                word1 |= (pkt[idx] as u16) << 8;
                idx += 1;
            }
            self.bus.write_word_data(self.addr, reg0, word0)?;
            if reg1 > 0 {
                self.bus.write_word_data(self.addr, reg1, word1)?;
            }
        }
        Ok(())
    }

    fn wait_ready(&self) {
        for _ in 0..5 {
            if let Ok(st) = self.bus.read_byte_data(self.addr, REG_STATUS) {
                if (st & 0x08) == 0 {
                    return;
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
    }

    fn write_colors(&mut self, colors: &[Rgb]) -> Result<()> {
        if self.protocol_version >= 4 {
            let pkt = self.build_direct_packet(colors);
            if !self.use_word_fallback {
                let first_len = pkt.len().min(32);
                if self
                    .bus
                    .write_block_data(self.addr, REG_COLOR_BUFFER_BLOCK_1, &pkt[..first_len])
                    .is_ok()
                {
                    if pkt.len() > 32 {
                        let _ = self.bus.write_block_data(
                            self.addr,
                            REG_COLOR_BUFFER_BLOCK_2,
                            &pkt[32..],
                        );
                    }
                    return Ok(());
                }
                self.use_word_fallback = true;
            }
            return self.send_word_fallback(&pkt);
        }

        // Legacy protocol (< 4) static color buffer upload
        let mut buf = Vec::with_capacity(self.led_count * 4);
        for i in 0..self.led_count {
            let src_idx = if self.reverse {
                self.led_count - 1 - i
            } else {
                i
            };
            let c = colors.get(src_idx).copied().unwrap_or(Rgb::BLACK);
            buf.extend_from_slice(&[c.r, c.g, c.b, 0xFF]);
        }
        let _ = self.bus.write_byte_data(self.addr, REG_RESET_BUFFER, 0x00);
        let _ = self.bus.write_byte_data(self.addr, REG_BINARY_START, 0x00);
        for &b in &buf {
            self.bus.write_byte_data(self.addr, REG_SET_BINARY_DATA, b)?;
        }
        let calc = crc8_smbus(&buf);
        if let Ok(dev_crc) = self.bus.read_byte_data(self.addr, REG_GET_CHECKSUM) {
            if calc == dev_crc {
                let _ = self
                    .bus
                    .write_byte_data(self.addr, REG_WRITE_CONFIGURATION, ID_COLOR_DATA);
                self.wait_ready();
            }
        }
        Ok(())
    }
}

impl HardwareDriver for CorsairDramDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        ctx.log(format!(
            "Corsair DRAM ready on {} @ 0x{:02X} (PID 0x{:04X}, FW {}, proto v{}, {} LEDs)",
            self.bus.bus_name(),
            self.addr,
            self.pid,
            self.firmware,
            self.protocol_version,
            self.led_count
        ));
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        if self.last_write.elapsed() < MIN_FRAME_INTERVAL {
            return Ok(());
        }

        let mut colors = Vec::with_capacity(self.led_count);
        if let Some(forced) = ctx.forced_color() {
            let scaled = forced.scale(brightness);
            colors.resize(self.led_count, scaled);
        } else {
            let size = [1, self.led_count as u32];
            for i in 0..self.led_count {
                colors.push(frame.sample_device_led(
                    &ctx.placement,
                    size,
                    [0.0, i as f32],
                    brightness,
                ));
            }
        }

        if colors == self.last_sent {
            return Ok(());
        }

        self.write_colors(&colors)?;
        self.last_sent = colors;
        self.last_write = Instant::now();
        Ok(())
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let color = ctx.shutdown_color(suspending);
        let colors = vec![color; self.led_count];
        let _ = self.write_colors(&colors);
        self.last_sent = colors;
        Ok(())
    }

    fn snapshot(
        &self,
        id: &str,
        ctx: &DeviceRuntimeContext,
        active_conflicts: Vec<String>,
        status: DeviceStatus,
    ) -> DeviceSnapshot {
        let led_names = (0..self.led_count)
            .map(|i| format!("LED {}", i + 1))
            .collect();
        let led_positions = (0..self.led_count).map(|i| [0.0, i as f32]).collect();
        DeviceSnapshot {
            id: id.to_string(),
            name: self.name.clone(),
            driver_name: "corsair-dram-smbus".into(),
            vendor: "Corsair".into(),
            vendor_id: self.vid,
            product_id: self.pid,
            device_type: "memory".into(),
            size: [1, self.led_count as u32],
            led_names,
            led_positions,
            placement: ctx.placement.clone(),
            channels: Vec::new(),
            subdevices: Vec::new(),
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
    use std::sync::Mutex;

    struct MockSmbus {
        blocks: Mutex<Vec<(u8, u8, Vec<u8>)>>,
    }

    impl SmbusInterface for MockSmbus {
        fn bus_name(&self) -> &str {
            "mock-smbus"
        }
        fn pci_vendor(&self) -> u16 {
            0x8086
        }
        fn pci_device(&self) -> u16 {
            0x7AA3
        }
        fn read_byte_data(&self, _addr: u8, _cmd: u8) -> Result<u8> {
            Ok(0)
        }
        fn write_byte_data(&self, _addr: u8, _cmd: u8, _val: u8) -> Result<()> {
            Ok(())
        }
        fn write_word_data(&self, _addr: u8, _cmd: u8, _val: u16) -> Result<()> {
            Ok(())
        }
        fn write_block_data(&self, addr: u8, cmd: u8, data: &[u8]) -> Result<()> {
            self.blocks.lock().unwrap().push((addr, cmd, data.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn corsair_vengeance_pro_direct_packet_splits_32_byte_blocks_with_crc() {
        let bus = Arc::new(MockSmbus {
            blocks: Mutex::new(Vec::new()),
        });
        let mut drv = CorsairDramDriver {
            bus: bus.clone(),
            addr: 0x58,
            vid: CORSAIR_VID,
            pid: 0x0100,
            name: "Corsair Vengeance RGB Pro DDR4 (Slot 1)".into(),
            firmware: "1.0.0".into(),
            protocol_version: 4,
            led_count: 10,
            reverse: false,
            use_word_fallback: false,
            last_sent: Vec::new(),
            last_write: Instant::now() - Duration::from_secs(1),
        };
        let colors = vec![Rgb::new(0x10, 0x20, 0x30); 10];
        drv.write_colors(&colors).unwrap();

        let writes = bus.blocks.lock().unwrap();
        assert_eq!(writes.len(), 1); // 10*3 + 2 = 32 bytes fits cleanly in block 1!
        assert_eq!(writes[0].0, 0x58);
        assert_eq!(writes[0].1, REG_COLOR_BUFFER_BLOCK_1);
        assert_eq!(writes[0].2.len(), 32);
        assert_eq!(writes[0].2[0], 10);
        assert_eq!(&writes[0].2[1..4], &[0x10, 0x20, 0x30]);
        assert_eq!(writes[0].2[31], crc8_smbus(&writes[0].2[..31]));
    }
}
