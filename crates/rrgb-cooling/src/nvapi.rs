use rrgb_core::{FanChannelSnapshot, FanControlMode, SensorKind, SensorReading};
use std::ffi::c_void;
use std::ptr;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type NvPhysicalGpuHandle = *mut c_void;
type NvStatus = i32;

const NVAPI_OK: NvStatus = 0;
const NVAPI_MAX_PHYSICAL_GPUS: usize = 64;
const NVAPI_SHORT_STRING_MAX: usize = 64;
const NVAPI_MAX_THERMAL_SENSORS: usize = 3;
const NVAPI_MAX_FAN_COOLERS: usize = 32;

// Official NVAPI interface IDs
const ID_INITIALIZE: u32 = 0x0150_E828;
const ID_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_GPU_GET_FULL_NAME: u32 = 0xCEEE_8E9F;
const ID_GPU_GET_THERMAL_SETTINGS: u32 = 0xE364_0A56;
const ID_GPU_GET_TACH_READING: u32 = 0x5F60_8315;
const ID_GPU_CLIENT_FAN_COOLERS_GET_STATUS: u32 = 0x35AE_D5E8;
const ID_GPU_CLIENT_FAN_COOLERS_GET_CONTROL: u32 = 0x814B_209F;
const ID_GPU_CLIENT_FAN_COOLERS_SET_CONTROL: u32 = 0xA589_71A5;

type QueryInterfaceFn = unsafe extern "C" fn(u32) -> *const c_void;
type InitializeFn = unsafe extern "C" fn() -> NvStatus;
type EnumPhysicalGpusFn = unsafe extern "C" fn(*mut NvPhysicalGpuHandle, *mut u32) -> NvStatus;
type GetFullNameFn = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u8) -> NvStatus;
type GetThermalSettingsFn =
    unsafe extern "C" fn(NvPhysicalGpuHandle, u32, *mut NvGpuThermalSettings) -> NvStatus;
type GetTachReadingFn = unsafe extern "C" fn(NvPhysicalGpuHandle, *mut u32) -> NvStatus;
type FanCoolersStatusFn =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvFanCoolersStatusV1) -> NvStatus;
type FanCoolersControlFn =
    unsafe extern "C" fn(NvPhysicalGpuHandle, *mut NvFanCoolersControlV1) -> NvStatus;

#[repr(C)]
#[derive(Copy, Clone)]
struct NvThermalSensor {
    controller: i32,
    default_min_temp: i32,
    default_max_temp: i32,
    current_temp: i32,
    target: i32,
}

