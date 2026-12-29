use crate::driver::{
    DeviceRuntimeContext, HardwareDriver, MatchedDriver, standard_rgb_parameters,
};
use anyhow::{Result, anyhow};
use rrgb_core::{
    BuiltInDriverInfo, CanvasFrame, ControllableParameter, DeviceSnapshot, DeviceStatus,
    LayoutPlacement, ParamValue, Rgb,
};
use std::ffi::c_void;
use std::ptr;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type NvPhysicalGpuHandle = *mut c_void;
type NvStatus = i32;

const NVAPI_OK: NvStatus = 0;
const NVAPI_MAX_GPUS: usize = 64;
const MSI_SUBVENDOR_ID: u16 = 0x1462;
const MSI_I2C_ADDR_7BIT: u8 = 0x68;

// NVAPI_I2C_SPEED enum: 0=DEFAULT, 1=3KHZ, 2=10KHZ, 3=33KHZ, 4=100KHZ, 5=200KHZ, 6=400KHZ
const NVAPI_I2C_SPEED_100KHZ: u32 = 4;
const NVAPI_I2C_SPEED_400KHZ: u32 = 6;

// Minimum interval between NVAPI I2C transactions so the GPU kernel driver (nvlddmkm)
// is never starved or stalled while rendering desktop/games.
const MIN_I2C_FRAME_INTERVAL: Duration = Duration::from_millis(200); // 5 FPS max over I2C
const MIN_SINGLE_ZONE_INTERVAL: Duration = Duration::from_millis(160);

const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_GPU_GET_FULL_NAME: u32 = 0xCEEE_8E9F;
const ID_GPU_GET_PCI_IDENTIFIERS: u32 = 0x2DDF_B66E;
const ID_I2C_WRITE_EX: u32 = 0x283A_C65A;

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *const c_void;
type InitializeFn = unsafe extern "C" fn() -> NvStatus;
type EnumGpusFn = unsafe extern "C" fn(*mut NvPhysicalGpuHandle, *mut u32) -> NvStatus;
type GetFullNameFn = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u8) -> NvStatus;
type GetPciIdsFn =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u32, *mut u32, *mut u32, *mut u32) -> NvStatus;
type I2cWriteExFn =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvI2cInfoV3, *mut u32) -> NvStatus;

#[repr(C)]
struct NvI2cInfoV3 {
    version: u32,
    display_mask: u32,
    is_ddc_port: u8,
    i2c_dev_address: u8,
    reg_addr: *mut u8,
    reg_addr_size: u32,
    data: *mut u8,
    size: u32,
    i2c_speed: u32,
    i2c_speed_khz: u32,
    port_id: u8,
    is_port_id_set: u32,
}

fn make_ver<T>(v: u32) -> u32 {
    (std::mem::size_of::<T>() as u32) | (v << 16)
}

pub fn driver_info() -> BuiltInDriverInfo {
    BuiltInDriverInfo {
        id: "msi-gpu-nvapi".into(),
        name: "MSI GeForce RTX GPUs (NVAPI I2C Mystic Light)".into(),
        vendor: "MSI".into(),
        transport: "NVAPI I2C".into(),
        supports_fans: true,
        supported_pid_count: 24,
    }
}

pub struct DiscoveredMsiGpu {
    pub id: String,
    pub matched: MatchedDriver,
}

