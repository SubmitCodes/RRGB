use anyhow::{Context as _, Result};
use hidapi::{HidApi, HidDevice};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidEndpointInfo {
    pub path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface: i32,
    pub usage: u16,
    pub usage_page: u16,
    pub collection: i32,
    pub serial_number: Option<String>,
    pub product_string: Option<String>,
    pub manufacturer_string: Option<String>,
}

impl HidEndpointInfo {
    pub fn stable_id(&self) -> String {
        if let Some(serial) = &self.serial_number {
            if !serial.trim().is_empty() {
                return format!(
                    "hid:{:04x}:{:04x}:{}",
                    self.vendor_id,
                    self.product_id,
                    serial.trim()
                );
            }
        }
        format!(
            "hid:{:04x}:{:04x}:if{}:u{:04x}:up{:04x}",
            self.vendor_id, self.product_id, self.interface, self.usage, self.usage_page
        )
    }
}

pub trait HidConnection: Send {
    fn write_report(&mut self, packet: &[u8], padded_size: usize) -> Result<usize>;
    fn read_report(&mut self, size: usize, timeout_ms: i32) -> Result<Vec<u8>>;
    fn send_feature_report(&mut self, packet: &[u8], padded_size: usize) -> Result<()>;
    fn get_feature_report(&mut self, report_id: u8, size: usize) -> Result<Vec<u8>>;
    fn clear_read_buffer(&mut self);
    fn info(&self) -> HidEndpointInfo;
}

pub trait HidTransport: Send + Sync {
    fn enumerate(&self) -> Result<Vec<HidEndpointInfo>>;
    fn open(&self, endpoint: &HidEndpointInfo) -> Result<Box<dyn HidConnection>>;
}

pub fn pad_packet(packet: &[u8], target_size: usize) -> Vec<u8> {
    let size = target_size.max(packet.len()).max(1);
    let mut out = vec![0u8; size];
    out[..packet.len()].copy_from_slice(packet);
    out
}

