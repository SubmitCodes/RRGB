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
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type NvPhysicalGpuHandle = *mut c_void;
type NvStatus = i32;

const NVAPI_OK: NvStatus = 0;
const NVAPI_MAX_GPUS: usize = 64;
const MSI_SUBVENDOR_ID: u16 = 0x1462;
const MSI_I2C_ADDR_7BIT: u8 = 0x68;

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

            // Hold an extra module ref per driver so Drop can FreeLibrary safely
            let own_mod = LoadLibraryW(dll.as_ptr());
            let is_lovelace_or_newer = pci_device >= 0x2680;
            let params = standard_rgb_parameters(vec![ControllableParameter {
                property: "SingleZoneMode".into(),
                group: "lighting".into(),
                label: "Single Zone Mode".into(),
                description: "Send static single-zone color instead of 34-LED per-LED stream".into(),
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
                    }),
                    default_placement: LayoutPlacement {
                        x: 160.0,
                        y: 145.0,
                        scale: 6.0,
                        rotation_deg: 0.0,
                        enabled: true,
                    },
                    default_parameters: params,
                    conflicting_processes: vec!["MSI.CentralServer.exe".into(), "LEDKeeper2.exe".into()],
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
    fn i2c_write_reg(&self, reg: u8, data: &[u8]) -> Result<()> {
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
            i2c_speed_khz: 2, // 100 kHz
            port_id: 1,
            is_port_id_set: 1,
        };
        let mut unknown = 0u32;
        let status = unsafe { (self.write_ex)(self.handle, &mut info, &mut unknown) };
        if status != NVAPI_OK {
            // Retry on port 0 if port 1 returned error
            info.port_id = 0;
            let status2 = unsafe { (self.write_ex)(self.handle, &mut info, &mut unknown) };
            if status2 != NVAPI_OK {
                return Err(anyhow!("NVAPI I2C write reg 0x{reg:02X} failed ({status}/{status2})"));
            }
        }
        Ok(())
    }

    fn write_byte(&self, reg: u8, val: u8) -> Result<()> {
        self.i2c_write_reg(reg, &[val])
    }

    fn enter_software_mode(&self, single_zone: bool) {
        if single_zone || !self.per_led_supported {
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

    fn send_colors(&self, colors: &[Rgb], single_zone: bool) -> Result<()> {
        if single_zone || !self.per_led_supported {
            let c = colors.first().copied().unwrap_or(Rgb::BLACK);
            let _ = self.write_byte(0x22, 0x13);
            self.write_byte(0x30, c.r)?;
            self.write_byte(0x31, c.g)?;
            self.write_byte(0x32, c.b)?;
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
        // Try block write; if driver/VBIOS rejects 136-byte I2C transfer, fall back to static color
        if self.i2c_write_reg(0x49, &block).is_err() {
            let c = colors.first().copied().unwrap_or(Rgb::BLACK);
            let _ = self.write_byte(0x22, 0x13);
            let _ = self.write_byte(0x30, c.r);
            let _ = self.write_byte(0x31, c.g);
            let _ = self.write_byte(0x32, c.b);
        }
        Ok(())
    }
}

impl HardwareDriver for MsiGpuDriver {
    fn initialize(&mut self, ctx: &mut DeviceRuntimeContext) -> Result<()> {
        let single = ctx
            .parameter_values
            .get("SingleZoneMode")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        self.enter_software_mode(single);
        ctx.log(format!(
            "{} initialized over NVAPI I2C (addr 0x{:02X})",
            self.name, MSI_I2C_ADDR_7BIT
        ));
        Ok(())
    }

    fn render(
        &mut self,
        frame: &CanvasFrame,
        brightness: f32,
        ctx: &DeviceRuntimeContext,
    ) -> Result<()> {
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
