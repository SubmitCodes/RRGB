use crate::win_sys::{current_process_rss_bytes, running_process_names};
use rrgb_core::{
    AppConfig, BuiltInEffectRenderer, CanvasFrame, DaemonMetrics, DaemonStateSnapshot,
    DeviceSnapshot, DeviceStatus, EffectRenderer, IpcRequest, IpcResponse, LayoutPlacement,
    ParamValue, PluginLoadStatus,
};
use rrgb_plugin_host::{
    HidEndpointInfo, HidTransport, PluginMeta, PluginRegistry, PluginSession, scan_directories,
    validate_endpoint,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::watch;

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
    Suspend,
    Resume,
    Shutdown(bool),
}

struct DeviceWorkerHandle {
    device_id: String,
    hid_path: String,
    cmd_tx: std::sync::mpsc::Sender<WorkerCommand>,
    snapshot: Arc<RwLock<DeviceSnapshot>>,
    join: Option<thread::JoinHandle<()>>,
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
    registry: RwLock<PluginRegistry>,
    workers: Mutex<HashMap<String, DeviceWorkerHandle>>,
    transport: Arc<dyn HidTransport>,
    frame_tx: watch::Sender<FrameBroadcast>,
    frame_rx: watch::Receiver<FrameBroadcast>,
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
        let sup = Arc::new(Self {
            config: RwLock::new(config),
            config_path,
            registry: RwLock::new(PluginRegistry::default()),
            workers: Mutex::new(HashMap::new()),
            transport,
            frame_tx,
            frame_rx,
            actual_fps_x100: AtomicU32::new(0),
            running: AtomicBool::new(true),
            suspended: AtomicBool::new(false),
            shutdown_notify,
        });
        sup.reload_plugins();
        sup
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// Start the deterministic canvas render thread.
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

