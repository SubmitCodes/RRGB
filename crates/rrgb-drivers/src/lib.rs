pub mod driver;
pub mod hid;
pub mod smbus;
pub mod vendors;

pub use driver::{CoolingTelemetry, DeviceRuntimeContext, HardwareDriver, DriverRegistry};
pub use hid::{
    HidConnection, HidEndpointInfo, HidTransport, MockHidConnection, MockHidTraffic,
    MockHidTransport, RealHidTransport,
};
pub use smbus::{
    SmbusInterface, SmbusProbeResult, detect_installed_ram_modules, discover_smbus_buses,
    is_pawnio_driver_present, is_process_elevated,
};
