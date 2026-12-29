//! Native Windows PawnIO SMBus interface + SMBIOS Type 17 RAM detector.
//!
//! Embeds the LGPL-2.1 signed PawnIO SMBus modules (`SmbusI801.bin` for Intel PCH
//! and `SmbusPIIX4.bin` for AMD) and communicates directly with `\Device\PawnIO`
//! over Win32/NT IOCTLs with zero external DLL dependencies.

use anyhow::{Result, anyhow};
use rrgb_core::DetectedRamModule;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;
use windows_sys::Win32::System::Threading::{
    CreateMutexA, GetCurrentProcess, INFINITE, OpenProcessToken, ReleaseMutex, WaitForSingleObject,
};

const SMBUS_I801_BIN: &[u8] = include_bytes!("../blobs/SmbusI801.bin");
const SMBUS_PIIX4_BIN: &[u8] = include_bytes!("../blobs/SmbusPIIX4.bin");

// From PawnIO/include/pawnio_um.h:
// k_device_type = 41394 (0xA1B2), METHOD_BUFFERED (0), FILE_ANY_ACCESS (0)
const IOCTL_PIO_LOAD_BINARY: u32 = (41394 << 16) | (0x821 << 2);
const IOCTL_PIO_EXECUTE_FN: u32 = (41394 << 16) | (0x841 << 2);

const I2C_SMBUS_WRITE: u64 = 0;
const I2C_SMBUS_READ: u64 = 1;

const I2C_SMBUS_BYTE_DATA: u64 = 2;
const I2C_SMBUS_WORD_DATA: u64 = 3;
const I2C_SMBUS_BLOCK_DATA: u64 = 5;

const PAWNIO_SLEEPMODE_ALWAYSSLEEP: u64 = 2;

const GLOBAL_SMBUS_MUTEX: &[u8] = b"Global\\Access_SMBUS.HTP.Method\0";

/// Abstract SMBus interface implemented by PawnIO (and mocks in unit tests).
pub trait SmbusInterface: Send + Sync {
    fn bus_name(&self) -> &str;
    fn pci_vendor(&self) -> u16;
    fn pci_device(&self) -> u16;
    fn read_byte_data(&self, addr: u8, cmd: u8) -> Result<u8>;
    fn write_byte_data(&self, addr: u8, cmd: u8, val: u8) -> Result<()>;
    fn write_word_data(&self, addr: u8, cmd: u8, val: u16) -> Result<()>;
    fn write_block_data(&self, addr: u8, cmd: u8, data: &[u8]) -> Result<()>;
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root_directory: HANDLE,
    object_name: *const UnicodeString,
    attributes: u32,
    security_descriptor: *const c_void,
    security_quality_of_service: *const c_void,
}

#[repr(C)]
struct IoStatusBlock {
    status: i32,
    information: usize,
}

type NtOpenFileFn = unsafe extern "system" fn(
    file_handle: *mut HANDLE,
    desired_access: u32,
    object_attributes: *const ObjectAttributes,
    io_status_block: *mut IoStatusBlock,
    share_access: u32,
    open_options: u32,
) -> i32;

