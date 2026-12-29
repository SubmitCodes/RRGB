pub mod canvas;
pub mod config;
pub mod cooling;
pub mod effects;
pub mod ipc;
pub mod model;
pub mod presets;

pub use canvas::{CANVAS_HEIGHT, CANVAS_WIDTH, CanvasFrame};
pub use config::{AppConfig, WledHostConfig};
pub use cooling::*;
pub use effects::{BuiltInEffectRenderer, EffectConfig, EffectRenderer};
pub use ipc::{DaemonStateSnapshot, IpcRequest, IpcResponse, PIPE_NAME};
pub use model::*;
pub use presets::builtin_component_presets;