pub fn parse_windows_collection(path: &str) -> Option<i32> {
    let lower = path.to_ascii_lowercase();
    let idx = lower.find("&col")?;
    let rest = &lower[idx + 4..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    if digits.is_empty() {
        return None;
    }
    i32::from_str_radix(&digits, 16)
        .ok()
        .map(|v| (v - 1).max(0))
}

#[derive(Default)]
pub struct RealHidTransport;

impl RealHidTransport {
    pub fn new() -> Self {
        Self
    }
}

impl HidTransport for RealHidTransport {
    fn enumerate(&self) -> Result<Vec<HidEndpointInfo>> {
        let api = HidApi::new().context("failed to initialize hidapi")?;
        let mut per_iface_count: HashMap<(u16, u16, i32), i32> = HashMap::new();
        let mut out = Vec::new();
        for info in api.device_list() {
            let path = info.path().to_string_lossy().into_owned();
            let vid = info.vendor_id();
            let pid = info.product_id();
            let iface = info.interface_number();
            let counter = per_iface_count.entry((vid, pid, iface)).or_insert(0);
            let collection = parse_windows_collection(&path).unwrap_or(*counter);
            *counter += 1;

            out.push(HidEndpointInfo {
                path,
                vendor_id: vid,
                product_id: pid,
                interface: iface,
                usage: info.usage(),
                usage_page: info.usage_page(),
                collection,
                serial_number: info.serial_number().map(|s| s.to_string()),
                product_string: info.product_string().map(|s| s.to_string()),
                manufacturer_string: info.manufacturer_string().map(|s| s.to_string()),
            });
        }
        Ok(out)
    }

    fn open(&self, endpoint: &HidEndpointInfo) -> Result<Box<dyn HidConnection>> {
        let api = HidApi::new().context("failed to initialize hidapi")?;
        let cpath = std::ffi::CString::new(endpoint.path.as_str())
            .context("invalid NUL in HID device path")?;
        let device = api
            .open_path(&cpath)
            .with_context(|| format!("failed to open HID path {}", endpoint.path))?;
        Ok(Box::new(RealHidConnection {
            device,
            current: endpoint.clone(),
        }))
    }
}

struct RealHidConnection {
    device: HidDevice,
    current: HidEndpointInfo,
}

impl HidConnection for RealHidConnection {
    fn write_report(&mut self, packet: &[u8], padded_size: usize) -> Result<usize> {
        let buf = pad_packet(packet, padded_size);
        let written = self.device.write(&buf).context("HID write failed")?;
        Ok(written)
    }

    fn read_report(&mut self, size: usize, timeout_ms: i32) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; size.max(1)];
        let n = self
            .device
            .read_timeout(&mut buf, timeout_ms)
            .context("HID read failed")?;
        buf.truncate(n);
        Ok(buf)
    }

    fn send_feature_report(&mut self, packet: &[u8], padded_size: usize) -> Result<()> {
        let buf = pad_packet(packet, padded_size);
        self.device
            .send_feature_report(&buf)
            .context("HID send_feature_report failed")?;
        Ok(())
    }

    fn get_feature_report(&mut self, report_id: u8, size: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; size.max(2)];
        buf[0] = report_id;
        let n = self
            .device
            .get_feature_report(&mut buf)
            .context("HID get_feature_report failed")?;
        buf.truncate(n);
        Ok(buf)
    }

    fn clear_read_buffer(&mut self) {
        let mut tmp = [0u8; 512];
        for _ in 0..16 {
            match self.device.read_timeout(&mut tmp, 0) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    fn info(&self) -> HidEndpointInfo {
        self.current.clone()
    }
}

#[derive(Debug, Default, Clone)]
pub struct MockHidTraffic {
    pub writes: Vec<Vec<u8>>,
    pub feature_reports: Vec<Vec<u8>>,
    pub read_queue: Vec<Vec<u8>>,
}

#[derive(Clone)]
pub struct MockHidConnection {
    pub endpoint: HidEndpointInfo,
    pub traffic: Arc<Mutex<MockHidTraffic>>,
}

impl MockHidConnection {
    pub fn new(endpoint: HidEndpointInfo) -> Self {
        Self {
            endpoint,
            traffic: Arc::new(Mutex::new(MockHidTraffic::default())),
        }
    }

    pub fn traffic_handle(&self) -> Arc<Mutex<MockHidTraffic>> {
        Arc::clone(&self.traffic)
    }
}

impl HidConnection for MockHidConnection {
    fn write_report(&mut self, packet: &[u8], padded_size: usize) -> Result<usize> {
        let buf = pad_packet(packet, padded_size);
        let len = buf.len();
        self.traffic.lock().unwrap().writes.push(buf);
        Ok(len)
    }

    fn read_report(&mut self, size: usize, _timeout_ms: i32) -> Result<Vec<u8>> {
        let mut guard = self.traffic.lock().unwrap();
        if !guard.read_queue.is_empty() {
            let mut next = guard.read_queue.remove(0);
            next.truncate(size.max(1));
            return Ok(next);
        }
        Ok(Vec::new())
    }

    fn send_feature_report(&mut self, packet: &[u8], padded_size: usize) -> Result<()> {
        let buf = pad_packet(packet, padded_size);
        self.traffic.lock().unwrap().feature_reports.push(buf);
        Ok(())
    }

    fn get_feature_report(&mut self, report_id: u8, size: usize) -> Result<Vec<u8>> {
        let mut out = vec![0u8; size.max(1)];
        out[0] = report_id;
        Ok(out)
    }

    fn clear_read_buffer(&mut self) {
        self.traffic.lock().unwrap().read_queue.clear();
    }

    fn info(&self) -> HidEndpointInfo {
        self.endpoint.clone()
    }
}

#[derive(Clone, Default)]
pub struct MockHidTransport {
    pub devices: Arc<Mutex<Vec<HidEndpointInfo>>>,
    pub traffic_by_path: Arc<Mutex<HashMap<String, Arc<Mutex<MockHidTraffic>>>>>,
}

impl MockHidTransport {
    pub fn new(devices: Vec<HidEndpointInfo>) -> Self {
        Self {
            devices: Arc::new(Mutex::new(devices)),
            traffic_by_path: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn set_devices(&self, devices: Vec<HidEndpointInfo>) {
        *self.devices.lock().unwrap() = devices;
    }

    pub fn traffic_for(&self, path: &str) -> Option<Arc<Mutex<MockHidTraffic>>> {
        self.traffic_by_path.lock().unwrap().get(path).cloned()
    }
}

impl HidTransport for MockHidTransport {
    fn enumerate(&self) -> Result<Vec<HidEndpointInfo>> {
        Ok(self.devices.lock().unwrap().clone())
    }

    fn open(&self, endpoint: &HidEndpointInfo) -> Result<Box<dyn HidConnection>> {
        let traffic = self
            .traffic_by_path
            .lock()
            .unwrap()
            .entry(endpoint.path.clone())
            .or_default()
            .clone();
        Ok(Box::new(MockHidConnection {
            endpoint: endpoint.clone(),
            traffic,
        }))
    }
}
