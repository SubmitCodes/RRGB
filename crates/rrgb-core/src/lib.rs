pub mod canvas;
pub mod config;
pub mod effects;
pub mod ipc;
pub mod model;

pub use canvas::{CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame};
pub use config::AppConfig;
pub use effects::{BuiltInEffectRenderer, EffectConfig, EffectRenderer};
pub use ipc::{DaemonStateSnapshot, IpcRequest, IpcResponse, PIPE_NAME};
pub use model::*;