/// Enumerate connected MSI NVIDIA GPUs (subvendor `0x1462`) over `nvapi64.dll`.
pub fn discover_msi_gpus() -> Vec<DiscoveredMsiGpu> {
    let mut out = Vec::new();
    let dll: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
    unsafe {
        let module = LoadLibraryW(dll.as_ptr());
        if module.is_null() {
            return out;
        }
        let Some(qi_ptr) = GetProcAddress(module, b"nvapi_QueryInterface\0".as_ptr()) else {
            FreeLibrary(module);
            return out;
        };
        let qi: QueryInterfaceFn = std::mem::transmute(qi_ptr);
        let init_ptr = qi(ID_INITIALIZE);
        if init_ptr.is_null() {
            FreeLibrary(module);
            return out;
        }
        let init_fn: InitializeFn = std::mem::transmute(init_ptr);
        if init_fn() != NVAPI_OK {
            FreeLibrary(module);
            return out;
        }

        let enum_ptr = qi(ID_ENUM_PHYSICAL_GPUS);
        let pci_ptr = qi(ID_GPU_GET_PCI_IDENTIFIERS);
        let write_ptr = qi(ID_I2C_WRITE_EX);
        let name_ptr = qi(ID_GPU_GET_FULL_NAME);
        if enum_ptr.is_null() || pci_ptr.is_null() || write_ptr.is_null() {
            FreeLibrary(module);
            return out;
        }

        let enum_fn: EnumGpusFn = std::mem::transmute(enum_ptr);
        let pci_fn: GetPciIdsFn = std::mem::transmute(pci_ptr);
        let write_fn: I2cWriteExFn = std::mem::transmute(write_ptr);
        let name_fn: Option<GetFullNameFn> =
            (!name_ptr.is_null()).then(|| std::mem::transmute(name_ptr));

        let mut handles = [ptr::null_mut(); NVAPI_MAX_GPUS];
        let mut count: u32 = 0;
        if enum_fn(handles.as_mut_ptr(), &mut count) != NVAPI_OK {
            FreeLibrary(module);
            return out;
        }

        for (idx, &handle) in handles
            .iter()
            .take((count as usize).min(NVAPI_MAX_GPUS))
            .enumerate()
        {
            let (mut dev_id, mut subsys_id, mut rev_id, mut ext_dev_id) = (0u32, 0u32, 0u32, 0u32);
            if pci_fn(
                handle,
                &mut dev_id,
                &mut subsys_id,
                &mut rev_id,
                &mut ext_dev_id,
            ) != NVAPI_OK
            {
                continue;
            }
            let pci_vendor = (dev_id & 0xFFFF) as u16;
            let pci_device = ((dev_id >> 16) & 0xFFFF) as u16;
            let sub_vendor = (subsys_id & 0xFFFF) as u16;
            let sub_device = ((subsys_id >> 16) & 0xFFFF) as u16;
            if sub_vendor != MSI_SUBVENDOR_ID {
                continue;
            }

            let mut gpu_name = format!("MSI NVIDIA GPU {:04X}", sub_device);
            if let Some(nf) = name_fn {
                let mut buf = [0u8; 64];
                if nf(handle, buf.as_mut_ptr()) == NVAPI_OK {
                    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                    if let Ok(s) = std::str::from_utf8(&buf[..len]) {
                        if !s.trim().is_empty() {
                            gpu_name = format!("MSI {}", s.trim());
                        }
                    }
                }
            }

            let own_mod = LoadLibraryW(dll.as_ptr());
            let is_lovelace_or_newer = pci_device >= 0x2680;
            let params = standard_rgb_parameters(vec![ControllableParameter {
                property: "SingleZoneMode".into(),
                group: "lighting".into(),
                label: "Single Zone Mode".into(),
                description: "Send static single-zone color instead of per-LED block stream".into(),
                param_type: "boolean".into(),
                min: None,
                max: None,
                values: vec![],
                default: Some(ParamValue::Bool(false)),
            }]);

            out.push(DiscoveredMsiGpu {
                id: format!("nvapi-i2c:msi:{idx}:{sub_device:04x}"),
                matched: MatchedDriver {
                    driver: Box::new(MsiGpuDriver {
                        module: own_mod,
                        handle,
                        write_ex: write_fn,
                        name: gpu_name,
                        vendor_id: pci_vendor,
                        product_id: sub_device,
                        led_count: if is_lovelace_or_newer { 16 } else { 8 },
                        per_led_supported: is_lovelace_or_newer,
                        active_port: None,
                        i2c_speed_khz: NVAPI_I2C_SPEED_400KHZ,
                        block_write_supported: is_lovelace_or_newer,
                        last_single_zone: false,
                        last_sent_colors: Vec::new(),
                        last_i2c_write: Instant::now() - Duration::from_secs(10),
                        bus_disabled: false,
                    }),
                    default_placement: LayoutPlacement {
                        x: 160.0,
                        y: 145.0,
                        scale: 6.0,
                        rotation_deg: 0.0,
                        enabled: true,
                    },
                    default_parameters: params,
                    conflicting_processes: vec![
                        "MSI.CentralServer.exe".into(),
                        "LEDKeeper2.exe".into(),
                    ],
                },
            });
        }

        FreeLibrary(module);
    }
    out
}

pub struct MsiGpuDriver {
    module: HMODULE,
    handle: NvPhysicalGpuHandle,
    write_ex: I2cWriteExFn,
    name: String,
    vendor_id: u16,
    product_id: u16,
    led_count: usize,
    per_led_supported: bool,
    /// Cached working NVAPI I2C port ID probed once during `initialize()`.
    active_port: Option<u8>,
    i2c_speed_khz: u32,
    /// Cached whether 136-byte per-LED block write (`0x49`) is accepted by this VBIOS.
    block_write_supported: bool,
    last_single_zone: bool,
    last_sent_colors: Vec<Rgb>,
    last_i2c_write: Instant,
    /// Stops hammering NVAPI I2C if no MSI Mystic Light controller responds on this GPU.
    bus_disabled: bool,
}

unsafe impl Send for MsiGpuDriver {}

