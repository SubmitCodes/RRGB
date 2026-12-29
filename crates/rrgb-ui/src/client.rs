//! Zero-blocking background Named Pipe IPC client for `rrgb-ui`.
//!
//! All Named Pipe I/O runs on a dedicated worker thread (`rrgb-ui-ipc`) so the egui
//! render loop NEVER stalls on I/O, keeping drag, resize, and hover interactions locked
//! to native monitor refresh rate (60–144 FPS).

use anyhow::{Result, anyhow};
use rrgb_core::ipc::{read_frame_sync, write_frame_sync};
use rrgb_core::{DaemonStateSnapshot, IpcRequest, IpcResponse, PIPE_NAME};
use std::fs::{File, OpenOptions};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

enum WorkerMsg {
    Request {
        req: IpcRequest,
        refresh_after: bool,
    },
    ReconnectOrLaunch,
    Disconnect,
    Stop,
}

#[derive(Default)]
struct SharedIpcState {
    latest_snapshot: Option<Arc<DaemonStateSnapshot>>,
    snapshot_seq: u64,
    connection_error: Option<String>,
    connected: bool,
}

/// Non-blocking IPC facade used directly by the egui render thread.
pub struct DaemonClient {
    tx: Sender<WorkerMsg>,
    shared: Arc<Mutex<SharedIpcState>>,
    last_seen_seq: u64,
}

impl DaemonClient {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel::<WorkerMsg>();
        let shared = Arc::new(Mutex::new(SharedIpcState::default()));
        let shared_bg = Arc::clone(&shared);

        let _ = thread::Builder::new()
            .name("rrgb-ui-ipc".into())
            .spawn(move || ipc_worker_loop(rx, shared_bg, ctx));

        // Immediately connect or auto-launch daemon on background thread
        let _ = tx.send(WorkerMsg::ReconnectOrLaunch);

        Self {
            tx,
            shared,
            last_seen_seq: 0,
        }
    }

    /// Fire-and-forget non-blocking command push. Returns immediately in < 1 us.
    pub fn send(&self, req: IpcRequest) {
        let refresh_after = !matches!(
            req,
            IpcRequest::SetPlacement { .. }
                | IpcRequest::SetBrightness(_)
                | IpcRequest::SetEffect(_)
                | IpcRequest::SetTargetFps(_)
                | IpcRequest::IdentifyDevice(_)
        );
        let _ = self.tx.send(WorkerMsg::Request { req, refresh_after });
    }

    /// Send a request and force an immediate background state refresh afterward.
    pub fn send_and_refresh(&self, req: IpcRequest) {
        let _ = self.tx.send(WorkerMsg::Request {
            req,
            refresh_after: true,
        });
    }

    pub fn reconnect_or_launch(&self) {
        let _ = self.tx.send(WorkerMsg::ReconnectOrLaunch);
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(WorkerMsg::Disconnect);
    }

    /// Non-blocking poll of any newer daemon state snapshot produced by the background thread.
    pub fn take_newer_state(&mut self) -> Option<DaemonStateSnapshot> {
        let guard = self.shared.try_lock().ok()?;
        if guard.snapshot_seq > self.last_seen_seq {
            self.last_seen_seq = guard.snapshot_seq;
            return guard.latest_snapshot.as_ref().map(|arc| (**arc).clone());
        }
        None
    }

    pub fn connection_error(&self) -> Option<String> {
        self.shared
            .try_lock()
            .ok()
            .and_then(|g| g.connection_error.clone())
    }
}

impl Drop for DaemonClient {
    fn drop(&mut self) {
        let _ = self.tx.send(WorkerMsg::Stop);
    }
}

struct SyncPipe {
    pipe_name: String,
    conn: Option<File>,
}

impl SyncPipe {
    fn new(pipe_name: &str) -> Self {
        Self {
            pipe_name: pipe_name.to_string(),
            conn: None,
        }
    }

    fn connect(&mut self) -> Result<()> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_name)?;
        self.conn = Some(file);
        Ok(())
    }

    fn ensure_connected_or_launch(&mut self) -> Result<()> {
        if self.connect().is_ok() {
            return Ok(());
        }
        launch_daemon_binary(false);
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            if self.connect().is_ok()
                && matches!(self.request(&IpcRequest::Ping), Ok(IpcResponse::Pong))
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(75));
        }
        Err(anyhow!("Could not connect to rrgb-daemon on {}", self.pipe_name))
    }

    fn request(&mut self, req: &IpcRequest) -> Result<IpcResponse> {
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
                self.conn = None;
                Err(anyhow!("IPC request failed: {e}"))
            }
        }
    }

    fn fetch_state(&mut self) -> Result<DaemonStateSnapshot> {
        match self.request(&IpcRequest::GetState)? {
            IpcResponse::State(state) => Ok(*state),
            IpcResponse::Error(msg) => Err(anyhow!(msg)),
            other => Err(anyhow!("unexpected IPC response: {other:?}")),
        }
    }
}

