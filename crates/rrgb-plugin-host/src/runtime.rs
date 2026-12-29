use crate::discovery::{PluginMeta, sleep_ms_bounded};
use crate::hid::HidConnection;
use anyhow::{Result, anyhow};
use rquickjs::{Array, Context, Ctx, Function, Module, Object, Runtime, Value};
use rrgb_core::{
    CanvasFrame, ChannelInfo, ColorOrder, ComponentDef, ControllableParameter, DeviceSnapshot,
    DeviceStatus, LayoutPlacement, ParamValue, Rgb, SubdeviceInfo,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_RECENT_LOGS: usize = 50;

#[derive(Debug, Clone)]
struct ChannelState {
    name: String,
    max_leds: u32,
    assigned_components: Vec<String>,
}

struct BridgeState {
    meta: PluginMeta,
    conn: Box<dyn HidConnection>,
    frame: Arc<CanvasFrame>,
    brightness: f32,
    placement: LayoutPlacement,
    subdevice_placements: BTreeMap<String, LayoutPlacement>,
    device_name: String,
    device_size: [u32; 2],
    led_names: Vec<String>,
    led_positions: Vec<[f32; 2]>,
    led_limit: Option<u32>,
    channels: Vec<ChannelState>,
    subdevices: BTreeMap<String, SubdeviceInfo>,
    components: Arc<BTreeMap<String, ComponentDef>>,
    parameters: Vec<ControllableParameter>,
    parameter_values: BTreeMap<String, ParamValue>,
    frame_rate_target: Option<u32>,
    last_read_size: usize,
    logs: VecDeque<String>,
}

impl BridgeState {
    fn push_log(&mut self, msg: String) {
        if self.logs.len() >= MAX_RECENT_LOGS {
            self.logs.pop_front();
        }
        self.logs.push_back(msg);
    }

    fn channel_led_count(&self, channel_name: &str) -> u32 {
        let Some(ch) = self.channels.iter().find(|c| c.name == channel_name) else {
            return 0;
        };
        let sum: u32 = ch
            .assigned_components
            .iter()
            .filter_map(|label| self.components.get(label))
            .map(|c| c.led_count)
            .sum();
        let capped = sum.min(ch.max_leds);
        if let Some(limit) = self.led_limit {
            capped.min(limit)
        } else {
            capped
        }
    }

    fn channel_component_names(&self, channel_name: &str) -> Vec<String> {
        let Some(ch) = self.channels.iter().find(|c| c.name == channel_name) else {
            return Vec::new();
        };
        ch.assigned_components
            .iter()
            .enumerate()
            .map(|(i, label)| format!("{label} #{i}"))
            .collect()
    }

    fn sample_component_rgb(&self, channel_name: &str, comp_key: &str) -> Vec<Rgb> {
        let Some(ch) = self.channels.iter().find(|c| c.name == channel_name) else {
            return Vec::new();
        };
        for (idx, comp_label) in ch.assigned_components.iter().enumerate() {
            let instance_name = format!("{comp_label} #{idx}");
            if instance_name != comp_key && comp_label != comp_key {
                continue;
            }
            let Some(comp) = self.components.get(comp_label) else {
                continue;
            };
            let sub_key = format!("channel:{channel_name}:{idx}");
            let placement = self
                .subdevice_placements
                .get(&sub_key)
                .cloned()
                .unwrap_or_else(|| self.placement.clone());
            let size = [comp.width.max(1), comp.height.max(1)];
            let mut out = Vec::with_capacity(comp.led_count as usize);
            for led_i in 0..(comp.led_count as usize) {
                let mapped_idx = comp
                    .led_mapping
                    .get(led_i)
                    .copied()
                    .map(|m| m as usize)
                    .unwrap_or(led_i);
                let coord = comp
                    .led_coordinates
                    .get(mapped_idx)
                    .copied()
                    .or_else(|| comp.led_coordinates.get(led_i).copied())
                    .unwrap_or([led_i as f32, 0.0]);
                out.push(
                    self.frame
                        .sample_device_led(&placement, size, coord, self.brightness),
                );
            }
            return out;
        }
        Vec::new()
    }

    fn sample_channel_rgb(&self, channel_name: &str) -> Vec<Rgb> {
        let Some(ch) = self.channels.iter().find(|c| c.name == channel_name) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let cap = self.channel_led_count(channel_name) as usize;
        for (idx, comp_label) in ch.assigned_components.iter().enumerate() {
            let Some(comp) = self.components.get(comp_label) else {
                continue;
            };
            let sub_key = format!("channel:{channel_name}:{idx}");
            let placement = self
                .subdevice_placements
                .get(&sub_key)
                .cloned()
                .unwrap_or_else(|| self.placement.clone());
            let size = [comp.width.max(1), comp.height.max(1)];
            let count = comp.led_count as usize;
            for led_i in 0..count {
                if out.len() >= cap {
                    return out;
                }
                let mapped_idx = comp
                    .led_mapping
                    .get(led_i)
                    .copied()
                    .map(|m| m as usize)
                    .unwrap_or(led_i);
                let coord = comp
                    .led_coordinates
                    .get(mapped_idx)
                    .copied()
                    .or_else(|| comp.led_coordinates.get(led_i).copied())
                    .unwrap_or([led_i as f32, 0.0]);
                out.push(
                    self.frame
                        .sample_device_led(&placement, size, coord, self.brightness),
                );
            }
        }
        out
    }

    fn rebuild_channel_subdevices(&mut self) {
        // Keep plugin-created subdevices (`channel_name == None`), rebuild channel component subdevices.
        self.subdevices.retain(|_, s| s.channel_name.is_none());
        let mut offset_idx = 0usize;
        for ch in &self.channels {
            for (i, comp_label) in ch.assigned_components.iter().enumerate() {
                if let Some(comp) = self.components.get(comp_label) {
                    let sub_id = format!("channel:{}:{i}", ch.name);
                    let placement = self
                        .subdevice_placements
                        .entry(sub_id.clone())
                        .or_insert_with(|| LayoutPlacement {
                            x: (self.placement.x + 30.0 * (offset_idx as f32 + 1.0))
                                .clamp(20.0, 300.0),
                            y: self.placement.y,
                            scale: 4.0,
                            rotation_deg: 0.0,
                            enabled: true,
                        })
                        .clone();
                    offset_idx += 1;
                    self.subdevices.insert(
                        sub_id.clone(),
                        SubdeviceInfo {
                            id: sub_id,
                            name: format!("{} - {}", ch.name, comp.label()),
                            size: [comp.width.max(1), comp.height.max(1)],
                            led_names: comp.led_names.clone(),
                            led_positions: comp.led_coordinates.clone(),
                            placement,
                            channel_name: Some(ch.name.clone()),
                        },
                    );
                }
            }
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Isolated per-device QuickJS execution session.
pub struct PluginSession {
    _rt: Runtime,
    ctx: Context,
    deadline_ms: Arc<AtomicU64>,
    state: Rc<RefCell<BridgeState>>,
}

impl PluginSession {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        meta: PluginMeta,
        conn: Box<dyn HidConnection>,
        initial_params: BTreeMap<String, ParamValue>,
        placement: LayoutPlacement,
        subdevice_placements: BTreeMap<String, LayoutPlacement>,
        channel_components: BTreeMap<String, Vec<String>>,
        components: Arc<BTreeMap<String, ComponentDef>>,
    ) -> Result<Self> {
        let rt = Runtime::new()?;
        crate::builtin_modules::attach_signalrgb_loader(&rt);
        // Cap per-device QuickJS heap to 8 MiB to keep memory strictly bounded.
        rt.set_memory_limit(8 * 1024 * 1024);

        let deadline_ms = Arc::new(AtomicU64::new(u64::MAX));
        let dl_clone = Arc::clone(&deadline_ms);
        rt.set_interrupt_handler(Some(Box::new(move || {
            now_ms() > dl_clone.load(Ordering::Relaxed)
        })));

        let mut merged_params = BTreeMap::new();
        for p in &meta.parameters {
            if let Some(def) = &p.default {
                merged_params.insert(p.property.clone(), def.clone());
            }
        }
        for (k, v) in initial_params {
            merged_params.insert(k, v);
        }

        let state = Rc::new(RefCell::new(BridgeState {
            device_name: meta.name.clone(),
            device_size: meta.size,
            led_names: meta.led_names.clone(),
            led_positions: meta.led_positions.clone(),
            parameters: meta.parameters.clone(),
            meta,
            conn,
            frame: Arc::new(CanvasFrame::default()),
            brightness: 1.0,
            placement,
            subdevice_placements,
            led_limit: None,
            channels: Vec::new(),
            subdevices: BTreeMap::new(),
            components,
            parameter_values: merged_params,
            frame_rate_target: None,
            last_read_size: 0,
            logs: VecDeque::new(),
        }));

        let ctx = Context::full(&rt)?;
        deadline_ms.store(now_ms() + 3000, Ordering::Relaxed);
        ctx.with(|ctx| -> Result<()> {
            install_device_api(&ctx, Rc::clone(&state))?;
            inject_parameter_globals(&ctx, &state.borrow().parameter_values)?;
            let mod_name = state
                .borrow()
                .meta
                .file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("plugin.js")
                .to_string();
            let src = state.borrow().meta.source.clone();
            let (module, _) = Module::declare(ctx.clone(), mod_name, src)
                .map_err(|e| anyhow!("plugin compile error: {}", format_js_error(&ctx, e)))?
                .eval()
                .map_err(|e| anyhow!("plugin eval error: {}", format_js_error(&ctx, e)))?;

            // Expose module exports on a private global so lifecycle methods can call them fast.
            let ns = module.namespace()?;
            ctx.globals().set("__rrgb_plugin", ns)?;
            Ok(())
        })?;
        deadline_ms.store(u64::MAX, Ordering::Relaxed);

        // Apply saved channel components once channels exist (also applied after Initialize).
        let mut session = Self {
            _rt: rt,
            ctx,
            deadline_ms,
            state,
        };
        session.apply_saved_channel_components(&channel_components);
        Ok(session)
    }

    fn apply_saved_channel_components(&mut self, map: &BTreeMap<String, Vec<String>>) {
        let mut st = self.state.borrow_mut();
        for ch in &mut st.channels {
            if let Some(comps) = map.get(&ch.name) {
                ch.assigned_components = comps.clone();
            }
        }
        st.rebuild_channel_subdevices();
    }

    pub fn initialize(&mut self, saved_channel_components: &BTreeMap<String, Vec<String>>) -> Result<()> {
        self.call_lifecycle("Initialize", (), 5000)?;
        self.apply_saved_channel_components(saved_channel_components);
        Ok(())
    }

    pub fn render(&mut self, frame: Arc<CanvasFrame>, brightness: f32) -> Result<()> {
        {
            let mut st = self.state.borrow_mut();
            st.frame = frame;
            st.brightness = brightness;
        }
        self.call_lifecycle("Render", (), 500)
    }

    pub fn shutdown(&mut self, system_suspending: bool) -> Result<()> {
        self.call_lifecycle("Shutdown", (system_suspending,), 2000)
    }

    pub fn set_parameter(&mut self, property: &str, value: ParamValue) -> Result<()> {
        self.state
            .borrow_mut()
            .parameter_values
            .insert(property.to_string(), value.clone());
        self.deadline_ms.store(now_ms() + 500, Ordering::Relaxed);
        let res = self.ctx.with(|ctx| -> Result<()> {
            set_global_param(&ctx, property, &value)?;
            let hook_name = format!("on{property}Changed");
            let ns: Object = ctx.globals().get("__rrgb_plugin")?;
            if let Ok(hook) = ns.get::<_, Function>(&hook_name) {
                let _: Value = hook
                    .call(())
                    .map_err(|e| anyhow!("{hook_name} failed: {}", format_js_error(&ctx, e)))?;
            }
            Ok(())
        });
        self.deadline_ms.store(u64::MAX, Ordering::Relaxed);
        res
    }

    pub fn set_placement(&mut self, target_id: &str, device_id: &str, placement: LayoutPlacement) {
        let mut st = self.state.borrow_mut();
        if target_id == device_id {
            st.placement = placement;
        } else {
            st.subdevice_placements
                .insert(target_id.to_string(), placement.clone());
            if let Some(sub) = st.subdevices.get_mut(target_id) {
                sub.placement = placement;
            }
        }
    }

    pub fn set_channel_components(&mut self, channel_name: &str, components: Vec<String>) {
        let mut st = self.state.borrow_mut();
        if let Some(ch) = st.channels.iter_mut().find(|c| c.name == channel_name) {
            ch.assigned_components = components;
        }
        st.rebuild_channel_subdevices();
    }

    pub fn frame_rate_target(&self) -> Option<u32> {
        self.state.borrow().frame_rate_target
    }

    pub fn snapshot(
        &self,
        id: &str,
        active_conflicts: Vec<String>,
        status: DeviceStatus,
    ) -> DeviceSnapshot {
        let st = self.state.borrow();
        let channels = st
            .channels
            .iter()
            .map(|ch| ChannelInfo {
                name: ch.name.clone(),
                max_leds: ch.max_leds,
                assigned_components: ch.assigned_components.clone(),
                total_leds: st.channel_led_count(&ch.name),
            })
            .collect();
        let info = st.conn.info();
        DeviceSnapshot {
            id: id.to_string(),
            name: st.device_name.clone(),
            plugin_name: st.meta.name.clone(),
            plugin_path: st.meta.file_path.clone(),
            vendor_id: info.vendor_id,
            product_id: info.product_id,
            device_type: st.meta.device_type.clone(),
            size: st.device_size,
            led_names: st.led_names.clone(),
            led_positions: st.led_positions.clone(),
            placement: st.placement.clone(),
            channels,
            subdevices: st.subdevices.values().cloned().collect(),
            parameters: st.parameters.clone(),
            parameter_values: st.parameter_values.clone(),
            conflicting_processes: st.meta.conflicting_processes.clone(),
            active_conflicts,
            status,
            frame_rate_target: st.frame_rate_target,
            recent_logs: st.logs.iter().cloned().collect(),
        }
    }

    fn call_lifecycle<A>(&mut self, fn_name: &str, args: A, timeout_ms: u64) -> Result<()>
    where
        A: for<'js> rquickjs::function::IntoArgs<'js>,
    {
        self.deadline_ms
            .store(now_ms() + timeout_ms, Ordering::Relaxed);
        let res = self.ctx.with(|ctx| -> Result<()> {
            let ns: Object = ctx.globals().get("__rrgb_plugin")?;
            if let Ok(func) = ns.get::<_, Function>(fn_name) {
                let _: Value = func
                    .call(args)
                    .map_err(|e| anyhow!("{fn_name}() failed: {}", format_js_error(&ctx, e)))?;
            }
            Ok(())
        });
        self.deadline_ms.store(u64::MAX, Ordering::Relaxed);
        res
    }
}

fn format_js_error(ctx: &Ctx<'_>, err: rquickjs::Error) -> String {
    if matches!(err, rquickjs::Error::Exception) {
        let caught = ctx.catch();
        if let Some(exc) = caught.as_exception() {
            let msg = exc.message().unwrap_or_else(|| "JS Exception".into());
            if let Some(stack) = exc.stack() {
                let first_line = stack.lines().next().unwrap_or("").trim();
                if !first_line.is_empty() {
                    return format!("{msg} ({first_line})");
                }
            }
            return msg;
        }
        if let Some(obj) = caught.as_object() {
            let msg: String = obj.get("message").unwrap_or_else(|_| format!("{caught:?}"));
            let stack: String = obj.get("stack").unwrap_or_default();
            let first = stack.lines().next().unwrap_or("").trim();
            if !first.is_empty() {
                return format!("{msg} ({first})");
            }
            return msg;
        }
        if let Some(s) = caught.as_string() {
            if let Ok(st) = s.to_string() {
                return st;
            }
        }
        return format!("{caught:?}");
    }
    err.to_string()
}

fn inject_parameter_globals(
    ctx: &Ctx<'_>,
    values: &BTreeMap<String, ParamValue>,
) -> Result<()> {
    for (k, v) in values {
        set_global_param(ctx, k, v)?;
    }
    Ok(())
}

fn set_global_param(ctx: &Ctx<'_>, key: &str, value: &ParamValue) -> Result<()> {
    let globals = ctx.globals();
    match value {
        ParamValue::Bool(b) => globals.set(key, *b)?,
        ParamValue::Number(n) => globals.set(key, *n)?,
        ParamValue::String(s) => globals.set(key, s.as_str())?,
    }
    Ok(())
}

fn js_array_to_bytes(val: &Value<'_>) -> Vec<u8> {
    if let Some(arr) = val.as_array() {
        let mut out = Vec::with_capacity(arr.len());
        for i in 0..arr.len() {
            if let Ok(v) = arr.get::<Value>(i) {
                let b = v.as_number().map(|n| (n as i64 & 0xff) as u8).unwrap_or(0);
                out.push(b);
            }
        }
        return out;
    }
    Vec::new()
}

fn bytes_to_js_array<'js>(ctx: &Ctx<'js>, bytes: &[u8]) -> rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    for (i, b) in bytes.iter().enumerate() {
        arr.set(i, *b as i32)?;
    }
    Ok(arr)
}

fn parse_order_value(val: Option<Value<'_>>) -> [usize; 3] {
    let Some(v) = val else {
        return [0, 1, 2];
    };
    if let Some(s) = v.as_string() {
        if let Ok(st) = s.to_string() {
            return match ColorOrder::parse(&st) {
                ColorOrder::Rgb => [0, 1, 2],
                ColorOrder::Rbg => [0, 2, 1],
                ColorOrder::Grb => [1, 0, 2],
                ColorOrder::Gbr => [1, 2, 0],
                ColorOrder::Brg => [2, 0, 1],
                ColorOrder::Bgr => [2, 1, 0],
            };
        }
    }
    if let Some(arr) = v.as_array() {
        if arr.len() >= 3 {
            let a = arr.get::<usize>(0).unwrap_or(0).min(2);
            let b = arr.get::<usize>(1).unwrap_or(1).min(2);
            let c = arr.get::<usize>(2).unwrap_or(2).min(2);
            return [a, b, c];
        }
    }
    [0, 1, 2]
}

fn format_color_array<'js>(
    ctx: &Ctx<'js>,
    colors: &[Rgb],
    mode: &str,
    order: [usize; 3],
) -> rquickjs::Result<Array<'js>> {
    let arr = Array::new(ctx.clone())?;
    let m = mode.to_ascii_lowercase();
    if m == "separately" {
        let channels = [Array::new(ctx.clone())?, Array::new(ctx.clone())?, Array::new(ctx.clone())?];
        for (i, c) in colors.iter().enumerate() {
            let rgb = c.to_array();
            channels[0].set(i, rgb[order[0]] as i32)?;
            channels[1].set(i, rgb[order[1]] as i32)?;
            channels[2].set(i, rgb[order[2]] as i32)?;
        }
        arr.set(0, channels[0].clone())?;
        arr.set(1, channels[1].clone())?;
        arr.set(2, channels[2].clone())?;
    } else if m == "sequential" {
        let n = colors.len();
        for (i, c) in colors.iter().enumerate() {
            let rgb = c.to_array();
            arr.set(i, rgb[order[0]] as i32)?;
            arr.set(n + i, rgb[order[1]] as i32)?;
            arr.set(2 * n + i, rgb[order[2]] as i32)?;
        }
    } else {
        // Default "Inline": flat [c0, c1, c2, ...]
        for (i, c) in colors.iter().enumerate() {
            let rgb = c.to_array();
            arr.set(i * 3, rgb[order[0]] as i32)?;
            arr.set(i * 3 + 1, rgb[order[1]] as i32)?;
            arr.set(i * 3 + 2, rgb[order[2]] as i32)?;
        }
    }
    Ok(arr)
}

