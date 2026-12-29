use crate::driver::{
    DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use anyhow::Result;
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, DeviceSnapshot, DeviceStatus, LayoutPlacement, Rgb,
    WledHostConfig,
};
use std::net::UdpSocket;

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "wled-udp".into(),
        name: "WLED Network Strips (UDP DRGB)".into(),
        vendor: "WLED".into(),
        transport: "Network UDP".into(),
        supports_fans: false,
        supported_pid_count: 1,
    }
}

pub fn create(cfg: WledHostConfig) -> Result<MatchedDriver> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.set_nonblocking(true)?;
    Ok(MatchedDriver {
        driver: Box::new(WledDriver { cfg, socket }),
        default_placement: LayoutPlacement {
            x: 160.0,
            y: 35.0,
            scale: 4.0,
            rotation_deg: 0.0,
            enabled: true,
        },
        default_parameters: standard_rgb_parameters(vec![]),
        conflicting_processes: vec![],
    })
}

pub struct WledDriver {
    cfg: WledHostConfig,
    socket: UdpSocket,
}

impl WledDriver {
    fn send_drgb(&self, leds: &[Rgb]) -> Result<()> {
        let count = leds.len().min(490);
        let mut pkt = Vec::with_capacity(2 + count * 3);
        pkt.push(0x02); // WLED DRGB protocol
        pkt.push(0x02); // 2-second return-to-normal timeout
        for c in &leds[..count] {
            pkt.push(c.r);
            pkt.push(c.g);
            pkt.push(c.b);
        }
        let target = format!("{}:{}", self.cfg.host, self.cfg.port);
        let _ = self.socket.send_to(&pkt, target);
        Ok(())
    }
}

impl HardwareDriver for WledDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        ctx.log(format!(
            "WLED UDP DRGB target {}:{} ({} LEDs)",
            self.cfg.host, self.cfg.port, self.cfg.led_count
        ));
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        let n = self.cfg.led_count.clamp(1, 490) as usize;
        let leds: Vec<Rgb> = if let Some(forced) = ctx.forced_color() {
            vec![forced.scale(brightness); n]
        } else {
            let size = [n as u32, 1];
            (0..n)
                .map(|i| frame.sample_device_led(&ctx.placement, size, [i as f32, 0.0], brightness))
                .collect()
        };
        self.send_drgb(&leds)
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        let n = self.cfg.led_count.clamp(1, 490) as usize;
        let _ = self.send_drgb(&vec![ctx.shutdown_color(suspending); n]);
        Ok(())
    }

    fn snapshot(
        &self,
        id: &str,
        ctx: &DeviceRuntimeContext,
        active_conflicts: Vec<String>,
        status: DeviceStatus,
    ) -> DeviceSnapshot {
        let n = self.cfg.led_count.clamp(1, 490) as usize;
        DeviceSnapshot {
            id: id.into(),
            name: self.cfg.name.clone(),
            driver_name: "wled-udp".into(),
            vendor: "WLED".into(),
            vendor_id: 0,
            product_id: 0,
            device_type: "ledstrip".into(),
            size: [n as u32, 1],
            led_names: (1..=n).map(|i| format!("LED {i}")).collect(),
            led_positions: (0..n).map(|i| [i as f32, 0.0]).collect(),
            placement: ctx.placement.clone(),
            channels: vec![],
            subdevices: vec![],
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec![],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}
