use crate::win_sys::{current_process_rss_bytes, running_process_names};
use rrgb_cooling::{FanCurveEngine, NvApiBackend, is_pawnio_installed};
use rrgb_core::{
    AppConfig, BuiltInEffectRenderer, CanvasFrame, CoolingProfile, CoolingSnapshot, DaemonMetrics,
    DaemonStateSnapshot, DetectedRamModule, DeviceSnapshot, DeviceStatus, EffectRenderer,
    FanControlMode, FanSettings, IpcRequest, IpcResponse, LayoutPlacement, ParamValue, SensorKind,
    SystemHardwareStatus, builtin_component_presets,
};
use rrgb_drivers::driver::MatchedDriver;
use rrgb_drivers::{
    CoolingTelemetry, DeviceRuntimeContext, DriverRegistry, HidTransport,
    detect_installed_ram_modules, discover_smbus_buses, is_pawnio_driver_present,
    is_process_elevated,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::watch;

const MAX_HISTORY_SAMPLES: usize = 60;

enum WorkerCommand {
    SetParam {
        property: String,
        value: ParamValue,
    },
    SetPlacement {
        target_id: String,
        placement: LayoutPlacement,
    },
    SetChannelComponents {
        channel_name: String,
        components: Vec<String>,
    },
    SetFanDuty {
        channel_idx: usize,
        duty_pct: Option<f32>,
    },
    Identify,
    Suspend,
    Resume,
    Shutdown(bool),
}

struct DeviceWorkerHandle {
    device_id: String,
    source_key: String,
    cmd_tx: std::sync::mpsc::Sender<WorkerCommand>,
    snapshot: Arc<RwLock<DeviceSnapshot>>,
    cooling: Arc<RwLock<CoolingTelemetry>>,
    join: Option<thread::JoinHandle<()>>,
}

#[derive(Debug, Clone)]
struct CalibrationJob {
    phase: CalibrationPhase,
    current_duty: f32,
    ticks_at_step: u8,
    stall_speed: Option<f32>,
    start_speed: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CalibrationPhase {
    FindingStall,
    FindingStart,
}

#[derive(Clone)]
pub struct FrameBroadcast {
    pub frame: Arc<CanvasFrame>,
    pub brightness: f32,
    pub paused: bool,
}

pub struct DaemonSupervisor {
    config: RwLock<AppConfig>,
    config_path: PathBuf,
    config_dirty: AtomicBool,
    workers: Mutex<HashMap<String, DeviceWorkerHandle>>,
    transport: Arc<dyn HidTransport>,
    enable_hardware_buses: bool,
    frame_tx: watch::Sender<FrameBroadcast>,
    frame_rx: watch::Receiver<FrameBroadcast>,
    cooling_snapshot: RwLock<CoolingSnapshot>,
    system_status: RwLock<SystemHardwareStatus>,
    detected_ram: Vec<DetectedRamModule>,
    calibrations: Mutex<HashMap<String, CalibrationJob>>,
    actual_fps_x100: AtomicU32,
    running: AtomicBool,
    suspended: AtomicBool,
    shutdown_notify: Arc<tokio::sync::Notify>,
}

impl DaemonSupervisor {
    pub fn new(
        config: AppConfig,
        config_path: PathBuf,
        transport: Arc<dyn HidTransport>,
        shutdown_notify: Arc<tokio::sync::Notify>,
    ) -> Arc<Self> {
        Self::new_with_options(config, config_path, transport, shutdown_notify, true)
    }

    pub fn new_with_options(
        config: AppConfig,
        config_path: PathBuf,
        transport: Arc<dyn HidTransport>,
        shutdown_notify: Arc<tokio::sync::Notify>,
        enable_hardware_buses: bool,
    ) -> Arc<Self> {
        let mut first_canvas = CanvasFrame::default();
        if !config.paused {
            let mut renderer = BuiltInEffectRenderer::new(config.active_effect.clone());
            renderer.render(0.0, &mut first_canvas);
        }
        let initial_frame = FrameBroadcast {
            frame: Arc::new(first_canvas),
            brightness: config.brightness,
            paused: config.paused,
        };
        let (frame_tx, frame_rx) = watch::channel(initial_frame);
        let pawnio = is_pawnio_installed() || is_pawnio_driver_present();
        let initial_cooling = CoolingSnapshot {
            curves: config.fan_curves.clone(),
            profiles: config.cooling_profiles.clone(),
            active_profile_id: config.active_cooling_profile.clone(),
            pawnio_available: pawnio,
            ..Default::default()
        };
        let detected_ram = if enable_hardware_buses {
            detect_installed_ram_modules()
        } else {
            Vec::new()
        };
        let initial_system = SystemHardwareStatus {
            pawnio_installed: pawnio,
            daemon_elevated: is_process_elevated(),
            smbus_available: false,
            smbus_bus_name: None,
            smbus_error: None,
            detected_ram: detected_ram.clone(),
        };
        let sup = Arc::new(Self {
            config: RwLock::new(config),
            config_path,
            config_dirty: AtomicBool::new(false),
            workers: Mutex::new(HashMap::new()),
            transport,
            enable_hardware_buses,
            frame_tx,
            frame_rx,
            cooling_snapshot: RwLock::new(initial_cooling),
            system_status: RwLock::new(initial_system),
            detected_ram,
            calibrations: Mutex::new(HashMap::new()),
            actual_fps_x100: AtomicU32::new(0),
            running: AtomicBool::new(true),
            suspended: AtomicBool::new(false),
            shutdown_notify,
        });
        sup.sync_devices();
        sup
    }

    fn mark_config_dirty(&self) {
        self.config_dirty.store(true, Ordering::Release);
    }

    fn flush_config_if_dirty(&self) {
        if self.config_dirty.swap(false, Ordering::AcqRel) {
            let cfg = self.config.read().unwrap().clone();
            let _ = cfg.save_to(&self.config_path);
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn start_render_loop(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let sup = Arc::clone(self);
        thread::Builder::new()
            .name("rrgb-canvas".into())
            .spawn(move || {
                let start = Instant::now();
                let mut frame_buf = CanvasFrame::default();
                let mut last_tick = Instant::now();
                let mut fps_ema = 30.0f32;

                while sup.running.load(Ordering::Relaxed) {
                    let tick_start = Instant::now();
                    let (effect_cfg, target_fps, brightness, paused) = {
                        let cfg = sup.config.read().unwrap();
                        (
                            cfg.active_effect.clone(),
                            cfg.target_fps.clamp(10, 60),
                            cfg.brightness,
                            cfg.paused || sup.suspended.load(Ordering::Relaxed),
                        )
                    };

                    if paused {
                        frame_buf.fill(rrgb_core::Rgb::BLACK);
                    } else {
                        let mut renderer = BuiltInEffectRenderer::new(effect_cfg);
                        renderer.render(start.elapsed().as_secs_f64(), &mut frame_buf);
                    }

                    let _ = sup.frame_tx.send(FrameBroadcast {
                        frame: Arc::new(frame_buf.clone()),
                        brightness: if paused { 0.0 } else { brightness },
                        paused,
                    });

                    let dt = last_tick.elapsed().as_secs_f32().max(0.001);
                    last_tick = Instant::now();
                    let inst_fps = (1.0 / dt).min(120.0);
                    fps_ema = fps_ema * 0.85 + inst_fps * 0.15;
                    sup.actual_fps_x100
                        .store((fps_ema * 100.0) as u32, Ordering::Relaxed);

                    let frame_period = Duration::from_secs_f64(1.0 / target_fps as f64);
                    let elapsed = tick_start.elapsed();
                    if elapsed < frame_period {
                        thread::sleep(frame_period - elapsed);
                    }
                }
            })
            .expect("failed to spawn canvas render thread")
    }

    /// 1 Hz cooling telemetry, 60s history tracking, calibration, and fan curve control loop.
    pub fn start_cooling_loop(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let sup = Arc::clone(self);
        thread::Builder::new()
            .name("rrgb-cooling".into())
            .spawn(move || {
                let nvapi = NvApiBackend::try_init();
                let nvapi_available = nvapi.is_some();
                let pawnio_available = is_pawnio_installed();
                let mut curve_engine = FanCurveEngine::new();
                let mut last_applied_duty: HashMap<String, Option<f32>> = HashMap::new();
                let mut sensor_history: HashMap<String, VecDeque<f32>> = HashMap::new();
                let mut sensor_minmax: HashMap<String, (f32, f32)> = HashMap::new();
                let mut fan_rpm_history: HashMap<String, VecDeque<u32>> = HashMap::new();
                let mut last_tick = Instant::now();

                while sup.running.load(Ordering::Relaxed) {
                    let dt = last_tick.elapsed().as_secs_f32().clamp(0.1, 3.0);
                    last_tick = Instant::now();

                    let mut sensors = Vec::new();
                    let mut fans = Vec::new();

                    if let Some(ref nv) = nvapi {
                        let tel = nv.poll();
                        sensors.extend(tel.sensors);
                        fans.extend(tel.fans);
                    }

                    {
                        let workers = sup.workers.lock().unwrap();
                        for w in workers.values() {
                            let tel = w.cooling.read().unwrap().clone();
                            sensors.extend(tel.sensors);
                            fans.extend(tel.fans);
                        }
                    }

                    // Update 60s sensor history & min/max
                    for s in &mut sensors {
                        let hist = sensor_history.entry(s.id.clone()).or_default();
                        if hist.len() >= MAX_HISTORY_SAMPLES {
                            hist.pop_front();
                        }
                        hist.push_back(s.value);
                        let mm = sensor_minmax
                            .entry(s.id.clone())
                            .or_insert((s.value, s.value));
                        mm.0 = mm.0.min(s.value);
                        mm.1 = mm.1.max(s.value);
                        s.min_val = mm.0;
                        s.max_val = mm.1;
                        s.history = hist.iter().copied().collect();
                    }

                    let (curves, fan_modes, fan_settings_map, profiles, active_profile_id) = {
                        let cfg = sup.config.read().unwrap();
                        (
                            cfg.fan_curves.clone(),
                            cfg.active_fan_modes().clone(),
                            cfg.fan_settings.clone(),
                            cfg.cooling_profiles.clone(),
                            cfg.active_cooling_profile.clone(),
                        )
                    };

                    let default_temp = sensors
                        .iter()
                        .find(|s| s.kind == SensorKind::Temperature)
                        .map(|s| (s.name.clone(), s.value));

                    // Evaluate & apply fan duties
                    for fan in &mut fans {
                        let settings = fan_settings_map
                            .get(&fan.id)
                            .cloned()
                            .unwrap_or_default();
                        fan.settings = settings.clone();

                        // Record RPM sparkline history
                        let hist = fan_rpm_history.entry(fan.id.clone()).or_default();
                        if hist.len() >= MAX_HISTORY_SAMPLES {
                            hist.pop_front();
                        }
                        hist.push_back(fan.rpm.unwrap_or(0));
                        fan.rpm_history = hist.iter().copied().collect();

                        let mode = fan_modes.get(&fan.id).cloned().unwrap_or(FanControlMode::Auto);
                        fan.mode = mode.clone();
                        if !fan.controllable {
                            continue;
                        }

                        // Check if this fan is currently calibrating
                        let mut calibration_duty: Option<f32> = None;
                        let mut finished_calibration: Option<(f32, f32)> = None;
                        {
                            let mut cals = sup.calibrations.lock().unwrap();
                            if let Some(job) = cals.get_mut(&fan.id) {
                                fan.calibrating = true;
                                calibration_duty = Some(job.current_duty);
                                job.ticks_at_step += 1;
                                let rpm = fan.rpm.unwrap_or(0);
                                match job.phase {
                                    CalibrationPhase::FindingStall => {
                                        fan.calibration_stage = Some(format!(
                                            "Detecting stall speed ({:.0}%)",
                                            job.current_duty
                                        ));
                                        if job.ticks_at_step >= 2 {
                                            job.ticks_at_step = 0;
                                            if rpm < 120 || job.current_duty <= 0.0 {
                                                job.stall_speed = Some(job.current_duty);
                                                job.phase = CalibrationPhase::FindingStart;
                                                job.current_duty = (job.current_duty + 5.0).min(100.0);
                                            } else {
                                                job.current_duty = (job.current_duty - 5.0).max(0.0);
                                            }
                                        }
                                    }
                                    CalibrationPhase::FindingStart => {
                                        fan.calibration_stage = Some(format!(
                                            "Detecting start speed ({:.0}%)",
                                            job.current_duty
                                        ));
                                        if job.ticks_at_step >= 2 {
                                            job.ticks_at_step = 0;
                                            if rpm >= 150 || job.current_duty >= 60.0 {
                                                job.start_speed = Some(job.current_duty);
                                                finished_calibration = Some((
                                                    job.start_speed.unwrap_or(20.0),
                                                    job.stall_speed.unwrap_or(15.0),
                                                ));
                                            } else {
                                                job.current_duty = (job.current_duty + 5.0).min(100.0);
                                            }
                                        }
                                    }
                                }
                            }
                            if finished_calibration.is_some() {
                                cals.remove(&fan.id);
                            }
                        }

                        if let Some((start_pct, stall_pct)) = finished_calibration {
                            let mut cfg = sup.config.write().unwrap();
                            let entry = cfg.fan_settings.entry(fan.id.clone()).or_default();
                            entry.start_speed_pct = start_pct;
                            entry.stall_speed_pct = stall_pct;
                            let _ = cfg.save_to(&sup.config_path);
                            fan.calibrating = false;
                            fan.calibration_stage = None;
                        }

                        let target_duty: Option<f32> = if let Some(cd) = calibration_duty {
                            Some(cd)
                        } else if !settings.manual_enabled {
                            curve_engine.reset_fan(&fan.id);
                            if let Some((ref name, val)) = default_temp {
                                fan.active_sensor_name = Some(name.clone());
                                fan.active_sensor_temp = Some(val);
                            }
                            None
                        } else {
                            match &mode {
                                FanControlMode::Auto => {
                                    curve_engine.reset_fan(&fan.id);
                                    if let Some((ref name, val)) = default_temp {
                                        fan.active_sensor_name = Some(name.clone());
                                        fan.active_sensor_temp = Some(val);
                                    }
                                    None
                                }
                                FanControlMode::Fixed { duty_pct } => {
                                    curve_engine.reset_fan(&fan.id);
                                    if let Some((ref name, val)) = default_temp {
                                        fan.active_sensor_name = Some(name.clone());
                                        fan.active_sensor_temp = Some(val);
                                    }
                                    Some((duty_pct + settings.speed_offset_pct).clamp(0.0, 100.0))
                                }
                                FanControlMode::Curve { curve_id } => curves
                                    .iter()
                                    .find(|c| &c.id == curve_id)
                                    .and_then(|curve| {
                                        curve_engine
                                            .evaluate(&fan.id, curve, &settings, &sensors, dt)
                                            .map(|(duty, temp, sensor_lbl)| {
                                                fan.active_sensor_name = Some(sensor_lbl);
                                                fan.active_sensor_temp = Some(temp);
                                                duty
                                            })
                                    }),
                            }
                        };

                        fan.target_duty_pct = target_duty;
                        let prev = last_applied_duty.get(&fan.id).copied().flatten();
                        let should_apply = match (prev, target_duty) {
                            (None, None) => false,
                            (Some(a), Some(b)) => (a - b).abs() >= 1.0,
                            _ => true,
                        };

                        if should_apply {
                            if fan.id.starts_with("nvapi:gpu") {
                                let parts: Vec<&str> = fan.id.split(':').collect();
                                if parts.len() == 4 {
                                    let gpu_idx = parts[1]
                                        .strip_prefix("gpu")
                                        .and_then(|s| s.parse::<usize>().ok());
                                    let cooler_id = parts[3].parse::<u32>().ok();
                                    if let (Some(nv), Some(g), Some(cid)) =
                                        (&nvapi, gpu_idx, cooler_id)
                                    {
                                        nv.set_fan_duty(g, cid, target_duty);
                                    }
                                }
                            } else if let Some(ch_str) = fan.id.rsplit(":fan:").next() {
                                if let Ok(ch_idx) = ch_str.parse::<usize>() {
                                    let workers = sup.workers.lock().unwrap();
                                    if let Some(w) = workers.get(&fan.device_id) {
                                        let _ = w.cmd_tx.send(WorkerCommand::SetFanDuty {
                                            channel_idx: ch_idx,
                                            duty_pct: target_duty,
                                        });
                                    }
                                }
                            }
                            last_applied_duty.insert(fan.id.clone(), target_duty);
                        }
                    }

                    sensors.sort_by(|a, b| a.name.cmp(&b.name));
                    fans.sort_by(|a, b| a.id.cmp(&b.id));

                    *sup.cooling_snapshot.write().unwrap() = CoolingSnapshot {
                        sensors,
                        fans,
                        curves,
                        profiles,
                        active_profile_id,
                        nvapi_available,
                        pawnio_available,
                    };

                    for _ in 0..10 {
                        if !sup.running.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }

                if let Some(ref nv) = nvapi {
                    nv.restore_all_auto();
                }
            })
            .expect("failed to spawn cooling loop")
    }

    pub fn start_hotplug_loop(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let sup = Arc::clone(self);
        thread::Builder::new()
            .name("rrgb-hotplug".into())
            .spawn(move || {
                while sup.running.load(Ordering::Relaxed) {
                    if !sup.suspended.load(Ordering::Relaxed) {
                        sup.sync_devices();
                    }
                    for _ in 0..20 {
                        if !sup.running.load(Ordering::Relaxed) {
                            break;
                        }
                        sup.flush_config_if_dirty();
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .expect("failed to spawn hotplug loop")
    }

    pub fn sync_devices(&self) {
        let endpoints = self.transport.enumerate().unwrap_or_default();
        let wled_hosts = self.config.read().unwrap().wled_hosts.clone();

        let mut present_keys: HashSet<String> =
            endpoints.iter().map(|e| e.path.clone()).collect();
        for w in &wled_hosts {
            present_keys.insert(format!("wled:{}:{}", w.host, w.port));
        }

        // Preserve already-running NVAPI I2C GPU and SMBus DRAM workers across USB polls
        {
            let workers = self.workers.lock().unwrap();
            for w in workers.values() {
                if w.source_key.starts_with("nvapi-i2c:") || w.source_key.starts_with("smbus:") {
                    present_keys.insert(w.source_key.clone());
                }
            }
        }

        // Shut down disconnected USB/WLED devices
        let removed: Vec<DeviceWorkerHandle> = {
            let mut workers = self.workers.lock().unwrap();
            let stale_keys: Vec<String> = workers
                .iter()
                .filter(|(_, w)| !present_keys.contains(&w.source_key))
                .map(|(k, _)| k.clone())
                .collect();
            stale_keys
                .into_iter()
                .filter_map(|k| workers.remove(&k))
                .collect()
        };
        for mut w in removed {
            let _ = w.cmd_tx.send(WorkerCommand::Shutdown(false));
            if let Some(j) = w.join.take() {
                let _ = j.join();
            }
        }

        let active_procs = running_process_names();
        let mut claimed_ids: HashSet<String> = self
            .workers
            .lock()
            .unwrap()
            .values()
            .map(|w| w.device_id.clone())
            .collect();

        // 1. USB HID native drivers
        for ep in &endpoints {
            if !DriverRegistry::matches_hid(ep) {
                continue;
            }
            let stable_id = ep.stable_id();
            if claimed_ids.contains(&stable_id) {
                continue;
            }
            let Ok(conn) = self.transport.open(ep) else {
                continue;
            };
            let Some(matched) = DriverRegistry::create_hid_driver(ep, conn) else {
                continue;
            };
            claimed_ids.insert(stable_id.clone());
            self.spawn_worker(stable_id, ep.path.clone(), matched, &active_procs);
        }

        // 2. MSI GeForce RTX GPUs over NVAPI I2C
        if self.enable_hardware_buses && !claimed_ids.iter().any(|id| id.starts_with("nvapi-i2c:")) {
            for gpu in rrgb_drivers::vendors::msi_gpu::discover_msi_gpus() {
                if !claimed_ids.contains(&gpu.id) {
                    claimed_ids.insert(gpu.id.clone());
                    self.spawn_worker(gpu.id.clone(), gpu.id, gpu.matched, &active_procs);
                }
            }
        }

        // 3. SMBus RGB DRAM (Corsair Vengeance Pro / Dominator via PawnIO)
        if self.enable_hardware_buses && !claimed_ids.iter().any(|id| id.starts_with("smbus:")) {
            let pawnio_installed = is_pawnio_installed() || is_pawnio_driver_present();
            let probe = discover_smbus_buses();
            let bus_name = probe.buses.first().map(|b| b.bus_name().to_string());
            let smbus_ok = !probe.buses.is_empty();
            if smbus_ok {
                for ram in rrgb_drivers::vendors::corsair_dram::discover_corsair_dram(&probe.buses) {
                    if !claimed_ids.contains(&ram.id) {
                        claimed_ids.insert(ram.id.clone());
                        self.spawn_worker(ram.id.clone(), ram.id, ram.matched, &active_procs);
                    }
                }
            }
            *self.system_status.write().unwrap() = SystemHardwareStatus {
                pawnio_installed,
                daemon_elevated: is_process_elevated(),
                smbus_available: smbus_ok,
                smbus_bus_name: bus_name,
                smbus_error: probe.error,
                detected_ram: self.detected_ram.clone(),
            };
        }

        // 4. WLED network hosts
        for host in wled_hosts {
            let key = format!("wled:{}:{}", host.host, host.port);
            if claimed_ids.contains(&key) {
                continue;
            }
            if let Ok(matched) = rrgb_drivers::vendors::wled::create(host) {
                claimed_ids.insert(key.clone());
                self.spawn_worker(key.clone(), key, matched, &active_procs);
            }
        }
    }

    fn spawn_worker(
        &self,
        device_id: String,
        source_key: String,
        mut matched: MatchedDriver,
        active_procs: &HashSet<String>,
    ) {
        let active_conflicts: Vec<String> = matched
            .conflicting_processes
            .iter()
            .filter(|p| active_procs.contains(&p.to_ascii_lowercase()))
            .cloned()
            .collect();

        let (placement, sub_placements, initial_params, channel_comps) = {
            let cfg = self.config.read().unwrap();
            let placement = cfg
                .placements
                .get(&device_id)
                .cloned()
                .unwrap_or_else(|| matched.default_placement.clone());
            let mut sub_placements = BTreeMap::new();
            let prefix = format!("{device_id}::");
            for (k, v) in &cfg.placements {
                if let Some(sub_id) = k.strip_prefix(&prefix) {
                    sub_placements.insert(sub_id.to_string(), v.clone());
                }
            }
            let params = cfg
                .device_params
                .get(&device_id)
                .cloned()
                .unwrap_or_default();
            let ch = cfg
                .channel_components
                .get(&device_id)
                .cloned()
                .unwrap_or_default();
            (placement, sub_placements, params, ch)
        };

        let mut ctx = DeviceRuntimeContext::new(
            placement,
            sub_placements,
            channel_comps,
            matched.default_parameters.clone(),
            initial_params,
        );

        let initial_snap = matched.driver.snapshot(
            &device_id,
            &ctx,
            active_conflicts.clone(),
            DeviceStatus::Running,
        );
        let snapshot_arc = Arc::new(RwLock::new(initial_snap));
        let cooling_arc = Arc::new(RwLock::new(CoolingTelemetry::default()));
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<WorkerCommand>();
        let mut frame_rx = self.frame_rx.clone();

        let snap_ref = Arc::clone(&snapshot_arc);
        let cool_ref = Arc::clone(&cooling_arc);
        let dev_id_clone = device_id.clone();

        let join = thread::Builder::new()
            .name(format!("rrgb-dev-{}", &device_id[..device_id.len().min(16)]))
            .spawn(move || {
                if let Err(e) = matched.driver.initialize(&mut ctx) {
                    *snap_ref.write().unwrap() = matched.driver.snapshot(
                        &dev_id_clone,
                        &ctx,
                        active_conflicts.clone(),
                        DeviceStatus::Error(format!("Initialize error: {e}")),
                    );
                    return;
                }

                *snap_ref.write().unwrap() = matched.driver.snapshot(
                    &dev_id_clone,
                    &ctx,
                    active_conflicts.clone(),
                    DeviceStatus::Running,
                );

                let mut last_cooling = Instant::now() - Duration::from_secs(5);
                let mut paused_by_suspend = false;
                let mut consecutive_errors = 0u32;
                let mut last_status = DeviceStatus::Running;

                loop {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            WorkerCommand::SetParam { property, value } => {
                                ctx.parameter_values.insert(property, value);
                                *snap_ref.write().unwrap() = matched.driver.snapshot(
                                    &dev_id_clone,
                                    &ctx,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::SetPlacement {
                                target_id,
                                placement,
                            } => {
                                if target_id == dev_id_clone {
                                    ctx.placement = placement;
                                } else {
                                    ctx.subdevice_placements.insert(target_id, placement);
                                }
                                *snap_ref.write().unwrap() = matched.driver.snapshot(
                                    &dev_id_clone,
                                    &ctx,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::SetChannelComponents {
                                channel_name,
                                components,
                            } => {
                                ctx.channel_components.insert(channel_name, components);
                                *snap_ref.write().unwrap() = matched.driver.snapshot(
                                    &dev_id_clone,
                                    &ctx,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::SetFanDuty {
                                channel_idx,
                                duty_pct,
                            } => {
                                let _ = matched.driver.apply_fan_duty(channel_idx, duty_pct);
                            }
                            WorkerCommand::Identify => {
                                ctx.identify_until =
                                    Some(Instant::now() + Duration::from_millis(1200));
                            }
                            WorkerCommand::Suspend => {
                                paused_by_suspend = true;
                                let _ = matched.driver.shutdown(true, &ctx);
                                *snap_ref.write().unwrap() = matched.driver.snapshot(
                                    &dev_id_clone,
                                    &ctx,
                                    active_conflicts.clone(),
                                    DeviceStatus::Paused,
                                );
                            }
                            WorkerCommand::Resume => {
                                paused_by_suspend = false;
                                let _ = matched.driver.initialize(&mut ctx);
                                *snap_ref.write().unwrap() = matched.driver.snapshot(
                                    &dev_id_clone,
                                    &ctx,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::Shutdown(suspending) => {
                                let _ = matched.driver.shutdown(suspending, &ctx);
                                return;
                            }
                        }
                    }

                    if !paused_by_suspend {
                        let bcast = frame_rx.borrow_and_update().clone();
                        match matched.driver.render(&bcast.frame, bcast.brightness, &ctx) {
                            Ok(()) => {
                                consecutive_errors = 0;
                                let status = if bcast.paused {
                                    DeviceStatus::Paused
                                } else {
                                    DeviceStatus::Running
                                };
                                if status != last_status {
                                    last_status = status.clone();
                                    *snap_ref.write().unwrap() = matched.driver.snapshot(
                                        &dev_id_clone,
                                        &ctx,
                                        active_conflicts.clone(),
                                        status,
                                    );
                                }
                            }
                            Err(e) => {
                                consecutive_errors += 1;
                                let err_status = DeviceStatus::Error(format!("Render error: {e}"));
                                last_status = err_status.clone();
                                *snap_ref.write().unwrap() = matched.driver.snapshot(
                                    &dev_id_clone,
                                    &ctx,
                                    active_conflicts.clone(),
                                    err_status,
                                );
                                if consecutive_errors >= 10 {
                                    return;
                                }
                            }
                        }

                        if last_cooling.elapsed() >= Duration::from_secs(1) {
                            let tel = matched.driver.poll_cooling(&dev_id_clone);
                            *cool_ref.write().unwrap() = tel;
                            last_cooling = Instant::now();
                        }
                    }

                    thread::sleep(Duration::from_millis(33));
                }
            })
            .expect("failed to spawn device worker");

        self.workers.lock().unwrap().insert(
            device_id.clone(),
            DeviceWorkerHandle {
                device_id,
                source_key,
                cmd_tx,
                snapshot: snapshot_arc,
                cooling: cooling_arc,
                join: Some(join),
            },
        );
    }

    pub fn on_suspend(&self) {
        if !self.config.read().unwrap().suspend_blackout {
            return;
        }
        self.suspended.store(true, Ordering::Relaxed);
        let workers = self.workers.lock().unwrap();
        for w in workers.values() {
            let _ = w.cmd_tx.send(WorkerCommand::Suspend);
        }
    }

    pub fn on_resume(&self) {
        self.suspended.store(false, Ordering::Relaxed);
        let workers = self.workers.lock().unwrap();
        for w in workers.values() {
            let _ = w.cmd_tx.send(WorkerCommand::Resume);
        }
    }

    pub fn toggle_paused(&self) {
        let mut cfg = self.config.write().unwrap();
        cfg.paused = !cfg.paused;
        let _ = cfg.save_to(&self.config_path);
    }

    pub fn stop_all_workers(&self, suspending: bool) {
        let drained: Vec<DeviceWorkerHandle> = {
            let mut workers = self.workers.lock().unwrap();
            workers.drain().map(|(_, v)| v).collect()
        };
        for mut w in drained {
            let _ = w.cmd_tx.send(WorkerCommand::Shutdown(suspending));
            if let Some(j) = w.join.take() {
                let _ = j.join();
            }
        }
    }

    pub fn request_shutdown(&self) {
        self.running.store(false, Ordering::Relaxed);
        self.flush_config_if_dirty();
        self.stop_all_workers(false);
        self.shutdown_notify.notify_waiters();
    }

    pub fn state_snapshot(&self) -> DaemonStateSnapshot {
        let cfg = self.config.read().unwrap().clone();
        let devices: Vec<DeviceSnapshot> = {
            let workers = self.workers.lock().unwrap();
            let mut list: Vec<DeviceSnapshot> = workers
                .values()
                .map(|w| w.snapshot.read().unwrap().clone())
                .collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            list
        };
        let cooling = self.cooling_snapshot.read().unwrap().clone();
        let builtin_drivers = DriverRegistry::builtin_infos();

        let metrics = DaemonMetrics {
            actual_fps: self.actual_fps_x100.load(Ordering::Relaxed) as f32 / 100.0,
            target_fps: cfg.target_fps,
            rss_bytes: current_process_rss_bytes(),
            active_devices: devices.len(),
            builtin_drivers: builtin_drivers.len(),
            active_fans: cooling.fans.len(),
            active_sensors: cooling.sensors.len(),
            paused: cfg.paused || self.suspended.load(Ordering::Relaxed),
        };

        let system = self.system_status.read().unwrap().clone();

        DaemonStateSnapshot {
            config: cfg,
            devices,
            builtin_drivers,
            available_components: builtin_component_presets(),
            cooling,
            metrics,
            system,
        }
    }

    pub fn handle_request(self: &Arc<Self>, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::Ping => IpcResponse::Pong,
            IpcRequest::GetState => IpcResponse::State(Box::new(self.state_snapshot())),
            IpcRequest::SetEffect(effect) => {
                self.config.write().unwrap().active_effect = effect;
                self.mark_config_dirty();
                IpcResponse::Ok
            }
            IpcRequest::SetBrightness(b) => {
                self.config.write().unwrap().brightness = b.clamp(0.0, 1.0);
                self.mark_config_dirty();
                IpcResponse::Ok
            }
            IpcRequest::SetTargetFps(fps) => {
                self.config.write().unwrap().target_fps = fps.clamp(10, 60);
                self.mark_config_dirty();
                IpcResponse::Ok
            }
            IpcRequest::SetPaused(paused) => {
                self.config.write().unwrap().paused = paused;
                self.mark_config_dirty();
                IpcResponse::Ok
            }
            IpcRequest::SetPlacement {
                target_id,
                placement,
            } => {
                {
                    let mut cfg = self.config.write().unwrap();
                    cfg.placements.insert(target_id.clone(), placement.clone());
                }
                self.mark_config_dirty();
                let workers = self.workers.lock().unwrap();
                if let Some((dev_id, sub_id)) = target_id.split_once("::") {
                    if let Some(w) = workers.get(dev_id) {
                        let _ = w.cmd_tx.send(WorkerCommand::SetPlacement {
                            target_id: sub_id.to_string(),
                            placement,
                        });
                    }
                } else if let Some(w) = workers.get(&target_id) {
                    let _ = w.cmd_tx.send(WorkerCommand::SetPlacement {
                        target_id,
                        placement,
                    });
                }
                IpcResponse::Ok
            }
            IpcRequest::IdentifyDevice(device_id) => {
                let workers = self.workers.lock().unwrap();
                if let Some(w) = workers.get(&device_id) {
                    let _ = w.cmd_tx.send(WorkerCommand::Identify);
                }
                IpcResponse::Ok
            }
            IpcRequest::AutoArrangeLayout => {
                let mut targets: Vec<(String, [u32; 2], bool)> = Vec::new();
                {
                    let workers = self.workers.lock().unwrap();
                    let mut snaps: Vec<DeviceSnapshot> = workers
                        .values()
                        .map(|w| w.snapshot.read().unwrap().clone())
                        .collect();
                    snaps.sort_by(|a, b| a.name.cmp(&b.name));
                    for dev in snaps {
                        targets.push((dev.id.clone(), dev.size, dev.placement.enabled));
                        for sub in dev.subdevices {
                            targets.push((
                                format!("{}::{}", dev.id, sub.id),
                                sub.size,
                                sub.placement.enabled,
                            ));
                        }
                    }
                }

                let count = targets.len().max(1);
                let cols = ((count as f32).sqrt().ceil() as usize).clamp(2, 4);
                let rows = count.div_ceil(cols).max(1);
                let cell_w = 280.0 / cols as f32;
                let cell_h = 168.0 / rows as f32;

                let mut updates = Vec::with_capacity(targets.len());
                for (idx, (tid, size, enabled)) in targets.into_iter().enumerate() {
                    let col = idx % cols;
                    let row = idx / cols;
                    let cx = 20.0 + (col as f32 + 0.5) * cell_w;
                    let cy = 16.0 + (row as f32 + 0.5) * cell_h;
                    let max_dim = size[0].max(size[1]).max(1) as f32;
                    let scale = ((cell_w.min(cell_h) * 0.65) / max_dim).clamp(2.0, 8.0);
                    updates.push((
                        tid,
                        LayoutPlacement {
                            x: cx,
                            y: cy,
                            scale,
                            rotation_deg: 0.0,
                            enabled,
                        },
                    ));
                }

                {
                    let mut cfg = self.config.write().unwrap();
                    for (tid, pl) in &updates {
                        cfg.placements.insert(tid.clone(), pl.clone());
                    }
                }
                self.mark_config_dirty();

                let workers = self.workers.lock().unwrap();
                for (tid, pl) in updates {
                    if let Some((dev_id, sub_id)) = tid.split_once("::") {
                        if let Some(w) = workers.get(dev_id) {
                            let _ = w.cmd_tx.send(WorkerCommand::SetPlacement {
                                target_id: sub_id.to_string(),
                                placement: pl,
                            });
                        }
                    } else if let Some(w) = workers.get(&tid) {
                        let _ = w.cmd_tx.send(WorkerCommand::SetPlacement {
                            target_id: tid,
                            placement: pl,
                        });
                    }
                }
                IpcResponse::Ok
            }
            IpcRequest::SetDeviceParam {
                device_id,
                property,
                value,
            } => {
                {
                    let mut cfg = self.config.write().unwrap();
                    cfg.device_params
                        .entry(device_id.clone())
                        .or_default()
                        .insert(property.clone(), value.clone());
                    let _ = cfg.save_to(&self.config_path);
                }
                let workers = self.workers.lock().unwrap();
                if let Some(w) = workers.get(&device_id) {
                    let _ = w.cmd_tx.send(WorkerCommand::SetParam { property, value });
                }
                IpcResponse::Ok
            }
            IpcRequest::SetChannelComponents {
                device_id,
                channel_name,
                components,
            } => {
                {
                    let mut cfg = self.config.write().unwrap();
                    cfg.channel_components
                        .entry(device_id.clone())
                        .or_default()
                        .insert(channel_name.clone(), components.clone());
                    let _ = cfg.save_to(&self.config_path);
                }
                let workers = self.workers.lock().unwrap();
                if let Some(w) = workers.get(&device_id) {
                    let _ = w.cmd_tx.send(WorkerCommand::SetChannelComponents {
                        channel_name,
                        components,
                    });
                }
                IpcResponse::Ok
            }
            IpcRequest::SetFanMode { fan_id, mode } => {
                let mut cfg = self.config.write().unwrap();
                cfg.active_fan_modes_mut().insert(fan_id, mode);
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::ApplyFanModeToAll(mode) => {
                let fan_ids: Vec<String> = self
                    .cooling_snapshot
                    .read()
                    .unwrap()
                    .fans
                    .iter()
                    .filter(|f| f.controllable)
                    .map(|f| f.id.clone())
                    .collect();
                let mut cfg = self.config.write().unwrap();
                let modes = cfg.active_fan_modes_mut();
                for id in fan_ids {
                    modes.insert(id, mode.clone());
                }
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::UpsertFanCurve(curve) => {
                let mut cfg = self.config.write().unwrap();
                if let Some(existing) = cfg.fan_curves.iter_mut().find(|c| c.id == curve.id) {
                    *existing = curve;
                } else {
                    cfg.fan_curves.push(curve);
                }
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::DeleteFanCurve(curve_id) => {
                let mut cfg = self.config.write().unwrap();
                cfg.fan_curves.retain(|c| c.id != curve_id);
                for prof in &mut cfg.cooling_profiles {
                    for mode in prof.fan_modes.values_mut() {
                        if matches!(mode, FanControlMode::Curve { curve_id: id } if id == &curve_id) {
                            *mode = FanControlMode::Auto;
                        }
                    }
                }
                cfg.normalize();
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::SetActiveCoolingProfile(id) => {
                let mut cfg = self.config.write().unwrap();
                if cfg.cooling_profiles.iter().any(|p| p.id == id) {
                    cfg.active_cooling_profile = id;
                    let _ = cfg.save_to(&self.config_path);
                }
                IpcResponse::Ok
            }
            IpcRequest::CreateCoolingProfile(name) => {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    let mut cfg = self.config.write().unwrap();
                    let id = trimmed.to_ascii_lowercase().replace(' ', "_");
                    if !cfg.cooling_profiles.iter().any(|p| p.id == id) {
                        let current_modes = cfg.active_fan_modes().clone();
                        cfg.cooling_profiles.push(CoolingProfile {
                            id: id.clone(),
                            name: trimmed.to_string(),
                            fan_modes: current_modes,
                        });
                    }
                    cfg.active_cooling_profile = id;
                    let _ = cfg.save_to(&self.config_path);
                }
                IpcResponse::Ok
            }
            IpcRequest::DeleteCoolingProfile(id) => {
                let mut cfg = self.config.write().unwrap();
                if cfg.cooling_profiles.len() > 1 {
                    cfg.cooling_profiles.retain(|p| p.id != id);
                    cfg.normalize();
                    let _ = cfg.save_to(&self.config_path);
                }
                IpcResponse::Ok
            }
            IpcRequest::UpdateFanSettings { fan_id, settings } => {
                let mut cfg = self.config.write().unwrap();
                cfg.fan_settings.insert(fan_id, settings);
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::ApplyFanAccentToAll(hex) => {
                let fan_ids: Vec<String> = self
                    .cooling_snapshot
                    .read()
                    .unwrap()
                    .fans
                    .iter()
                    .map(|f| f.id.clone())
                    .collect();
                let mut cfg = self.config.write().unwrap();
                for id in fan_ids {
                    cfg.fan_settings
                        .entry(id)
                        .or_insert_with(FanSettings::default)
                        .accent_color = hex.clone();
                }
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::CalibrateFan(fan_id) => {
                self.calibrations.lock().unwrap().insert(
                    fan_id,
                    CalibrationJob {
                        phase: CalibrationPhase::FindingStall,
                        current_duty: 40.0,
                        ticks_at_step: 0,
                        stall_speed: None,
                        start_speed: None,
                    },
                );
                IpcResponse::Ok
            }
            IpcRequest::SetWledHosts(hosts) => {
                {
                    let mut cfg = self.config.write().unwrap();
                    cfg.wled_hosts = hosts;
                    let _ = cfg.save_to(&self.config_path);
                }
                self.sync_devices();
                IpcResponse::Ok
            }
            IpcRequest::RescanDevices => {
                self.stop_all_workers(false);
                self.sync_devices();
                IpcResponse::Ok
            }
            IpcRequest::GetPreviewFrame { width, height } => {
                let w = width.clamp(16, 320);
                let h = height.clamp(10, 200);
                let bcast = self.frame_rx.borrow().clone();
                let rgb_bytes = bcast.frame.downscale_rgb(w, h, bcast.brightness);
                IpcResponse::PreviewFrame {
                    width: w,
                    height: h,
                    rgb_bytes,
                }
            }
            IpcRequest::ShutdownDaemon => {
                self.request_shutdown();
                IpcResponse::Ok
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rrgb_core::EffectConfig;
    use rrgb_drivers::{HidEndpointInfo, MockHidTransport};

    #[test]
    fn supervisor_matches_builtin_asus_aura_and_streams_rgb() {
        let tmp_cfg = std::env::temp_dir()
            .join(format!("rrgb_sup_v3_test_{}", std::process::id()))
            .join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.active_effect = EffectConfig::Solid {
            color: "#336699".into(),
        };

        let ep = HidEndpointInfo {
            path: "mock://asus".into(),
            vendor_id: 0x0B05,
            product_id: 0x19AF,
            interface: 2,
            usage: 1,
            usage_page: 0xFF72,
            collection: 0,
            serial_number: None,
            product_string: Some("ASUS Aura".into()),
            manufacturer_string: Some("ASUS".into()),
        };
        let transport = Arc::new(MockHidTransport::new(vec![ep]));
        let notify = Arc::new(tokio::sync::Notify::new());
        let sup = DaemonSupervisor::new_with_options(
            cfg,
            tmp_cfg.clone(),
            transport.clone(),
            notify,
            false,
        );
        let render_join = sup.start_render_loop();

        thread::sleep(Duration::from_millis(120));
        let snap = sup.state_snapshot();
        assert_eq!(snap.devices.len(), 1);
        assert_eq!(snap.devices[0].driver_name, "asus-aura-usb");

        let traffic = transport.traffic_for("mock://asus").unwrap();
        let has_color = traffic
            .lock()
            .unwrap()
            .writes
            .iter()
            .any(|p| p[0] == 0xEC && p[1] == 0x40 && p[2] == 0x04 && p[5..8] == [0x33, 0x66, 0x99]);
        assert!(has_color);

        sup.request_shutdown();
        let _ = render_join.join();
        if let Some(p) = tmp_cfg.parent() {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}