fn coalesce_requests(pending: Vec<(IpcRequest, bool)>) -> Vec<(IpcRequest, bool)> {
    let mut out: Vec<(IpcRequest, bool)> = Vec::with_capacity(pending.len());
    for (req, refresh) in pending {
        let replaced = match &req {
            IpcRequest::SetPlacement { target_id, .. } => {
                if let Some(slot) = out.iter_mut().rev().find(|(r, _)| {
                    matches!(r, IpcRequest::SetPlacement { target_id: id, .. } if id == target_id)
                }) {
                    slot.0 = req.clone();
                    slot.1 |= refresh;
                    true
                } else {
                    false
                }
            }
            IpcRequest::SetBrightness(_) => {
                if let Some(slot) = out
                    .iter_mut()
                    .rev()
                    .find(|(r, _)| matches!(r, IpcRequest::SetBrightness(_)))
                {
                    slot.0 = req.clone();
                    slot.1 |= refresh;
                    true
                } else {
                    false
                }
            }
            IpcRequest::SetEffect(_) => {
                if let Some(slot) = out
                    .iter_mut()
                    .rev()
                    .find(|(r, _)| matches!(r, IpcRequest::SetEffect(_)))
                {
                    slot.0 = req.clone();
                    slot.1 |= refresh;
                    true
                } else {
                    false
                }
            }
            IpcRequest::SetTargetFps(_) => {
                if let Some(slot) = out
                    .iter_mut()
                    .rev()
                    .find(|(r, _)| matches!(r, IpcRequest::SetTargetFps(_)))
                {
                    slot.0 = req.clone();
                    slot.1 |= refresh;
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if !replaced {
            out.push((req, refresh));
        }
    }
    out
}

fn ipc_worker_loop(rx: Receiver<WorkerMsg>, shared: Arc<Mutex<SharedIpcState>>, ctx: egui::Context) {
    let mut pipe = SyncPipe::new(PIPE_NAME);
    let mut last_poll = Instant::now() - Duration::from_secs(5);
    let poll_interval = Duration::from_millis(650);

    loop {
        let mut batch: Vec<(IpcRequest, bool)> = Vec::new();
        let mut want_refresh = false;
        let mut want_reconnect = false;
        let mut want_disconnect = false;

        let wait_timeout = poll_interval.saturating_sub(last_poll.elapsed());
        match rx.recv_timeout(wait_timeout.min(Duration::from_millis(80))) {
            Ok(msg) => match msg {
                WorkerMsg::Stop => return,
                WorkerMsg::Request { req, refresh_after } => batch.push((req, refresh_after)),
                WorkerMsg::ReconnectOrLaunch => want_reconnect = true,
                WorkerMsg::Disconnect => want_disconnect = true,
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }

        // Drain any queued messages so rapid drag bursts coalesce into a single IPC write
        while let Ok(msg) = rx.try_recv() {
            match msg {
                WorkerMsg::Stop => return,
                WorkerMsg::Request { req, refresh_after } => batch.push((req, refresh_after)),
                WorkerMsg::ReconnectOrLaunch => want_reconnect = true,
                WorkerMsg::Disconnect => want_disconnect = true,
            }
        }

        if want_disconnect {
            pipe.conn = None;
            let mut st = shared.lock().unwrap();
            st.connected = false;
            ctx.request_repaint();
            continue;
        }

        if want_reconnect {
            match pipe.ensure_connected_or_launch() {
                Ok(()) => {
                    let mut st = shared.lock().unwrap();
                    st.connected = true;
                    st.connection_error = None;
                    want_refresh = true;
                }
                Err(e) => {
                    let mut st = shared.lock().unwrap();
                    st.connected = false;
                    st.connection_error = Some(e.to_string());
                    ctx.request_repaint();
                }
            }
        }

        let coalesced = coalesce_requests(batch);
        for (req, refresh_after) in coalesced {
            let is_shutdown = matches!(req, IpcRequest::ShutdownDaemon);
            match pipe.request(&req) {
                Ok(_) => {
                    if is_shutdown {
                        pipe.conn = None;
                        let mut st = shared.lock().unwrap();
                        st.connected = false;
                        st.latest_snapshot = None;
                        st.snapshot_seq += 1;
                    } else if refresh_after {
                        want_refresh = true;
                    }
                }
                Err(e) => {
                    let mut st = shared.lock().unwrap();
                    st.connected = false;
                    st.connection_error = Some(e.to_string());
                }
            }
        }

        if want_refresh || (pipe.conn.is_some() && last_poll.elapsed() >= poll_interval) {
            if pipe.conn.is_some() {
                match pipe.fetch_state() {
                    Ok(snap) => {
                        let mut st = shared.lock().unwrap();
                        st.latest_snapshot = Some(Arc::new(snap));
                        st.snapshot_seq += 1;
                        st.connected = true;
                        st.connection_error = None;
                    }
                    Err(e) => {
                        let mut st = shared.lock().unwrap();
                        st.connected = false;
                        st.connection_error = Some(e.to_string());
                    }
                }
                last_poll = Instant::now();
                ctx.request_repaint();
            }
        }
    }
}

pub fn launch_daemon_binary(elevated: bool) {
    let daemon_path = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("rrgb-daemon.exe")))
        .filter(|p| p.exists());

    if elevated {
        let exe_str = daemon_path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "rrgb-daemon.exe".to_string());
        let escaped = exe_str.replace('\'', "''");
        let _ = Command::new("powershell")
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &format!("Start-Process -FilePath '{escaped}' -Verb RunAs"),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        return;
    }

    if let Some(daemon) = daemon_path {
        let _ = Command::new(daemon)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        return;
    }
    let _ = Command::new("rrgb-daemon.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Opens a URL in the user's default Windows browser (e.g., official PawnIO installer).
pub fn open_url_in_browser(url: &str) {
    let _ = Command::new("cmd")
        .args(["/C", "start", "", url])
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