fn open_pawnio_device() -> Result<HANDLE> {
    // Prefer \Device\PawnIO via NtOpenFile (official PawnIOLib path for 2.0-2.2+)
    let device_utf16: Vec<u16> = "\\Device\\PawnIO".encode_utf16().collect();
    let byte_len = (device_utf16.len() * 2) as u16;
    let ustr = UnicodeString {
        length: byte_len,
        maximum_length: byte_len + 2,
        buffer: device_utf16.as_ptr(),
    };
    let obj_attr = ObjectAttributes {
        length: std::mem::size_of::<ObjectAttributes>() as u32,
        root_directory: ptr::null_mut(),
        object_name: &ustr,
        attributes: 0x40, // OBJ_CASE_INSENSITIVE
        security_descriptor: ptr::null(),
        security_quality_of_service: ptr::null(),
    };
    let mut iosb = IoStatusBlock {
        status: 0,
        information: 0,
    };
    let mut handle: HANDLE = ptr::null_mut();

    unsafe {
        let ntdll = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
        if !ntdll.is_null() {
            if let Some(proc_ptr) = GetProcAddress(ntdll, b"NtOpenFile\0".as_ptr()) {
                let nt_open_file: NtOpenFileFn = std::mem::transmute(proc_ptr);
                let status = nt_open_file(
                    &mut handle,
                    FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                    &obj_attr,
                    &mut iosb,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    0,
                );
                if status >= 0 && !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                    return Ok(handle);
                }
                if status == -1073741790i32 /* STATUS_ACCESS_DENIED (0xC0000022) */ {
                    return Err(anyhow!(
                        "Access denied opening PawnIO driver — run rrgb-daemon as Administrator"
                    ));
                }
            }
        }

        // Fallback to \\.\PawnIO DOS device symlink
        let dos_path: Vec<u16> = "\\\\.\\PawnIO\0".encode_utf16().collect();
        let h = CreateFileW(
            dos_path.as_ptr(),
            FILE_GENERIC_READ | FILE_GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if h != INVALID_HANDLE_VALUE && !h.is_null() {
            return Ok(h);
        }
        let err = GetLastError();
        if err == 5 {
            return Err(anyhow!(
                "Access denied opening PawnIO driver — run rrgb-daemon as Administrator"
            ));
        }
        Err(anyhow!("PawnIO driver not installed (Win32 error {err})"))
    }
}

/// Returns true if the signed PawnIO kernel driver appears installed on this PC.
pub fn is_pawnio_driver_present() -> bool {
    if std::path::Path::new(r"C:\Program Files\PawnIO").exists()
        || std::path::Path::new(r"C:\Windows\System32\drivers\PawnIO.sys").exists()
    {
        return true;
    }
    match open_pawnio_device() {
        Ok(h) => {
            unsafe {
                CloseHandle(h);
            }
            true
        }
        Err(e) => e.to_string().contains("Access denied"),
    }
}

/// Returns true if the current process is running with Administrator elevation.
pub fn is_process_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut _ as *mut c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
}

pub struct PawnIoSmbus {
    handle: HANDLE,
    global_mutex: HANDLE,
    local_lock: Mutex<()>,
    bus_name: String,
    pci_vendor: u16,
    pci_device: u16,
}

// SAFETY: Access to HANDLE is serialized by `local_lock` + Windows global SMBus mutex.
unsafe impl Send for PawnIoSmbus {}
unsafe impl Sync for PawnIoSmbus {}

impl Drop for PawnIoSmbus {
    fn drop(&mut self) {
        unsafe {
            if !self.global_mutex.is_null() && self.global_mutex != INVALID_HANDLE_VALUE {
                CloseHandle(self.global_mutex);
            }
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                CloseHandle(self.handle);
            }
        }
    }
}

impl PawnIoSmbus {
    fn load_module(blob: &[u8], fallback_label: &str, piix4_port: Option<u64>) -> Result<Self> {
        let handle = open_pawnio_device()?;
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_PIO_LOAD_BINARY,
                blob.as_ptr() as *const c_void,
                blob.len() as u32,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            unsafe {
                CloseHandle(handle);
            }
            return Err(anyhow!(
                "PawnIO module {fallback_label} load failed (Win32 error {err})"
            ));
        }

        let global_mutex = unsafe { CreateMutexA(ptr::null(), 0, GLOBAL_SMBUS_MUTEX.as_ptr()) };

        let mut bus = Self {
            handle,
            global_mutex,
            local_lock: Mutex::new(()),
            bus_name: format!("PawnIO SMBus {fallback_label}"),
            pci_vendor: 0,
            pci_device: 0,
        };

        if let Some(port) = piix4_port {
            let mut out = [0u64; 1];
            bus.execute("ioctl_piix4_port_sel", &[port], &mut out)?;
        }

        // Read PCI identity & name from the loaded PawnIO module
        let mut id_out = [0u64; 3];
        if bus.execute("ioctl_identity", &[0], &mut id_out).is_ok() {
            bus.pci_vendor = (id_out[2] & 0xFFFF) as u16;
            bus.pci_device = ((id_out[2] >> 16) & 0xFFFF) as u16;
            let name_bytes = id_out[0].to_le_bytes();
            let raw_name = String::from_utf8_lossy(&name_bytes)
                .trim_end_matches('\0')
                .trim()
                .to_string();
            if !raw_name.is_empty() {
                bus.bus_name = format!(
                    "PawnIO SMBus {} ({:04X}:{:04X})",
                    raw_name, bus.pci_vendor, bus.pci_device
                );
            }
        }

