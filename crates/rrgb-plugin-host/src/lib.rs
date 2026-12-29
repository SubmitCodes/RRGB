pub mod builtin_modules;
pub mod discovery;
pub mod hid;
pub mod runtime;

pub use discovery::{PluginMeta, PluginRegistry, scan_directories, validate_endpoint};
pub use hid::{HidConnection, HidEndpointInfo, HidTransport, MockHidConnection, MockHidTransport, RealHidTransport};
pub use runtime::PluginSession;
