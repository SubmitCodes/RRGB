use anyhow::{Result, anyhow};
use rrgb_core::ipc::{read_frame_sync, write_frame_sync};
use rrgb_core::{DaemonStateSnapshot, IpcRequest, IpcResponse, PIPE_NAME};
use std::fs::{File, OpenOptions};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Lightweight synchronous Windows Named Pipe client for `rrgb-daemon`.
pub struct DaemonClient {
    pipe_name: String,
    conn: Option<File>,
}

impl DaemonClient {
    pub fn new(pipe_name: impl Into<String>) -> Self {
        Self {
            pipe_name: pipe_name.into(),
            conn: None,
        }
    }

    pub fn connect(&mut self) -> Result<()> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_name)?;
        self.conn = Some(file);
        Ok(())
    }

    pub fn is_connected(&self) -> bool {
        self.conn.is_some()
    }

    pub fn disconnect(&mut self) {
        self.conn = None;
    }

    /// Ensure `rrgb-daemon` is reachable, launching a sibling `rrgb-daemon.exe` if stopped.
    pub fn ensure_connected_or_launch(&mut self) -> Result<()> {
        if self.connect().is_ok() {
            return Ok(());
        }
        launch_daemon_binary();
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            if self.connect().is_ok() {
                if matches!(self.request(&IpcRequest::Ping), Ok(IpcResponse::Pong)) {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(80));
        }
        Err(anyhow!("Could not connect to rrgb-daemon on {}", self.pipe_name))
    }

    pub fn request(&mut self, req: &IpcRequest) -> Result<IpcResponse> {
        if self.conn.is_none() {
            self.connect()?;
        }
        let res = {
            let file = self.conn.as_mut().unwrap();
            write_frame_sync(file, req)
                .and_then(|_| read_frame_sync::<_, IpcResponse>(file))
        };
        match res {
            Ok(resp) => Ok(resp),
            Err(e) => {
                // Drop broken handle so next call can reconnect cleanly.
                self.conn = None;
                Err(anyhow!("IPC request failed: {e}"))
            }
        }
    }

    pub fn fetch_state(&mut self) -> Result<DaemonStateSnapshot> {
        match self.request(&IpcRequest::GetState)? {
            IpcResponse::State(state) => Ok(*state),
            IpcResponse::Error(msg) => Err(anyhow!(msg)),
            other => Err(anyhow!("unexpected IPC response: {other:?}")),
        }
    }

    pub fn fetch_preview(&mut self, width: u32, height: u32) -> Result<(u32, u32, Vec<u8>)> {
        match self.request(&IpcRequest::GetPreviewFrame { width, height })? {
            IpcResponse::PreviewFrame {
                width,
                height,
                rgb_bytes,
            } => Ok((width, height, rgb_bytes)),
            IpcResponse::Error(msg) => Err(anyhow!(msg)),
            other => Err(anyhow!("unexpected preview response: {other:?}")),
        }
    }
}

impl Default for DaemonClient {
    fn default() -> Self {
        Self::new(PIPE_NAME)
    }
}

fn launch_daemon_binary() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let daemon = dir.join("rrgb-daemon.exe");
            if daemon.exists() {
                let _ = Command::new(daemon)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                return;
            }
        }
    }
    let _ = Command::new("rrgb-daemon.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Returns current UI process Working Set (RSS) in bytes.
pub fn current_ui_rss_bytes() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) != 0 {
            counters.WorkingSetSize as u64
        } else {
            0
        }
    }
}