        // Prefer low-CPU sleep mode during SMBus waits (matches OpenRGB default)
        let mut unused = [0u64; 1];
        let _ = bus.execute(
            "ioctl_set_sleep_mode",
            &[PAWNIO_SLEEPMODE_ALWAYSSLEEP],
            &mut unused,
        );

        Ok(bus)
    }

    fn execute(&self, fn_name: &str, in_vals: &[u64], out_vals: &mut [u64]) -> Result<usize> {
        let name_bytes = fn_name.as_bytes();
        if name_bytes.len() >= 32 {
            return Err(anyhow!("PawnIO fn name too long: {fn_name}"));
        }
        let mut in_buf = vec![0u8; 32 + in_vals.len() * 8];
        in_buf[..name_bytes.len()].copy_from_slice(name_bytes);
        for (i, &v) in in_vals.iter().enumerate() {
            in_buf[32 + i * 8..32 + (i + 1) * 8].copy_from_slice(&v.to_le_bytes());
        }

        let mut returned: u32 = 0;
        let out_ptr = if out_vals.is_empty() {
            ptr::null_mut()
        } else {
            out_vals.as_mut_ptr() as *mut c_void
        };
        let out_bytes = (out_vals.len() * 8) as u32;

        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_PIO_EXECUTE_FN,
                in_buf.as_ptr() as *const c_void,
                in_buf.len() as u32,
                out_ptr,
                out_bytes,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(anyhow!("PawnIO {fn_name} failed (Win32 error {err})"));
        }
        Ok((returned as usize) / 8)
    }

    fn lock_global_smbus(&self) -> Option<HANDLE> {
        if self.global_mutex.is_null() || self.global_mutex == INVALID_HANDLE_VALUE {
            return None;
        }
        let res = unsafe { WaitForSingleObject(self.global_mutex, INFINITE) };
        if res == WAIT_OBJECT_0 || res == WAIT_ABANDONED {
            Some(self.global_mutex)
        } else {
            None
        }
    }

    fn xfer(&self, in_vals: &[u64], out_vals: &mut [u64]) -> Result<()> {
        let _guard = self.local_lock.lock().unwrap();
        let locked_mutex = self.lock_global_smbus();
        let res = self.execute("ioctl_smbus_xfer", in_vals, out_vals);
        if let Some(m) = locked_mutex {
            unsafe {
                ReleaseMutex(m);
            }
        }
        res.map(|_| ())
    }
}

impl SmbusInterface for PawnIoSmbus {
    fn bus_name(&self) -> &str {
        &self.bus_name
    }

    fn pci_vendor(&self) -> u16 {
        self.pci_vendor
    }

    fn pci_device(&self) -> u16 {
        self.pci_device
    }

    fn read_byte_data(&self, addr: u8, cmd: u8) -> Result<u8> {
        let input = [
            addr as u64,
            I2C_SMBUS_READ,
            cmd as u64,
            I2C_SMBUS_BYTE_DATA,
            0,
            0,
            0,
            0,
            0,
        ];
        let mut out = [0u64; 5];
        self.xfer(&input, &mut out)?;
        Ok((out[0] & 0xFF) as u8)
    }

    fn write_byte_data(&self, addr: u8, cmd: u8, val: u8) -> Result<()> {
        let input = [
            addr as u64,
            I2C_SMBUS_WRITE,
            cmd as u64,
            I2C_SMBUS_BYTE_DATA,
            val as u64,
            0,
            0,
            0,
            0,
        ];
        let mut out = [0u64; 5];
        self.xfer(&input, &mut out)
    }

    fn write_word_data(&self, addr: u8, cmd: u8, val: u16) -> Result<()> {
        let input = [
            addr as u64,
            I2C_SMBUS_WRITE,
            cmd as u64,
            I2C_SMBUS_WORD_DATA,
            val as u64,
            0,
            0,
            0,
            0,
        ];
        let mut out = [0u64; 5];
        self.xfer(&input, &mut out)
    }

