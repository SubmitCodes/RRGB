use std::path::Path;
use std::ptr;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::CreateFileW;

/// Checks if the signed PawnIO kernel driver (`\Device\PawnIO` / `PawnIO.sys`) is installed.
pub fn is_pawnio_installed() -> bool {
    if Path::new(r"C:\Program Files\PawnIO").exists()
        || Path::new(r"C:\Windows\System32\drivers\PawnIO.sys").exists()
    {
        return true;
    }
    let path: Vec<u16> = "\\\\.\\PawnIO\0".encode_utf16().collect();
    unsafe {
        let h = CreateFileW(
            path.as_ptr(),
            0,
            0,
            ptr::null(),
            3, // OPEN_EXISTING
            0,
            ptr::null_mut(),
        );
        if h != INVALID_HANDLE_VALUE && !h.is_null() {
            CloseHandle(h);
            true
        } else {
            GetLastError() == 5 // ACCESS_DENIED still means the device exists
        }
    }
}