impl Drop for MsiGpuDriver {
    fn drop(&mut self) {
        unsafe {
            if !self.module.is_null() {
                FreeLibrary(self.module);
            }
        }
    }
}

impl MsiGpuDriver {
    fn i2c_write_on_port(&self, port_id: u8, speed_khz: u32, reg: u8, data: &[u8]) -> NvStatus {
        let mut reg_buf = [reg];
        let mut payload = data.to_vec();
        let mut info = NvI2cInfoV3 {
            version: make_ver::<NvI2cInfoV3>(3),
            display_mask: 0,
            is_ddc_port: 0,
            i2c_dev_address: MSI_I2C_ADDR_7BIT << 1,
            reg_addr: reg_buf.as_mut_ptr(),
            reg_addr_size: 1,
            data: payload.as_mut_ptr(),
            size: payload.len() as u32,
            i2c_speed: 0xFFFF,
            i2c_speed_khz: speed_khz,
            port_id,
            is_port_id_set: 1,
        };
        let mut unknown = 0u32;
        unsafe { (self.write_ex)(self.handle, &mut info, &mut unknown) }
    }

    /// Probe ports 1 and 0 ONCE at init (trying 400 kHz first for minimal kernel lock time,
    /// falling back to 100 kHz if unsupported).
    fn probe_port(&mut self) -> Option<u8> {
        for speed in [NVAPI_I2C_SPEED_400KHZ, NVAPI_I2C_SPEED_100KHZ] {
            for port in [1u8, 0u8] {
                if self.i2c_write_on_port(port, speed, 0x2D, &[0x00]) == NVAPI_OK {
                    self.active_port = Some(port);
                    self.i2c_speed_khz = speed;
                    return Some(port);
                }
            }
        }
        None
    }

    fn i2c_write_reg(&self, reg: u8, data: &[u8]) -> Result<()> {
        let Some(port) = self.active_port else {
            return Err(anyhow!("MSI GPU I2C port unavailable"));
        };
        let status = self.i2c_write_on_port(port, self.i2c_speed_khz, reg, data);
        if status != NVAPI_OK {
            return Err(anyhow!(
                "NVAPI I2C write reg 0x{reg:02X} on port {port} failed ({status})"
            ));
        }
        Ok(())
    }

    fn write_byte(&self, reg: u8, val: u8) -> Result<()> {
        self.i2c_write_reg(reg, &[val])
    }

    fn enter_software_mode(&mut self, single_zone: bool) {
        self.last_single_zone = single_zone;
        if single_zone || !self.per_led_supported || !self.block_write_supported {
            let _ = self.write_byte(0x2E, 0x00);
            let _ = self.write_byte(0x2D, 0x00);
            let _ = self.write_byte(0x22, 0x13); // Static
            let _ = self.write_byte(0x36, 0x64); // 100% brightness
            let _ = self.write_byte(0x38, 0x00);
        } else {
            let _ = self.write_byte(0x2D, 0x00);
            let _ = self.write_byte(0x46, 0x01);
            let _ = self.write_byte(0x22, 0x1C);
            let _ = self.i2c_write_reg(0x29, &[0x00, 0x00, 0xFF]);
            let _ = self.i2c_write_reg(0x27, &[0x00, 0x00, 0xFF]);
            let _ = self.i2c_write_reg(0x28, &[0x00, 0x00, 0xFF]);
            let _ = self.write_byte(0x36, 0x14);
            let _ = self.write_byte(0x38, 0x04);
            let _ = self.write_byte(0x22, 0x08);
            let _ = self.write_byte(0x3F, 0x00);
            let _ = self.write_byte(0x2D, 0x00);
            let _ = self.write_byte(0x46, 0x01);
            let _ = self.write_byte(0x22, 0x1C);
            let _ = self.i2c_write_reg(0x29, &[0x00, 0x00, 0xFF]);
            let _ = self.i2c_write_reg(0x27, &[0x00, 0x00, 0xFF]);
            let _ = self.i2c_write_reg(0x28, &[0x00, 0x00, 0xFF]);
            let _ = self.write_byte(0x2E, 0x01);
            let _ = self.write_byte(0x38, 0x04);
        }
    }

    fn colors_changed_significantly(&self, next: &[Rgb]) -> bool {
        if self.last_sent_colors.len() != next.len() {
            return true;
        }
        self.last_sent_colors.iter().zip(next.iter()).any(|(a, b)| {
            a.r.abs_diff(b.r) > 2 || a.g.abs_diff(b.g) > 2 || a.b.abs_diff(b.b) > 2
        })
    }