    fn write_block_data(&self, addr: u8, cmd: u8, data: &[u8]) -> Result<()> {
        let len = data.len().min(32);
        let mut packed = [0u8; 40];
        packed[0] = len as u8;
        packed[1..1 + len].copy_from_slice(&data[..len]);

        let mut input = [0u64; 9];
        input[0] = addr as u64;
        input[1] = I2C_SMBUS_WRITE;
        input[2] = cmd as u64;
        input[3] = I2C_SMBUS_BLOCK_DATA;
        for i in 0..5 {
            let chunk: [u8; 8] = packed[i * 8..(i + 1) * 8].try_into().unwrap();
            input[4 + i] = u64::from_le_bytes(chunk);
        }
        let mut out = [0u64; 5];
        self.xfer(&input, &mut out)
    }
}

pub struct SmbusProbeResult {
    pub buses: Vec<Arc<dyn SmbusInterface>>,
    pub error: Option<String>,
}

/// Discovers available SMBus host controllers via PawnIO (Intel i801, AMD PIIX4).
pub fn discover_smbus_buses() -> SmbusProbeResult {
    let mut buses: Vec<Arc<dyn SmbusInterface>> = Vec::new();
    let mut first_err: Option<String> = None;

    match PawnIoSmbus::load_module(SMBUS_I801_BIN, "i801", None) {
        Ok(bus) => buses.push(Arc::new(bus)),
        Err(e) => first_err = Some(e.to_string()),
    }

    if buses.is_empty() {
        for port in [0u64, 1u64] {
            match PawnIoSmbus::load_module(SMBUS_PIIX4_BIN, "PIIX4", Some(port)) {
                Ok(bus) => buses.push(Arc::new(bus)),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e.to_string());
                    }
                }
            }
        }
    }

    SmbusProbeResult {
        error: if buses.is_empty() { first_err } else { None },
        buses,
    }
}

/// Reads installed physical RAM DIMMs directly from Windows SMBIOS Type 17 firmware tables.
/// Works without Administrator privileges and without PawnIO installed.
pub fn detect_installed_ram_modules() -> Vec<DetectedRamModule> {
    let provider = u32::from_be_bytes(*b"RSMB");
    let needed = unsafe { GetSystemFirmwareTable(provider, 0, ptr::null_mut(), 0) };
    if needed < 8 || needed > 2 * 1024 * 1024 {
        return Vec::new();
    }
    let mut buf = vec![0u8; needed as usize];
    let written = unsafe { GetSystemFirmwareTable(provider, 0, buf.as_mut_ptr(), needed) };
    if written < 8 {
        return Vec::new();
    }
    parse_smbios_type17(&buf[..written as usize])
}