#[repr(C)]
struct NvGpuThermalSettings {
    version: u32,
    count: u32,
    sensor: [NvThermalSensor; NVAPI_MAX_THERMAL_SENSORS],
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NvFanCoolerStatusItem {
    cooler_id: u32,
    current_rpm: u32,
    current_min_level: u32,
    current_max_level: u32,
    current_level: u32,
    reserved: [u32; 8],
}

#[repr(C)]
struct NvFanCoolersStatusV1 {
    version: u32,
    count: u32,
    reserved: [u32; 8],
    items: [NvFanCoolerStatusItem; NVAPI_MAX_FAN_COOLERS],
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NvFanCoolerControlItem {
    cooler_id: u32,
    level: u32,
    control_mode: u32, // 0 = auto, 1 = manual
    reserved: [u32; 8],
}

#[repr(C)]
struct NvFanCoolersControlV1 {
    version: u32,
    reserved_flags: u32,
    count: u32,
    reserved: [u32; 8],
    items: [NvFanCoolerControlItem; NVAPI_MAX_FAN_COOLERS],
}

fn make_nvapi_version<T>(ver: u32) -> u32 {
    (std::mem::size_of::<T>() as u32) | (ver << 16)
}

#[derive(Debug, Default, Clone)]
pub struct NvApiTelemetry {
    pub sensors: Vec<SensorReading>,
    pub fans: Vec<FanChannelSnapshot>,
}

struct GpuEntry {
    handle: NvPhysicalGpuHandle,
    name: String,
    index: usize,
}

/// Dynamic runtime bridge to `nvapi64.dll` for NVIDIA GPU temperatures and fan control.
pub struct NvApiBackend {
    module: HMODULE,
    gpus: Vec<GpuEntry>,
    get_thermal: Option<GetThermalSettingsFn>,
    get_tach: Option<GetTachReadingFn>,
    get_coolers_status: Option<FanCoolersStatusFn>,
    get_coolers_control: Option<FanCoolersControlFn>,
    set_coolers_control: Option<FanCoolersControlFn>,
}

unsafe impl Send for NvApiBackend {}

impl NvApiBackend {
    pub fn try_init() -> Option<Self> {
        let dll: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        unsafe {
            let module = LoadLibraryW(dll.as_ptr());
            if module.is_null() {
                return None;
            }
            let sym = b"nvapi_QueryInterface\0";
            let raw_qi = GetProcAddress(module, sym.as_ptr());
            let Some(qi_ptr) = raw_qi else {
                FreeLibrary(module);
                return None;
            };
            let qi: QueryInterfaceFn = std::mem::transmute(qi_ptr);

            let init_ptr = qi(ID_INITIALIZE);
            if init_ptr.is_null() {
                FreeLibrary(module);
                return None;
            }
            let init_fn: InitializeFn = std::mem::transmute(init_ptr);
            if init_fn() != NVAPI_OK {
                FreeLibrary(module);
                return None;
            }

            let enum_ptr = qi(ID_ENUM_PHYSICAL_GPUS);
            let name_ptr = qi(ID_GPU_GET_FULL_NAME);
            let mut gpus = Vec::new();
            if !enum_ptr.is_null() {
                let enum_fn: EnumPhysicalGpusFn = std::mem::transmute(enum_ptr);
                let mut handles = [ptr::null_mut(); NVAPI_MAX_PHYSICAL_GPUS];
                let mut count: u32 = 0;
                if enum_fn(handles.as_mut_ptr(), &mut count) == NVAPI_OK {
                    let name_fn: Option<GetFullNameFn> = if !name_ptr.is_null() {
                        Some(std::mem::transmute(name_ptr))
                    } else {
                        None
                    };
                    for (idx, &h) in handles.iter().take((count as usize).min(NVAPI_MAX_PHYSICAL_GPUS)).enumerate() {
                        let mut name = format!("NVIDIA GPU {idx}");
                        if let Some(nf) = name_fn {
                            let mut buf = [0u8; NVAPI_SHORT_STRING_MAX];
                            if nf(h, buf.as_mut_ptr()) == NVAPI_OK {
                                let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                                if let Ok(s) = std::str::from_utf8(&buf[..len]) {
                                    if !s.trim().is_empty() {
                                        name = s.trim().to_string();
                                    }
                                }
                            }
                        }
                        gpus.push(GpuEntry {
                            handle: h,
                            name,
                            index: idx,
                        });
                    }
                }
            }

            let resolve = |id: u32| -> *const c_void { qi(id) };
            let get_thermal = {
                let p = resolve(ID_GPU_GET_THERMAL_SETTINGS);
                (!p.is_null()).then(|| std::mem::transmute(p))
            };
            let get_tach = {
                let p = resolve(ID_GPU_GET_TACH_READING);
                (!p.is_null()).then(|| std::mem::transmute(p))
            };
            let get_coolers_status = {
                let p = resolve(ID_GPU_CLIENT_FAN_COOLERS_GET_STATUS);
                (!p.is_null()).then(|| std::mem::transmute(p))
            };
            let get_coolers_control = {
                let p = resolve(ID_GPU_CLIENT_FAN_COOLERS_GET_CONTROL);
                (!p.is_null()).then(|| std::mem::transmute(p))
            };
            let set_coolers_control = {
                let p = resolve(ID_GPU_CLIENT_FAN_COOLERS_SET_CONTROL);
                (!p.is_null()).then(|| std::mem::transmute(p))
            };

            Some(Self {
                module,
                gpus,
                get_thermal,
                get_tach,
                get_coolers_status,
                get_coolers_control,
                set_coolers_control,
            })
        }
    }