    fn send_colors(&mut self, colors: &[Rgb], single_zone: bool) -> Result<()> {
        if self.bus_disabled {
            return Ok(());
        }

        let use_single = single_zone || !self.per_led_supported || !self.block_write_supported;
        if use_single != self.last_single_zone {
            self.enter_software_mode(use_single);
            self.last_sent_colors.clear();
        }

        // Skip redundant NVAPI I2C transfers completely when colors haven't changed (0 GPU stall!)
        if !self.colors_changed_significantly(colors) {
            return Ok(());
        }

        // Rate-limit I2C writes so we never contend with Windows DWM / games on the GPU RM lock
        let min_interval = if use_single {
            MIN_SINGLE_ZONE_INTERVAL
        } else {
            MIN_I2C_FRAME_INTERVAL
        };
        if self.last_i2c_write.elapsed() < min_interval {
            return Ok(());
        }

        if use_single {
            let c = colors.first().copied().unwrap_or(Rgb::BLACK);
            let _ = self.write_byte(0x30, c.r);
            let _ = self.write_byte(0x31, c.g);
            let _ = self.write_byte(0x32, c.b);
            self.last_sent_colors = colors.to_vec();
            self.last_i2c_write = Instant::now();
            return Ok(());
        }

        // Lovelace MSI Mystic Light per-LED block: 34 LEDs x 4 bytes (B, G, R, 0) = 136 bytes on reg 0x49
        let mut block = [0u8; 136];
        for i in 0..34 {
            let c = colors
                .get(i % colors.len().max(1))
                .copied()
                .unwrap_or(Rgb::BLACK);
            let off = i * 4;
            block[off] = c.b;
            block[off + 1] = c.g;
            block[off + 2] = c.r;
            block[off + 3] = 0x00;
        }
        if self.i2c_write_reg(0x49, &block).is_err() {
            // Remember that 136-byte I2C block write isn't accepted so we never retry & stall again
            self.block_write_supported = false;
            self.enter_software_mode(true);
            let c = colors.first().copied().unwrap_or(Rgb::BLACK);
            let _ = self.write_byte(0x30, c.r);
            let _ = self.write_byte(0x31, c.g);
            let _ = self.write_byte(0x32, c.b);
        }
        self.last_sent_colors = colors.to_vec();
        self.last_i2c_write = Instant::now();
        Ok(())
    }
}

impl HardwareDriver for MsiGpuDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        let Some(port) = self.probe_port() else {
            self.bus_disabled = true;
            ctx.log(format!(
                "No MSI I2C controller responded at 0x{:02X}; GPU RGB disabled cleanly to avoid bus stalls.",
                MSI_I2C_ADDR_7BIT
            ));
            return Ok(());
        };

        let single = ctx
            .parameter_values
            .get("SingleZoneMode")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        self.enter_software_mode(single);
        ctx.log(format!(
            "{} initialized on NVAPI I2C port {} (addr 0x{:02X}, max ~8 Hz throttled)",
            self.name, port, MSI_I2C_ADDR_7BIT
        ));
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
        if self.bus_disabled {
            return Ok(());
        }
        let single = ctx
            .parameter_values
            .get("SingleZoneMode")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let size = [self.led_count as u32, 1];
        let colors: Vec<Rgb> = if let Some(forced) = ctx.forced_color() {
            vec![forced.scale(brightness); self.led_count]
        } else {
            (0..self.led_count)
                .map(|i| frame.sample_device_led(&ctx.placement, size, [i as f32, 0.0], brightness))
                .collect()
        };
        self.send_colors(&colors, single)
    }

    fn shutdown(&mut self, suspending: bool, ctx: &DeviceRuntimeContext) -> Result<()> {
        if self.bus_disabled {
            return Ok(());
        }
        self.last_sent_colors.clear();
        self.last_i2c_write = Instant::now() - Duration::from_secs(10);
        let c = ctx.shutdown_color(suspending);
        let _ = self.send_colors(&vec![c; self.led_count], false);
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
            driver_name: "msi-gpu-nvapi".into(),
            vendor: "MSI".into(),
            vendor_id: self.vendor_id,
            product_id: self.product_id,
            device_type: "gpu".into(),
            size: [self.led_count as u32, 1],
            led_names: (1..=self.led_count).map(|i| format!("GPU LED {i}")).collect(),
            led_positions: (0..self.led_count).map(|i| [i as f32, 0.0]).collect(),
            placement: ctx.placement.clone(),
            channels: vec![],
            subdevices: vec![],
            parameters: ctx.parameters.clone(),
            parameter_values: ctx.parameter_values.clone(),
            conflicting_processes: vec!["MSI.CentralServer.exe".into(), "LEDKeeper2.exe".into()],
            active_conflicts,
            status,
            recent_logs: ctx.logs.iter().cloned().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_msi_gpu_on_current_machine_without_crashing() {
        let gpus = discover_msi_gpus();
        for g in &gpus {
            println!("Discovered MSI GPU: {}", g.id);
        }
    }
}