/// Parses raw Windows `RSMB` firmware table bytes and extracts populated Type 17 memory sticks.
pub fn parse_smbios_type17(raw: &[u8]) -> Vec<DetectedRamModule> {
    if raw.len() < 8 {
        return Vec::new();
    }
    let table_len = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    let end = (8 + table_len).min(raw.len());
    let data = &raw[8..end];

    let mut out = Vec::new();
    let mut pos = 0usize;

    while pos + 4 <= data.len() {
        let stype = data[pos];
        let slen = data[pos + 1] as usize;
        if slen < 4 || pos + slen > data.len() {
            break;
        }
        let body = &data[pos..pos + slen];

        // Collect 1-indexed null-terminated strings following the formatted structure
        let mut strings: Vec<String> = Vec::new();
        let mut s_pos = pos + slen;
        while s_pos < data.len() {
            if data[s_pos] == 0 {
                if strings.is_empty() {
                    // Empty string section ends with double NUL (0x00, 0x00)
                    s_pos += 1;
                    if s_pos < data.len() && data[s_pos] == 0 {
                        s_pos += 1;
                    }
                } else {
                    s_pos += 1;
                }
                break;
            }
            let start = s_pos;
            while s_pos < data.len() && data[s_pos] != 0 {
                s_pos += 1;
            }
            let s = String::from_utf8_lossy(&data[start..s_pos]).trim().to_string();
            strings.push(s);
            if s_pos < data.len() {
                s_pos += 1; // consume NUL
            }
            if s_pos < data.len() && data[s_pos] == 0 {
                s_pos += 1; // consume terminating NUL
                break;
            }
        }
        pos = s_pos;

        if stype == 127 {
            break; // End-of-table
        }
        if stype != 17 || body.len() < 18 {
            continue;
        }

        let size_raw = u16::from_le_bytes([body[12], body[13]]);
        if size_raw == 0 || size_raw == 0xFFFF {
            continue; // Empty slot or unknown
        }
        let size_mb = if size_raw == 0x7FFF && body.len() >= 32 {
            u32::from_le_bytes([body[28], body[29], body[30], body[31]]) & 0x7FFF_FFFF
        } else if (size_raw & 0x8000) != 0 {
            ((size_raw & 0x7FFF) as u32) / 1024
        } else {
            size_raw as u32
        };

        let get_str = |idx_offset: usize| -> String {
            body.get(idx_offset)
                .copied()
                .filter(|&i| i > 0)
                .and_then(|i| strings.get((i - 1) as usize))
                .cloned()
                .unwrap_or_default()
        };

        let slot = get_str(16);
        let speed_mts = if body.len() >= 23 {
            u16::from_le_bytes([body[21], body[22]]) as u32
        } else {
            0
        };
        let manufacturer = get_str(23);
        let part_number = get_str(26);

        let rgb_likely = is_likely_rgb_ram(&manufacturer, &part_number);
        out.push(DetectedRamModule {
            slot,
            manufacturer,
            part_number,
            size_mb,
            speed_mts,
            rgb_likely,
        });
    }

    out
}

fn is_likely_rgb_ram(manufacturer: &str, part: &str) -> bool {
    let m = manufacturer.to_ascii_lowercase();
    let p = part.to_ascii_uppercase();
    // Corsair Vengeance RGB Pro (CMW), Pro SL (CMH), RS (CMG), Dominator (CMT), Vengeance DDR5 RGB (CMH/CMP)
    if m.contains("corsair")
        && (p.starts_with("CMW")
            || p.starts_with("CMH")
            || p.starts_with("CMT")
            || p.starts_with("CMG")
            || p.starts_with("CMP")
            || p.starts_with("CMR"))
    {
        return true;
    }
    // G.Skill Trident Z / Royal / Neo RGB, Kingston Fury RGB, Crucial Ballistix RGB, TeamGroup Delta RGB
    p.contains("RGB")
        || p.starts_with("F4-") && p.ends_with("R")
        || p.starts_with("F5-") && p.contains("TZ5R")
        || p.starts_with("KF") && p.contains("AK")
        || p.starts_with("BL") && p.contains("L")
        || p.starts_with("TF")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_smbios_type17_corsair_vengeance_pro() {
        // Minimal RSMB header (8 bytes) + one Type 17 struct (28 bytes) + 3 strings + Type 127 end
        let mut body = vec![0u8; 28];
        body[0] = 17; // Type 17
        body[1] = 28; // Length
        body[12..14].copy_from_slice(&8192u16.to_le_bytes()); // 8192 MB
        body[16] = 1; // DeviceLocator = string 1
        body[21..23].copy_from_slice(&3600u16.to_le_bytes()); // 3600 MT/s
        body[23] = 2; // Manufacturer = string 2
        body[26] = 3; // PartNumber = string 3

        let mut table = Vec::new();
        table.extend_from_slice(&body);
        table.extend_from_slice(b"DIMM_A2\0Corsair\0CMW16GX4M2C3600C18\0\0");
        table.extend_from_slice(&[127, 4, 0, 0, 0, 0]);

        let mut raw = vec![0u8; 8];
        raw[4..8].copy_from_slice(&(table.len() as u32).to_le_bytes());
        raw.extend_from_slice(&table);

        let mods = parse_smbios_type17(&raw);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].manufacturer, "Corsair");
        assert_eq!(mods[0].part_number, "CMW16GX4M2C3600C18");
        assert_eq!(mods[0].size_mb, 8192);
        assert_eq!(mods[0].speed_mts, 3600);
        assert!(mods[0].rgb_likely);
    }
}