    pub fn poll(&self) -> NvApiTelemetry {
        let mut out = NvApiTelemetry::default();
        for gpu in &self.gpus {
            // Core temperature
            if let Some(thermal_fn) = self.get_thermal {
                unsafe {
                    let mut settings: NvGpuThermalSettings = std::mem::zeroed();
                    settings.version = make_nvapi_version::<NvGpuThermalSettings>(2);
                    if thermal_fn(gpu.handle, 15, &mut settings) == NVAPI_OK {
                        let count = (settings.count as usize).min(NVAPI_MAX_THERMAL_SENSORS);
                        for i in 0..count {
                            let s = settings.sensor[i];
                            if (0..=130).contains(&s.current_temp) {
                                let label = if i == 0 {
                                    format!("{} Core Temp", gpu.name)
                                } else {
                                    format!("{} Sensor {}", gpu.name, i + 1)
                                };
                                out.sensors.push(SensorReading {
                                    id: format!("nvapi:gpu{}:temp{i}", gpu.index),
                                    name: label,
                                    source: gpu.name.clone(),
                                    kind: SensorKind::Temperature,
                                    value: s.current_temp as f32,
                                    unit: "C".into(),
                                    min_val: s.current_temp as f32,
                                    max_val: s.current_temp as f32,
                                    history: Vec::new(),
                                });
                            }
                        }
                    }
                }
            }

            // Modern RTX ClientFanCoolers status (per-fan RPM + duty %)
            let mut found_modern_fans = false;
            if let Some(status_fn) = self.get_coolers_status {
                unsafe {
                    let mut status: NvFanCoolersStatusV1 = std::mem::zeroed();
                    status.version = make_nvapi_version::<NvFanCoolersStatusV1>(1);
                    if status_fn(gpu.handle, &mut status) == NVAPI_OK && status.count > 0 {
                        found_modern_fans = true;
                        let count = (status.count as usize).min(NVAPI_MAX_FAN_COOLERS);
                        for i in 0..count {
                            let item = status.items[i];
                            out.fans.push(FanChannelSnapshot {
                                id: format!("nvapi:gpu{}:fan:{}", gpu.index, item.cooler_id),
                                device_id: format!("nvapi:gpu{}", gpu.index),
                                name: format!("{} Fan {}", gpu.name, i + 1),
                                source: gpu.name.clone(),
                                rpm: Some(item.current_rpm),
                                current_duty_pct: Some(item.current_level as f32),
                                target_duty_pct: None,
                                mode: FanControlMode::Auto,
                                controllable: self.set_coolers_control.is_some(),
                                active_sensor_name: None,
                                active_sensor_temp: None,
                                rpm_history: Vec::new(),
                                calibrating: false,
                                calibration_stage: None,
                                settings: Default::default(),
                            });
                        }
                    }
                }
            }

            // Fallback single tach reading if ClientFanCoolers wasn't returned
            if !found_modern_fans {
                if let Some(tach_fn) = self.get_tach {
                    unsafe {
                        let mut rpm: u32 = 0;
                        if tach_fn(gpu.handle, &mut rpm) == NVAPI_OK {
                            out.fans.push(FanChannelSnapshot {
                                id: format!("nvapi:gpu{}:fan:0", gpu.index),
                                device_id: format!("nvapi:gpu{}", gpu.index),
                                name: format!("{} Fan", gpu.name),
                                source: gpu.name.clone(),
                                rpm: Some(rpm),
                                current_duty_pct: None,
                                target_duty_pct: None,
                                mode: FanControlMode::Auto,
                                controllable: false,
                                active_sensor_name: None,
                                active_sensor_temp: None,
                                rpm_history: Vec::new(),
                                calibrating: false,
                                calibration_stage: None,
                                settings: Default::default(),
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Set a specific NVIDIA fan cooler to manual duty (`Some(pct)`) or restore Auto (`None`).
    pub fn set_fan_duty(&self, gpu_index: usize, cooler_id: u32, duty_pct: Option<f32>) -> bool {
        let Some(gpu) = self.gpus.iter().find(|g| g.index == gpu_index) else {
            return false;
        };
        let (Some(get_fn), Some(set_fn)) = (self.get_coolers_control, self.set_coolers_control) else {
            return false;
        };
        unsafe {
            let mut ctrl: NvFanCoolersControlV1 = std::mem::zeroed();
            ctrl.version = make_nvapi_version::<NvFanCoolersControlV1>(1);
            if get_fn(gpu.handle, &mut ctrl) != NVAPI_OK {
                return false;
            }
            let count = (ctrl.count as usize).min(NVAPI_MAX_FAN_COOLERS);
            let mut matched = false;
            for item in ctrl.items.iter_mut().take(count) {
                if item.cooler_id == cooler_id {
                    match duty_pct {
                        Some(pct) => {
                            item.control_mode = 1; // Manual
                            item.level = pct.round().clamp(0.0, 100.0) as u32;
                        }
                        None => {
                            item.control_mode = 0; // Auto / Firmware
                        }
                    }
                    matched = true;
                }
            }
            if !matched {
                return false;
            }
            set_fn(gpu.handle, &mut ctrl) == NVAPI_OK
        }
    }

    /// Failsafe: restore all GPU fans to automatic firmware control.
    pub fn restore_all_auto(&self) {
        let (Some(get_fn), Some(set_fn)) = (self.get_coolers_control, self.set_coolers_control) else {
            return;
        };
        for gpu in &self.gpus {
            unsafe {
                let mut ctrl: NvFanCoolersControlV1 = std::mem::zeroed();
                ctrl.version = make_nvapi_version::<NvFanCoolersControlV1>(1);
                if get_fn(gpu.handle, &mut ctrl) == NVAPI_OK {
                    let count = (ctrl.count as usize).min(NVAPI_MAX_FAN_COOLERS);
                    for item in ctrl.items.iter_mut().take(count) {
                        item.control_mode = 0;
                    }
                    let _ = set_fn(gpu.handle, &mut ctrl);
                }
            }
        }
    }
}

impl Drop for NvApiBackend {
    fn drop(&mut self) {
        self.restore_all_auto();
        unsafe {
            if !self.module.is_null() {
                FreeLibrary(self.module);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvapi_polls_safely_on_current_machine() {
        if let Some(nv) = NvApiBackend::try_init() {
            let tel = nv.poll();
            // On an NVIDIA machine, at least 1 GPU thermal sensor should be readable
            assert!(!tel.sensors.is_empty());
            println!("Detected NVIDIA telemetry: {:?}", tel.sensors);
            println!("Detected NVIDIA fans: {:?}", tel.fans);
        }
    }
}