    /// Start periodic USB HID hot-plug discovery thread (polls every 2 seconds).
    pub fn start_hotplug_loop(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let sup = Arc::clone(self);
        thread::Builder::new()
            .name("rrgb-hotplug".into())
            .spawn(move || {
                while sup.running.load(Ordering::Relaxed) {
                    if !sup.suspended.load(Ordering::Relaxed) {
                        sup.sync_hid_devices();
                    }
                    for _ in 0..20 {
                        if !sup.running.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .expect("failed to spawn hotplug loop")
    }

    pub fn reload_plugins(self: &Arc<Self>) {
        let (plugin_dirs, component_dirs) = {
            let cfg = self.config.read().unwrap();
            (cfg.plugin_dirs.clone(), cfg.component_dirs.clone())
        };
        let reg = scan_directories(&plugin_dirs, &component_dirs);
        tracing::info!(
            "Loaded {} HID plugins, {} components ({} total plugin files)",
            reg.hid_plugins.len(),
            reg.components.len(),
            reg.diagnostics.len()
        );
        self.stop_all_workers(false);
        *self.registry.write().unwrap() = reg;
        self.sync_hid_devices();
    }

    pub fn sync_hid_devices(&self) {
        let Ok(endpoints) = self.transport.enumerate() else {
            return;
        };

        let present_paths: HashSet<String> = endpoints.iter().map(|e| e.path.clone()).collect();

        // Shut down disconnected devices
        let removed: Vec<DeviceWorkerHandle> = {
            let mut workers = self.workers.lock().unwrap();
            let stale_keys: Vec<String> = workers
                .iter()
                .filter(|(_, w)| !present_paths.contains(&w.hid_path))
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

        // Group sibling endpoints by (vid, pid)
        let mut by_vid_pid: HashMap<(u16, u16), Vec<HidEndpointInfo>> = HashMap::new();
        for ep in &endpoints {
            by_vid_pid
                .entry((ep.vendor_id, ep.product_id))
                .or_default()
                .push(ep.clone());
        }

        let reg = self.registry.read().unwrap().clone();
        let active_procs = running_process_names();

        // Match newly attached HID endpoints against indexed plugins (at most one worker per (vid, pid, serial/stable_id))
        let mut claimed_stable_ids: HashSet<String> = self
            .workers
            .lock()
            .unwrap()
            .values()
            .map(|w| w.device_id.clone())
            .collect();

        for ep in &endpoints {
            let stable_id = ep.stable_id();
            if claimed_stable_ids.contains(&stable_id) {
                continue;
            }
            let candidates = reg.matching_hid_plugins(ep.vendor_id, ep.product_id);
            let Some(plugin) = candidates
                .into_iter()
                .find(|meta| validate_endpoint(meta, ep))
                .cloned()
            else {
                continue;
            };

            let siblings = by_vid_pid
                .get(&(ep.vendor_id, ep.product_id))
                .cloned()
                .unwrap_or_else(|| vec![ep.clone()]);

            let active_conflicts: Vec<String> = plugin
                .conflicting_processes
                .iter()
                .filter(|p| active_procs.contains(&p.to_ascii_lowercase()))
                .cloned()
                .collect();

            claimed_stable_ids.insert(stable_id.clone());
            self.spawn_device_worker(stable_id, ep.clone(), siblings, plugin, &reg, active_conflicts);
        }
    }

    fn spawn_device_worker(
        &self,
        device_id: String,
        endpoint: HidEndpointInfo,
        siblings: Vec<HidEndpointInfo>,
        plugin: PluginMeta,
        reg: &PluginRegistry,
        active_conflicts: Vec<String>,
    ) {
        let (placement, sub_placements, initial_params, channel_comps) = {
            let cfg = self.config.read().unwrap();
            let placement = cfg
                .placements
                .get(&device_id)
                .cloned()
                .unwrap_or_else(|| LayoutPlacement {
                    x: plugin.default_position[0],
                    y: plugin.default_position[1],
                    scale: plugin.default_scale.max(1.0),
                    rotation_deg: 0.0,
                    enabled: true,
                });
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

        let components = Arc::new(reg.components.clone());
        let fallback_snap = DeviceSnapshot {
            id: device_id.clone(),
            name: plugin.name.clone(),
            plugin_name: plugin.name.clone(),
            plugin_path: plugin.file_path.clone(),
            vendor_id: endpoint.vendor_id,
            product_id: endpoint.product_id,
            device_type: plugin.device_type.clone(),
            size: plugin.size,
            led_names: plugin.led_names.clone(),
            led_positions: plugin.led_positions.clone(),
            placement: placement.clone(),
            channels: Vec::new(),
            subdevices: Vec::new(),
            parameters: plugin.parameters.clone(),
            parameter_values: initial_params.clone(),
            conflicting_processes: plugin.conflicting_processes.clone(),
            active_conflicts: active_conflicts.clone(),
            status: DeviceStatus::Running,
            frame_rate_target: None,
            recent_logs: Vec::new(),
        };

        let snapshot_arc = Arc::new(RwLock::new(fallback_snap));
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<WorkerCommand>();
        let transport = Arc::clone(&self.transport);
        let mut frame_rx = self.frame_rx.clone();
        let snap_for_thread = Arc::clone(&snapshot_arc);
        let dev_id_clone = device_id.clone();
        let hid_path = endpoint.path.clone();

        let join = thread::Builder::new()
            .name(format!("rrgb-dev-{}", &device_id[..device_id.len().min(18)]))
            .spawn(move || {
                let conn = match transport.open(&endpoint, siblings) {
                    Ok(c) => c,
                    Err(e) => {
                        snap_for_thread.write().unwrap().status =
                            DeviceStatus::Error(format!("HID open failed: {e}"));
                        return;
                    }
                };
                let mut session = match PluginSession::new(
                    plugin,
                    conn,
                    initial_params,
                    placement,
                    sub_placements,
                    channel_comps.clone(),
                    components,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        snap_for_thread.write().unwrap().status =
                            DeviceStatus::Error(format!("Plugin init failed: {e}"));
                        return;
                    }
                };

                if let Err(e) = session.initialize(&channel_comps) {
                    let snap = session.snapshot(
                        &dev_id_clone,
                        active_conflicts.clone(),
                        DeviceStatus::Error(format!("Initialize() error: {e}")),
                    );
                    *snap_for_thread.write().unwrap() = snap;
                    return;
                }

                *snap_for_thread.write().unwrap() =
                    session.snapshot(&dev_id_clone, active_conflicts.clone(), DeviceStatus::Running);

                let mut last_render = Instant::now() - Duration::from_secs(1);
                let mut paused_by_suspend = false;
                let mut consecutive_errors = 0u32;

                loop {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            WorkerCommand::SetParam { property, value } => {
                                let _ = session.set_parameter(&property, value);
                                *snap_for_thread.write().unwrap() = session.snapshot(
                                    &dev_id_clone,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::SetPlacement {
                                target_id,
                                placement,
                            } => {
                                session.set_placement(&target_id, &dev_id_clone, placement);
                                *snap_for_thread.write().unwrap() = session.snapshot(
                                    &dev_id_clone,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::SetChannelComponents {
                                channel_name,
                                components,
                            } => {
                                session.set_channel_components(&channel_name, components);
                                *snap_for_thread.write().unwrap() = session.snapshot(
                                    &dev_id_clone,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::Suspend => {
                                paused_by_suspend = true;
                                let _ = session.shutdown(true);
                                *snap_for_thread.write().unwrap() = session.snapshot(
                                    &dev_id_clone,
                                    active_conflicts.clone(),
                                    DeviceStatus::Paused,
                                );
                            }
                            WorkerCommand::Resume => {
                                paused_by_suspend = false;
                                let _ = session.initialize(&channel_comps);
                                *snap_for_thread.write().unwrap() = session.snapshot(
                                    &dev_id_clone,
                                    active_conflicts.clone(),
                                    DeviceStatus::Running,
                                );
                            }
                            WorkerCommand::Shutdown(suspending) => {
                                let _ = session.shutdown(suspending);
                                return;
                            }
                        }
                    }

                    if !paused_by_suspend {
                        let min_period = session
                            .frame_rate_target()
                            .map(|fps| Duration::from_secs_f64(1.0 / fps.max(1) as f64))
                            .unwrap_or(Duration::from_millis(16));

                        if last_render.elapsed() >= min_period {
                            let bcast = frame_rx.borrow_and_update().clone();
                            match session.render(bcast.frame, bcast.brightness) {
                                Ok(()) => {
                                    consecutive_errors = 0;
                                    let status = if bcast.paused {
                                        DeviceStatus::Paused
                                    } else {
                                        DeviceStatus::Running
                                    };
                                    *snap_for_thread.write().unwrap() = session.snapshot(
                                        &dev_id_clone,
                                        active_conflicts.clone(),
                                        status,
                                    );
                                }
                                Err(e) => {
                                    consecutive_errors += 1;
                                    *snap_for_thread.write().unwrap() = session.snapshot(
                                        &dev_id_clone,
                                        active_conflicts.clone(),
                                        DeviceStatus::Error(format!("Render() error: {e}")),
                                    );
                                    if consecutive_errors >= 5 {
                                        // Quarantine repeatedly failing plugin without crashing other devices
                                        tracing::warn!("Quarantining failing plugin {dev_id_clone}: {e}");
                                        return;
                                    }
                                }
                            }
                            last_render = Instant::now();
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            })
            .expect("failed to spawn device worker");

        self.workers.lock().unwrap().insert(
            device_id.clone(),
            DeviceWorkerHandle {
                device_id,
                hid_path,
                cmd_tx,
                snapshot: snapshot_arc,
                join: Some(join),
            },
        );
    }

    pub fn on_suspend(&self) {
        let should_blackout = self.config.read().unwrap().suspend_blackout;
        if !should_blackout {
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
        self.stop_all_workers(false);
        self.shutdown_notify.notify_waiters();
    }

    pub fn state_snapshot(&self) -> DaemonStateSnapshot {
        let cfg = self.config.read().unwrap().clone();
        let reg = self.registry.read().unwrap();
        let devices: Vec<DeviceSnapshot> = {
            let workers = self.workers.lock().unwrap();
            let mut list: Vec<DeviceSnapshot> = workers
                .values()
                .map(|w| w.snapshot.read().unwrap().clone())
                .collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            list
        };
        let deferred = reg
            .diagnostics
            .iter()
            .filter(|d| matches!(d.status, PluginLoadStatus::Deferred(_)))
            .count();
        let failed = reg
            .diagnostics
            .iter()
            .filter(|d| matches!(d.status, PluginLoadStatus::Error(_)))
            .count();

        let metrics = DaemonMetrics {
            actual_fps: self.actual_fps_x100.load(Ordering::Relaxed) as f32 / 100.0,
            target_fps: cfg.target_fps,
            rss_bytes: current_process_rss_bytes(),
            active_devices: devices.len(),
            loaded_plugins: reg.hid_plugins.len(),
            deferred_plugins: deferred,
            failed_plugins: failed,
            loaded_components: reg.components.len(),
            paused: cfg.paused || self.suspended.load(Ordering::Relaxed),
        };

        DaemonStateSnapshot {
            config: cfg,
            devices,
            diagnostics: reg.diagnostics.clone(),
            available_components: reg.components.values().cloned().collect(),
            metrics,
        }
    }

    pub fn handle_request(self: &Arc<Self>, req: IpcRequest) -> IpcResponse {
        match req {
            IpcRequest::Ping => IpcResponse::Pong,
            IpcRequest::GetState => IpcResponse::State(Box::new(self.state_snapshot())),
            IpcRequest::SetEffect(effect) => {
                let mut cfg = self.config.write().unwrap();
                cfg.active_effect = effect;
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::SetBrightness(b) => {
                let mut cfg = self.config.write().unwrap();
                cfg.brightness = b.clamp(0.0, 1.0);
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::SetTargetFps(fps) => {
                let mut cfg = self.config.write().unwrap();
                cfg.target_fps = fps.clamp(10, 60);
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::SetPaused(paused) => {
                let mut cfg = self.config.write().unwrap();
                cfg.paused = paused;
                let _ = cfg.save_to(&self.config_path);
                IpcResponse::Ok
            }
            IpcRequest::SetPlacement {
                target_id,
                placement,
            } => {
                {
                    let mut cfg = self.config.write().unwrap();
                    cfg.placements.insert(target_id.clone(), placement.clone());
                    let _ = cfg.save_to(&self.config_path);
                }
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
            IpcRequest::SetPluginDirs {
                plugin_dirs,
                component_dirs,
            } => {
                {
                    let mut cfg = self.config.write().unwrap();
                    cfg.plugin_dirs = plugin_dirs;
                    cfg.component_dirs = component_dirs;
                    let _ = cfg.save_to(&self.config_path);
                }
                self.reload_plugins();
                IpcResponse::Ok
            }
            IpcRequest::ReloadPlugins => {
                self.reload_plugins();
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
    use rrgb_plugin_host::MockHidTransport;

    #[test]
    fn supervisor_discovers_renders_and_hot_unplugs_mock_hid_device() {
        let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("plugins")
            .join("samples");
        let tmp_cfg = std::env::temp_dir()
            .join(format!("rrgb_sup_test_{}", std::process::id()))
            .join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.plugin_dirs = vec![samples.clone()];
        cfg.component_dirs = vec![samples.join("components")];
        cfg.active_effect = EffectConfig::Solid {
            color: "#336699".into(),
        };

        let ep = HidEndpointInfo {
            path: "mock://kb1".into(),
            vendor_id: 0x1209,
            product_id: 0xaa01,
            interface: 0,
            usage: 0,
            usage_page: 0xff00,
            collection: 0,
            serial_number: Some("KB01".into()),
            product_string: Some("Sample KB".into()),
            manufacturer_string: None,
        };
        let transport = Arc::new(MockHidTransport::new(vec![ep.clone()]));
        let notify = Arc::new(tokio::sync::Notify::new());
        let sup = DaemonSupervisor::new(cfg, tmp_cfg.clone(), transport.clone(), notify);
        let render_handle = sup.start_render_loop();

        thread::sleep(Duration::from_millis(120));
        let snap = sup.state_snapshot();
        assert_eq!(snap.devices.len(), 1);
        assert_eq!(snap.devices[0].name, "RRGB Sample HID Keyboard");

        // Verify mock HID received rendered solid-color frames
        let traffic = transport.traffic_for("mock://kb1").unwrap();
        let last_pkt = {
            let guard = traffic.lock().unwrap();
            assert!(!guard.writes.is_empty());
            guard.writes.last().unwrap().clone()
        };
        assert_eq!(&last_pkt[0..4], &[0x01, 0x33, 0x66, 0x99]);

        // Hot-unplug device
        transport.set_devices(vec![]);
        sup.sync_hid_devices();
        assert_eq!(sup.state_snapshot().devices.len(), 0);

        sup.request_shutdown();
        let _ = render_handle.join();
        if let Some(p) = tmp_cfg.parent() {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}