fn install_device_api<'js>(ctx: &Ctx<'js>, state: Rc<RefCell<BridgeState>>) -> Result<()> {
    let dev = Object::new(ctx.clone())?;

    // device.log(msg, ...opts)
    {
        let st = Rc::clone(&state);
        dev.set(
            "log",
            Function::new(
                ctx.clone(),
                move |args: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> {
                    if let Some(msg) = args.0.first() {
                        let text = if let Some(s) = msg.as_string() {
                            s.to_string().unwrap_or_default()
                        } else if let Some(n) = msg.as_number() {
                            n.to_string()
                        } else if let Some(b) = msg.as_bool() {
                            b.to_string()
                        } else {
                            format!("{:?}", msg.type_of())
                        };
                        st.borrow_mut().push_log(text);
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // device.flush()
    {
        let st = Rc::clone(&state);
        dev.set(
            "flush",
            Function::new(ctx.clone(), move || -> rquickjs::Result<()> {
                st.borrow_mut().conn.clear_read_buffer();
                Ok(())
            })?,
        )?;
    }

    // device.pause(ms)
    dev.set(
        "pause",
        Function::new(ctx.clone(), |ms: f64| -> rquickjs::Result<()> {
            if ms > 0.0 {
                sleep_ms_bounded(ms as u64);
            }
            Ok(())
        })?,
    )?;

    // device.write(packet, size)
    {
        let st = Rc::clone(&state);
        dev.set(
            "write",
            Function::new(
                ctx.clone(),
                move |packet: Value<'_>, size: rquickjs::function::Opt<usize>| -> rquickjs::Result<i32> {
                    let bytes = js_array_to_bytes(&packet);
                    let target = size.0.unwrap_or(bytes.len());
                    match st.borrow_mut().conn.write_report(&bytes, target) {
                        Ok(n) => Ok(n as i32),
                        Err(e) => {
                            st.borrow_mut().push_log(format!("HID write error: {e}"));
                            Ok(-1)
                        }
                    }
                },
            )?,
        )?;
    }

    // device.read(packet, size, timeout?)
    {
        let st = Rc::clone(&state);
        dev.set(
            "read",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      packet: Value<'js>,
                      size: usize,
                      timeout: rquickjs::function::Opt<i32>|
                      -> rquickjs::Result<Array<'js>> {
                    let req = js_array_to_bytes(&packet);
                    let timeout_ms = timeout.0.unwrap_or(100);
                    let data = {
                        let mut guard = st.borrow_mut();
                        match guard.conn.read_report(size, timeout_ms) {
                            Ok(bytes) => {
                                // Windows hidapi omits the leading 0x00 report ID on non-numbered reports;
                                // SignalRGB plugins expect index 0 to hold the 0x00 report ID when requested.
                                let aligned = if req.first() == Some(&0)
                                    && !bytes.is_empty()
                                    && bytes.len() + 1 == size
                                {
                                    let mut v = Vec::with_capacity(size);
                                    v.push(0x00);
                                    v.extend_from_slice(&bytes);
                                    v
                                } else {
                                    bytes
                                };
                                guard.last_read_size = aligned.len();
                                aligned
                            }
                            Err(_) => {
                                guard.last_read_size = 0;
                                Vec::new()
                            }
                        }
                    };
                    let mut padded = vec![0u8; size];
                    let copy_len = data.len().min(size);
                    padded[..copy_len].copy_from_slice(&data[..copy_len]);
                    bytes_to_js_array(&ctx, &padded)
                },
            )?,
        )?;
    }

    // device.send_report(packet, size)
    {
        let st = Rc::clone(&state);
        dev.set(
            "send_report",
            Function::new(
                ctx.clone(),
                move |packet: Value<'_>, size: rquickjs::function::Opt<usize>| -> rquickjs::Result<i32> {
                    let bytes = js_array_to_bytes(&packet);
                    let target = size.0.unwrap_or(bytes.len());
                    match st.borrow_mut().conn.send_feature_report(&bytes, target) {
                        Ok(()) => Ok(target as i32),
                        Err(e) => {
                            st.borrow_mut().push_log(format!("HID send_report error: {e}"));
                            Ok(-1)
                        }
                    }
                },
            )?,
        )?;
    }

    // device.get_report(packet, size)
    {
        let st = Rc::clone(&state);
        dev.set(
            "get_report",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, packet: Value<'js>, size: usize| -> rquickjs::Result<Array<'js>> {
                    let req = js_array_to_bytes(&packet);
                    let report_id = req.first().copied().unwrap_or(0);
                    let data = {
                        let mut guard = st.borrow_mut();
                        match guard.conn.get_feature_report(report_id, size) {
                            Ok(bytes) => {
                                guard.last_read_size = bytes.len();
                                bytes
                            }
                            Err(_) => {
                                guard.last_read_size = 0;
                                vec![0u8; size]
                            }
                        }
                    };
                    bytes_to_js_array(&ctx, &data)
                },
            )?,
        )?;
    }

    // device.clearReadBuffer()
    {
        let st = Rc::clone(&state);
        dev.set(
            "clearReadBuffer",
            Function::new(ctx.clone(), move || -> rquickjs::Result<()> {
                st.borrow_mut().conn.clear_read_buffer();
                Ok(())
            })?,
        )?;
    }

    // device.getLastReadSize()
    {
        let st = Rc::clone(&state);
        dev.set(
            "getLastReadSize",
            Function::new(ctx.clone(), move || -> rquickjs::Result<i32> {
                Ok(st.borrow().last_read_size as i32)
            })?,
        )?;
    }

    // device.set_endpoint(usage, usage_page, interface, collection)
    {
        let st = Rc::clone(&state);
        dev.set(
            "set_endpoint",
            Function::new(
                ctx.clone(),
                move |usage: rquickjs::function::Opt<i32>,
                      usage_page: rquickjs::function::Opt<i32>,
                      interface: rquickjs::function::Opt<i32>,
                      collection: rquickjs::function::Opt<i32>|
                      -> rquickjs::Result<bool> {
                    let u = usage.0.unwrap_or(0).max(0) as u16;
                    let up = usage_page.0.unwrap_or(0).max(0) as u16;
                    let iface = interface.0.unwrap_or(-1);
                    let coll = collection.0.unwrap_or(-1);
                    Ok(st.borrow_mut().conn.set_endpoint(u, up, iface, coll).is_ok())
                },
            )?,
        )?;
    }

    // device.productId()
    {
        let st = Rc::clone(&state);
        dev.set(
            "productId",
            Function::new(ctx.clone(), move || -> rquickjs::Result<i32> {
                Ok(st.borrow().conn.info().product_id as i32)
            })?,
        )?;
    }

    // device.getHidEndpoints()
    {
        let st = Rc::clone(&state);
        dev.set(
            "getHidEndpoints",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| -> rquickjs::Result<Array<'js>> {
                let eps = st.borrow().conn.endpoints();
                let arr = Array::new(ctx.clone())?;
                for (i, ep) in eps.iter().enumerate() {
                    let o = Object::new(ctx.clone())?;
                    o.set("interface", ep.interface)?;
                    o.set("usage", ep.usage as i32)?;
                    o.set("usage_page", ep.usage_page as i32)?;
                    o.set("collection", ep.collection)?;
                    arr.set(i, o)?;
                }
                Ok(arr)
            })?,
        )?;
    }

    // device.getHidInfo()
    {
        let st = Rc::clone(&state);
        dev.set(
            "getHidInfo",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| -> rquickjs::Result<Object<'js>> {
                let info = st.borrow().conn.info();
                let o = Object::new(ctx.clone())?;
                o.set("vendorId", info.vendor_id as i32)?;
                o.set("productId", info.product_id as i32)?;
                o.set("interface", info.interface)?;
                o.set("usage", info.usage as i32)?;
                o.set("usage_page", info.usage_page as i32)?;
                o.set("serial", info.serial_number.unwrap_or_default())?;
                o.set("product", info.product_string.unwrap_or_default())?;
                Ok(o)
            })?,
        )?;
    }

    // device.color(x, y)
    {
        let st = Rc::clone(&state);
        dev.set(
            "color",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, x: f64, y: f64| -> rquickjs::Result<Array<'js>> {
                    let rgb = {
                        let g = st.borrow();
                        g.frame
                            .sample_device_led(&g.placement, g.device_size, [x as f32, y as f32], g.brightness)
                    };
                    let arr = Array::new(ctx.clone())?;
                    arr.set(0, rgb.r as i32)?;
                    arr.set(1, rgb.g as i32)?;
                    arr.set(2, rgb.b as i32)?;
                    Ok(arr)
                },
            )?,
        )?;
    }

    // device.subdeviceColor(id, x, y)
    {
        let st = Rc::clone(&state);
        dev.set(
            "subdeviceColor",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, id: String, x: f64, y: f64| -> rquickjs::Result<Array<'js>> {
                    let rgb = {
                        let g = st.borrow();
                        if let Some(sub) = g.subdevices.get(&id) {
                            g.frame.sample_device_led(
                                &sub.placement,
                                sub.size,
                                [x as f32, y as f32],
                                g.brightness,
                            )
                        } else {
                            g.frame.sample_device_led(
                                &g.placement,
                                g.device_size,
                                [x as f32, y as f32],
                                g.brightness,
                            )
                        }
                    };
                    let arr = Array::new(ctx.clone())?;
                    arr.set(0, rgb.r as i32)?;
                    arr.set(1, rgb.g as i32)?;
                    arr.set(2, rgb.b as i32)?;
                    Ok(arr)
                },
            )?,
        )?;
    }

    // device.createColorArray(hex, count, mode, order)
    dev.set(
        "createColorArray",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>,
             hex: String,
             count: usize,
             mode: rquickjs::function::Opt<String>,
             order: rquickjs::function::Opt<Value<'js>>|
             -> rquickjs::Result<Array<'js>> {
                let rgb = Rgb::from_hex(&hex).unwrap_or(Rgb::BLACK);
                let colors = vec![rgb; count.min(4096)];
                let mode_str = mode.0.unwrap_or_else(|| "Inline".into());
                let ord = parse_order_value(order.0);
                format_color_array(&ctx, &colors, &mode_str, ord)
            },
        )?,
    )?;

    // device.addChannel(name, maxLeds, ...extra)
    {
        let st = Rc::clone(&state);
        dev.set(
            "addChannel",
            Function::new(
                ctx.clone(),
                move |name: String,
                      max_leds: u32,
                      _extra: rquickjs::function::Rest<Value<'js>>|
                      -> rquickjs::Result<()> {
                    let mut g = st.borrow_mut();
                    if let Some(ch) = g.channels.iter_mut().find(|c| c.name == name) {
                        ch.max_leds = max_leds;
                    } else {
                        g.channels.push(ChannelState {
                            name,
                            max_leds,
                            assigned_components: Vec::new(),
                        });
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    // device.SetLedLimit(limit)
    {
        let st = Rc::clone(&state);
        dev.set(
            "SetLedLimit",
            Function::new(ctx.clone(), move |limit: u32| -> rquickjs::Result<()> {
                st.borrow_mut().led_limit = Some(limit);
                Ok(())
            })?,
        )?;
    }

    // Internal helpers backing device.channel(name)
    {
        let st = Rc::clone(&state);
        dev.set(
            "__channelLedCount",
            Function::new(ctx.clone(), move |name: String| -> rquickjs::Result<u32> {
                Ok(st.borrow().channel_led_count(&name))
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "__channelGetColors",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      name: String,
                      mode: rquickjs::function::Opt<String>,
                      order: rquickjs::function::Opt<Value<'js>>|
                      -> rquickjs::Result<Array<'js>> {
                    let colors = st.borrow().sample_channel_rgb(&name);
                    let mode_str = mode.0.unwrap_or_else(|| "Inline".into());
                    let ord = parse_order_value(order.0);
                    format_color_array(&ctx, &colors, &mode_str, ord)
                },
            )?,
        )?;
    }

    {
        let st = Rc::clone(&state);
        dev.set(
            "__channelComponentNames",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, name: String| -> rquickjs::Result<Array<'js>> {
                    let names = st.borrow().channel_component_names(&name);
                    let arr = Array::new(ctx.clone())?;
                    for (i, n) in names.iter().enumerate() {
                        arr.set(i, n.as_str())?;
                    }
                    Ok(arr)
                },
            )?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "__channelComponentColors",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      channel_name: String,
                      comp_name: String,
                      mode: rquickjs::function::Opt<String>,
                      order: rquickjs::function::Opt<Value<'js>>|
                      -> rquickjs::Result<Array<'js>> {
                    let colors = st.borrow().sample_component_rgb(&channel_name, &comp_name);
                    let mode_str = mode.0.unwrap_or_else(|| "Inline".into());
                    let ord = parse_order_value(order.0);
                    format_color_array(&ctx, &colors, &mode_str, ord)
                },
            )?,
        )?;
    }

    // device.getChannelPulseColor(name)
    dev.set(
        "getChannelPulseColor",
        Function::new(ctx.clone(), |_name: String| -> rquickjs::Result<String> {
            Ok("#009bde".into())
        })?,
    )?;

    // Subdevice management
    {
        let st = Rc::clone(&state);
        dev.set(
            "createSubdevice",
            Function::new(ctx.clone(), move |id: String| -> rquickjs::Result<()> {
                let mut g = st.borrow_mut();
                let placement = g
                    .subdevice_placements
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| g.placement.clone());
                g.subdevices.entry(id.clone()).or_insert_with(|| SubdeviceInfo {
                    id: id.clone(),
                    name: id,
                    size: [1, 1],
                    led_names: Vec::new(),
                    led_positions: Vec::new(),
                    placement,
                    channel_name: None,
                });
                Ok(())
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "removeSubdevice",
            Function::new(ctx.clone(), move |id: String| -> rquickjs::Result<()> {
                st.borrow_mut().subdevices.remove(&id);
                Ok(())
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "setSubdeviceName",
            Function::new(
                ctx.clone(),
                move |id: String, name: String| -> rquickjs::Result<()> {
                    if let Some(sub) = st.borrow_mut().subdevices.get_mut(&id) {
                        sub.name = name;
                    }
                    Ok(())
                },
            )?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "setSubdeviceSize",
            Function::new(
                ctx.clone(),
                move |id: String, w: u32, h: u32| -> rquickjs::Result<()> {
                    if let Some(sub) = st.borrow_mut().subdevices.get_mut(&id) {
                        sub.size = [w.max(1), h.max(1)];
                    }
                    Ok(())
                },
            )?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "setSubdeviceLeds",
            Function::new(
                ctx.clone(),
                move |id: String, names: Value<'_>, positions: Value<'_>| -> rquickjs::Result<()> {
                    let mut led_names = Vec::new();
                    if let Some(arr) = names.as_array() {
                        for item in arr.iter::<Value>().flatten() {
                            if let Some(s) = item.as_string() {
                                if let Ok(st) = s.to_string() {
                                    led_names.push(st);
                                }
                            }
                        }
                    }
                    let mut led_positions = Vec::new();
                    if let Some(arr) = positions.as_array() {
                        for item in arr.iter::<Value>().flatten() {
                            if let Some(pt) = item.as_array() {
                                if let (Ok(x), Ok(y)) = (pt.get::<f64>(0), pt.get::<f64>(1)) {
                                    led_positions.push([x as f32, y as f32]);
                                }
                            }
                        }
                    }
                    if let Some(sub) = st.borrow_mut().subdevices.get_mut(&id) {
                        sub.led_names = led_names;
                        sub.led_positions = led_positions;
                    }
                    Ok(())
                },
            )?,
        )?;
    }
    dev.set(
        "setSubdeviceImageUrl",
        Function::new(ctx.clone(), |_id: String, _url: String| -> rquickjs::Result<()> { Ok(()) })?,
    )?;

    // Dynamic layout & metadata
    {
        let st = Rc::clone(&state);
        dev.set(
            "setName",
            Function::new(ctx.clone(), move |name: String| -> rquickjs::Result<()> {
                st.borrow_mut().device_name = name;
                Ok(())
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "setSize",
            Function::new(ctx.clone(), move |sz: Value<'_>| -> rquickjs::Result<()> {
                if let Some(arr) = sz.as_array() {
                    if let (Ok(w), Ok(h)) = (arr.get::<f64>(0), arr.get::<f64>(1)) {
                        st.borrow_mut().device_size = [w.max(1.0) as u32, h.max(1.0) as u32];
                    }
                }
                Ok(())
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "setControllableLeds",
            Function::new(
                ctx.clone(),
                move |names: Value<'_>, positions: Value<'_>| -> rquickjs::Result<()> {
                    let mut led_names = Vec::new();
                    if let Some(arr) = names.as_array() {
                        for item in arr.iter::<Value>().flatten() {
                            if let Some(s) = item.as_string() {
                                if let Ok(st) = s.to_string() {
                                    led_names.push(st);
                                }
                            }
                        }
                    }
                    let mut led_positions = Vec::new();
                    if let Some(arr) = positions.as_array() {
                        for item in arr.iter::<Value>().flatten() {
                            if let Some(pt) = item.as_array() {
                                if let (Ok(x), Ok(y)) = (pt.get::<f64>(0), pt.get::<f64>(1)) {
                                    led_positions.push([x as f32, y as f32]);
                                }
                            }
                        }
                    }
                    let mut g = st.borrow_mut();
                    g.led_names = led_names;
                    g.led_positions = led_positions;
                    Ok(())
                },
            )?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "getLedCount",
            Function::new(ctx.clone(), move || -> rquickjs::Result<u32> {
                Ok(st.borrow().led_positions.len() as u32)
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "setFrameRateTarget",
            Function::new(ctx.clone(), move |fps: u32| -> rquickjs::Result<()> {
                st.borrow_mut().frame_rate_target = Some(fps.clamp(1, 120));
                Ok(())
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "addProperty",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, def: Value<'js>| -> rquickjs::Result<()> {
                if let Some(json) = ctx.json_stringify(def)? {
                    if let Ok(raw) = json.to_string() {
                        if let Ok(obj) = serde_json::from_str::<serde_json::Value>(&raw) {
                            if let Some(prop) = obj.get("property").and_then(|v| v.as_str()) {
                                let mut g = st.borrow_mut();
                                if !g.parameters.iter().any(|p| p.property == prop) {
                                    let default = obj.get("default").and_then(|v| {
                                        if let Some(b) = v.as_bool() {
                                            Some(ParamValue::Bool(b))
                                        } else if let Some(n) = v.as_f64() {
                                            Some(ParamValue::Number(n))
                                        } else {
                                            v.as_str().map(|s| ParamValue::String(s.to_string()))
                                        }
                                    });
                                    if let Some(ref d) = default {
                                        g.parameter_values.entry(prop.to_string()).or_insert_with(|| d.clone());
                                    }
                                    g.parameters.push(ControllableParameter {
                                        property: prop.to_string(),
                                        group: obj.get("group").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                        label: obj.get("label").and_then(|v| v.as_str()).unwrap_or(prop).to_string(),
                                        description: obj.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                        param_type: obj.get("type").and_then(|v| v.as_str()).unwrap_or("textfield").to_string(),
                                        min: obj.get("min").and_then(|v| v.as_f64()),
                                        max: obj.get("max").and_then(|v| v.as_f64()),
                                        values: obj
                                            .get("values")
                                            .and_then(|v| v.as_array())
                                            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                                            .unwrap_or_default(),
                                        default,
                                    });
                                }
                            }
                        }
                    }
                }
                Ok(())
            })?,
        )?;
    }
    {
        let st = Rc::clone(&state);
        dev.set(
            "removeProperty",
            Function::new(ctx.clone(), move |prop: String| -> rquickjs::Result<()> {
                st.borrow_mut().parameters.retain(|p| p.property != prop);
                Ok(())
            })?,
        )?;
    }

    // Safe compatibility stubs for Change 2 (Fan Control & Temperature Sensors) + misc UX hooks
    dev.set("setImageFromUrl", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("addFeature", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("notify", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("lcdControlAllowed", Function::new(ctx.clone(), || -> rquickjs::Result<bool> { Ok(false) })?)?;
    dev.set("fanControlDisabled", Function::new(ctx.clone(), || -> rquickjs::Result<bool> { Ok(true) })?)?;
    dev.set("createFanControl", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("removeFanControl", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("getFanlevel", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<f64> { Ok(50.0) })?)?;
    dev.set("getNormalizedFanlevel", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<f64> { Ok(0.5) })?)?;
    dev.set("setRPM", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("createTemperatureSensor", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("removeTemperatureSensor", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;
    dev.set("SetTemperature", Function::new(ctx.clone(), |_a: rquickjs::function::Rest<Value<'js>>| -> rquickjs::Result<()> { Ok(()) })?)?;

    ctx.globals().set("device", dev)?;

    // Attach JS wrapper for device.channel(name) so both LedCount()/ledCount and getColors() match SignalRGB.
    let _: Value = ctx.eval(
        r#"
        device.channel = function(name) {
            return {
                name: name,
                overrideColors: false,
                get ledCount() { return device.__channelLedCount(name); },
                LedCount: function() { return device.__channelLedCount(name); },
                SetLedLimit: function(limit) { device.SetLedLimit(limit); },
                shouldPulseColors: function() { return false; },
                getColors: function(mode, order) { return device.__channelGetColors(name, mode, order); },
                getComponentNames: function() { return device.__channelComponentNames(name); },
                getComponentColors: function(comp, mode, order) { return device.__channelComponentColors(name, comp, mode, order); }
            };
        };
        "#,
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::parse_plugin_metadata;
    use crate::hid::{HidEndpointInfo, MockHidConnection};
    use std::path::Path;

    fn mock_ep() -> HidEndpointInfo {
        HidEndpointInfo {
            path: "mock://0".into(),
            vendor_id: 0x1234,
            product_id: 0x0001,
            interface: 0,
            usage: 0,
            usage_page: 0xff00,
            collection: 0,
            serial_number: None,
            product_string: Some("Mock".into()),
            manufacturer_string: None,
        }
    }

    #[test]
    fn direct_hid_plugin_renders_canvas_forced_and_shutdown() {
        let src = r##"
            export function Name() { return "Direct Mock"; }
            export function VendorId() { return 0x1234; }
            export function ProductId() { return 0x0001; }
            export function Size() { return [1, 1]; }
            export function ControllableParameters() {
                return [
                    {"property":"LightingMode","type":"combobox","values":["Canvas","Forced"],"default":"Canvas"},
                    {"property":"forcedColor","type":"color","default":"#00ff00"},
                    {"property":"shutdownColor","type":"color","default":"#112233"}
                ];
            }
            export function Initialize() { device.log("init-ok"); }
            export function Render() {
                const c = LightingMode === "Forced" ? [0, 255, 0] : device.color(0, 0);
                device.send_report([0x07, c[0], c[1], c[2]], 4);
            }
            export function Shutdown(suspending) {
                const c = suspending ? [0, 0, 0] : [0x11, 0x22, 0x33];
                device.send_report([0x07, c[0], c[1], c[2]], 4);
            }
        "##;
        let meta = parse_plugin_metadata(Path::new("direct.js"), src).unwrap();
        let conn = MockHidConnection::new(mock_ep());
        let traffic = conn.traffic_handle();
        let mut session = PluginSession::new(
            meta,
            Box::new(conn),
            BTreeMap::new(),
            LayoutPlacement::default(),
            BTreeMap::new(),
            BTreeMap::new(),
            Arc::new(BTreeMap::new()),
        )
        .unwrap();

        session.initialize(&BTreeMap::new()).unwrap();

        let mut frame = CanvasFrame::new(320, 200);
        frame.fill(Rgb::new(200, 100, 50));
        session.render(Arc::new(frame.clone()), 1.0).unwrap();

        session
            .set_parameter("LightingMode", ParamValue::String("Forced".into()))
            .unwrap();
        session.render(Arc::new(frame), 1.0).unwrap();

        session.shutdown(true).unwrap();
        session.shutdown(false).unwrap();

        let reports = &traffic.lock().unwrap().feature_reports;
        assert_eq!(reports[0], vec![0x07, 200, 100, 50]);
        assert_eq!(reports[1], vec![0x07, 0, 255, 0]);
        assert_eq!(reports[2], vec![0x07, 0, 0, 0]);
        assert_eq!(reports[3], vec![0x07, 0x11, 0x22, 0x33]);
    }

    #[test]
    fn channel_controller_samples_components_and_handles_fan_stubs() {
        let src = r#"
            export function Name() { return "Channel Controller"; }
            export function VendorId() { return 0x1234; }
            export function ProductId() { return 0x0002; }
            export function Initialize() {
                device.addChannel("Channel 1", 30);
                device.createFanControl("Fan 1");
                if (!device.fanControlDisabled()) {
                    throw new Error("expected fanControlDisabled() === true in core milestone");
                }
            }
            export function Render() {
                const count = device.channel("Channel 1").LedCount();
                if (count > 0) {
                    const colors = device.channel("Channel 1").getColors("Inline", "GRB");
                    device.write([0xEC, count].concat(colors), 2 + count * 3);
                }
            }
        "#;
        let meta = parse_plugin_metadata(Path::new("ctrl.js"), src).unwrap();
        let mut comps = BTreeMap::new();
        comps.insert(
            "Tiny Strip".into(),
            ComponentDef {
                product_name: "Tiny Strip".into(),
                display_name: "Tiny Strip".into(),
                brand: "RRGB".into(),
                kind: "Strip".into(),
                led_count: 2,
                width: 2,
                height: 1,
                led_mapping: vec![0, 1],
                led_coordinates: vec![[0.0, 0.0], [1.0, 0.0]],
                led_names: vec!["L1".into(), "L2".into()],
                image_url: None,
            },
        );
        let mut saved_ch = BTreeMap::new();
        saved_ch.insert("Channel 1".into(), vec!["Tiny Strip".into()]);

        let conn = MockHidConnection::new(mock_ep());
        let traffic = conn.traffic_handle();
        let mut session = PluginSession::new(
            meta,
            Box::new(conn),
            BTreeMap::new(),
            LayoutPlacement::default(),
            BTreeMap::new(),
            saved_ch.clone(),
            Arc::new(comps),
        )
        .unwrap();
        session.initialize(&saved_ch).unwrap();

        let mut frame = CanvasFrame::new(320, 200);
        frame.fill(Rgb::new(10, 20, 30));
        session.render(Arc::new(frame), 1.0).unwrap();

        let writes = &traffic.lock().unwrap().writes;
        // GRB ordering: [20, 10, 30] x 2
        assert_eq!(writes[0], vec![0xEC, 2, 20, 10, 30, 20, 10, 30]);
    }

    #[test]
    fn runaway_plugin_loop_is_interrupted_cleanly() {
        let src = r#"
            export function Name() { return "Infinite Loop"; }
            export function VendorId() { return 0x1234; }
            export function ProductId() { return 0x0003; }
            export function Render() { while (true) {} }
        "#;
        let meta = parse_plugin_metadata(Path::new("hang.js"), src).unwrap();
        let conn = MockHidConnection::new(mock_ep());
        let mut session = PluginSession::new(
            meta,
            Box::new(conn),
            BTreeMap::new(),
            LayoutPlacement::default(),
            BTreeMap::new(),
            BTreeMap::new(),
            Arc::new(BTreeMap::new()),
        )
        .unwrap();
        let err = session.render(Arc::new(CanvasFrame::default()), 1.0);
        assert!(err.is_err());
    }
}
