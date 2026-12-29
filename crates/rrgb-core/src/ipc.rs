use crate::config::AppConfig;
use crate::effects::EffectConfig;
use crate::model::{
    ComponentDef, DaemonMetrics, DeviceSnapshot, LayoutPlacement, ParamValue, PluginDiagnostic,
};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use thiserror::Error;

pub const PIPE_NAME: &str = r"\\.\pipe\rrgb";
pub const MAX_IPC_FRAME_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("IPC frame too large: {0} bytes")]
    FrameTooLarge(usize),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaemonStateSnapshot {
    pub config: AppConfig,
    pub devices: Vec<DeviceSnapshot>,
    pub diagnostics: Vec<PluginDiagnostic>,
    pub available_components: Vec<ComponentDef>,
    pub metrics: DaemonMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "payload")]
pub enum IpcRequest {
    Ping,
    GetState,
    SetEffect(EffectConfig),
    SetBrightness(f32),
    SetTargetFps(u32),
    SetPaused(bool),
    SetPlacement {
        target_id: String,
        placement: LayoutPlacement,
    },
    SetDeviceParam {
        device_id: String,
        property: String,
        value: ParamValue,
    },
    SetChannelComponents {
        device_id: String,
        channel_name: String,
        components: Vec<String>,
    },
    SetPluginDirs {
        plugin_dirs: Vec<PathBuf>,
        component_dirs: Vec<PathBuf>,
    },
    ReloadPlugins,
    GetPreviewFrame {
        width: u32,
        height: u32,
    },
    ShutdownDaemon,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", content = "payload")]
pub enum IpcResponse {
    Pong,
    Ok,
    State(Box<DaemonStateSnapshot>),
    PreviewFrame {
        width: u32,
        height: u32,
        rgb_bytes: Vec<u8>,
    },
    Error(String),
}

/// Encode a value into a length-prefixed (`u32` little-endian) JSON frame.
pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, IpcError> {
    let payload = serde_json::to_vec(value)?;
    if payload.len() > MAX_IPC_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(payload.len()));
    }
    let mut buf = Vec::with_capacity(4 + payload.len());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(&payload);
    Ok(buf)
}

/// Write a length-prefixed JSON frame to a synchronous writer.
pub fn write_frame_sync<W: Write, T: Serialize>(writer: &mut W, value: &T) -> Result<(), IpcError> {
    let frame = encode_frame(value)?;
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

/// Read a length-prefixed JSON frame from a synchronous reader.
pub fn read_frame_sync<R: Read, T: for<'de> Deserialize<'de>>(
    reader: &mut R,
) -> Result<T, IpcError> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_IPC_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge(len));
    }
    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload)?;
    Ok(serde_json::from_slice(&payload)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn ipc_framing_round_trips_requests_and_responses() {
        let req = IpcRequest::SetPlacement {
            target_id: "hid:0b05:1889:0".into(),
            placement: LayoutPlacement {
                x: 120.0,
                y: 60.0,
                scale: 8.0,
                rotation_deg: 45.0,
                enabled: true,
            },
        };
        let bytes = encode_frame(&req).unwrap();
        let mut cursor = Cursor::new(bytes);
        let decoded: IpcRequest = read_frame_sync(&mut cursor).unwrap();
        assert_eq!(decoded, req);

        let resp = IpcResponse::PreviewFrame {
            width: 2,
            height: 2,
            rgb_bytes: vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255],
        };
        let mut buf = Vec::new();
        write_frame_sync(&mut buf, &resp).unwrap();
        let mut rcursor = Cursor::new(buf);
        let decoded_resp: IpcResponse = read_frame_sync(&mut rcursor).unwrap();
        assert_eq!(decoded_resp, resp);
    }
}
