use crate::hid::HidEndpointInfo;
use anyhow::{Result, anyhow};
use rquickjs::{Context, Ctx, Function, Module, Object, Runtime, Value};
use rrgb_core::{
    ComponentDef, ControllableParameter, ParamValue, PluginDiagnostic, PluginLoadStatus,
    PluginTransportKind,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct PluginMeta {
    pub file_path: PathBuf,
    pub source: String,
    pub name: String,
    pub vendor_ids: Vec<u16>,
    pub product_ids: Vec<u16>,
    pub publisher: String,
    pub device_type: String,
    pub transport: PluginTransportKind,
    pub size: [u32; 2],
    pub default_position: [f32; 2],
    pub default_scale: f32,
    pub led_names: Vec<String>,
    pub led_positions: Vec<[f32; 2]>,
    pub subdevice_controller: bool,
    pub conflicting_processes: Vec<String>,
    pub parameters: Vec<ControllableParameter>,
    pub image_url: Option<String>,
    pub has_validate: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    pub hid_plugins: Vec<PluginMeta>,
    pub diagnostics: Vec<PluginDiagnostic>,
    pub components: BTreeMap<String, ComponentDef>,
}

impl PluginRegistry {
    pub fn matching_hid_plugins(&self, vid: u16, pid: u16) -> Vec<&PluginMeta> {
        self.hid_plugins
            .iter()
            .filter(|p| p.vendor_ids.contains(&vid) && p.product_ids.contains(&pid))
            .collect()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) fn install_probe_globals(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
    // Minimal harmless stubs for top-level module evaluation during metadata scanning.
    let stub_script = r#"
        globalThis.device = globalThis.device || new Proxy({}, {
            get(_t, prop) {
                if (prop === 'fanControlDisabled') return () => true;
                if (prop === 'channel') return () => ({
                    LedCount: () => 0,
                    ledCount: 0,
                    shouldPulseColors: () => false,
                    getColors: () => []
                });
                return () => 0;
            }
        });
        globalThis.bus = globalThis.bus || new Proxy({}, { get() { return () => 0; } });
        globalThis.serial = globalThis.serial || new Proxy({}, { get() { return () => 0; } });
        globalThis.controller = globalThis.controller || new Proxy({}, { get() { return () => 0; } });
        globalThis.service = globalThis.service || new Proxy({}, { get() { return () => 0; } });
        globalThis.Service = globalThis.Service || globalThis.service;
    "#;
    let _: Value = ctx.eval(stub_script)?;
    Ok(())
}

/// Scan plugin and component directories recursively.
pub fn scan_directories(plugin_dirs: &[PathBuf], component_dirs: &[PathBuf]) -> PluginRegistry {
    let mut reg = PluginRegistry::default();

    for dir in component_dirs {
        if !dir.is_dir() {
            continue;
        }
        for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_json = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            if !is_json {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(comp) = serde_json::from_str::<ComponentDef>(&raw) {
                    let key = comp.label().to_string();
                    if !key.is_empty() && comp.led_count > 0 {
                        reg.components.insert(key, comp);
                    }
                }
            }
        }
    }

    for dir in plugin_dirs {
        if !dir.is_dir() {
            continue;
        }
        for entry in WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_js = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("js"));
            if !is_js {
                continue;
            }
            match load_plugin_metadata(path) {
                Ok(meta) => {
                    let transport = meta.transport.clone();
                    let name = Some(meta.name.clone());
                    if transport == PluginTransportKind::Hid {
                        reg.diagnostics.push(PluginDiagnostic {
                            file_path: path.to_path_buf(),
                            name,
                            transport,
                            status: PluginLoadStatus::Loaded,
                        });
                        reg.hid_plugins.push(meta);
                    } else {
                        let reason = format!(
                            "{:?} plugins are deferred to Change 3 (core milestone supports USB HID)",
                            transport
                        );
                        reg.diagnostics.push(PluginDiagnostic {
                            file_path: path.to_path_buf(),
                            name,
                            transport,
                            status: PluginLoadStatus::Deferred(reason),
                        });
                    }
                }
                Err(err) => {
                    reg.diagnostics.push(PluginDiagnostic {
                        file_path: path.to_path_buf(),
                        name: None,
                        transport: PluginTransportKind::Unknown("unparsed".into()),
                        status: PluginLoadStatus::Error(err.to_string()),
                    });
                }
            }
        }
    }

    reg.hid_plugins
        .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    reg
}

pub fn load_plugin_metadata(path: &Path) -> Result<PluginMeta> {
    let source = fs::read_to_string(path)?;
    parse_plugin_metadata(path, &source)
}

pub fn parse_plugin_metadata(path: &Path, source: &str) -> Result<PluginMeta> {
    let rt = Runtime::new()?;
    crate::builtin_modules::attach_signalrgb_loader(&rt);
    let deadline = Arc::new(AtomicU64::new(now_ms() + 1500));
    let dl_clone = Arc::clone(&deadline);
    rt.set_interrupt_handler(Some(Box::new(move || now_ms() > dl_clone.load(Ordering::Relaxed))));

    let ctx = Context::full(&rt)?;
    ctx.with(|ctx| -> Result<PluginMeta> {
        install_probe_globals(&ctx)?;
        let module_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("plugin.js");
        let (module, _promise) = Module::declare(ctx.clone(), module_name, source)
            .map_err(|e| anyhow!("module parse error: {e}"))?
            .eval()
            .map_err(|e| anyhow!("module eval error: {e}"))?;

        let name = call_string(&module, "Name")?.unwrap_or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Unnamed Plugin")
                .to_string()
        });
        let raw_type = call_string(&module, "Type")?;
        let transport = PluginTransportKind::from_plugin_type(raw_type.as_deref());
        let vendor_ids = call_u16_list(&module, "VendorId")?;
        let product_ids = call_u16_list(&module, "ProductId")?;
        let publisher = call_string(&module, "Publisher")?.unwrap_or_default();
        let device_type = call_string(&module, "DeviceType")?.unwrap_or_else(|| "device".into());
        let size = call_u32_pair(&module, "Size")?.unwrap_or([1, 1]);
        let default_position = call_f32_pair(&module, "DefaultPosition")?.unwrap_or([160.0, 100.0]);
        let default_scale = call_f32(&module, "DefaultScale")?.unwrap_or(6.0);
        let led_names = call_string_list(&module, "LedNames")?.unwrap_or_default();
        let led_positions = call_point_list(&module, "LedPositions")?.unwrap_or_default();
        let subdevice_controller = call_bool(&module, "SubdeviceController")?.unwrap_or(false);
        let conflicting_processes =
            call_string_list(&module, "ConflictingProcesses")?.unwrap_or_default();
        let parameters = call_parameters(&ctx, &module)?;
        let image_url = call_string(&module, "ImageUrl")?;
        let has_validate = module.get::<_, Function>("Validate").is_ok();

        Ok(PluginMeta {
            file_path: path.to_path_buf(),
            source: source.to_string(),
            name,
            vendor_ids,
            product_ids,
            publisher,
            device_type,
            transport,
            size,
            default_position,
            default_scale,
            led_names,
            led_positions,
            subdevice_controller,
            conflicting_processes,
            parameters,
            image_url,
            has_validate,
        })
    })
}

/// Evaluate a plugin's exported `Validate(endpoint)` function against an attached HID endpoint.
pub fn validate_endpoint(meta: &PluginMeta, endpoint: &HidEndpointInfo) -> bool {
    if !meta.has_validate {
        return true;
    }
    let Ok(rt) = Runtime::new() else {
        return false;
    };
    crate::builtin_modules::attach_signalrgb_loader(&rt);
    let deadline = Arc::new(AtomicU64::new(now_ms() + 500));
    let dl_clone = Arc::clone(&deadline);
    rt.set_interrupt_handler(Some(Box::new(move || now_ms() > dl_clone.load(Ordering::Relaxed))));

    let Ok(ctx) = Context::full(&rt) else {
        return false;
    };
    ctx.with(|ctx| {
        let _ = install_probe_globals(&ctx);
        let Ok(decl) = Module::declare(ctx.clone(), "validate.js", meta.source.as_str()) else {
            return false;
        };
        let Ok((module, _)) = decl.eval() else {
            return false;
        };
        let Ok(validate_fn) = module.get::<_, Function>("Validate") else {
            return true;
        };
        let Ok(ep_obj) = Object::new(ctx.clone()) else {
            return false;
        };
        let _ = ep_obj.set("interface", endpoint.interface);
        let _ = ep_obj.set("usage", endpoint.usage as i32);
        let _ = ep_obj.set("usage_page", endpoint.usage_page as i32);
        let _ = ep_obj.set("collection", endpoint.collection);
        let _ = ep_obj.set("vendor_id", endpoint.vendor_id as i32);
        let _ = ep_obj.set("product_id", endpoint.product_id as i32);

        match validate_fn.call::<_, Value>((ep_obj,)) {
            Ok(v) => value_is_truthy(&v),
            Err(_) => false,
        }
    })
}

fn value_is_truthy(v: &Value<'_>) -> bool {
    if let Some(b) = v.as_bool() {
        b
    } else if let Some(n) = v.as_number() {
        n != 0.0 && !n.is_nan()
    } else if let Some(s) = v.as_string() {
        s.to_string().map(|st| !st.is_empty()).unwrap_or(false)
    } else {
        !v.is_null() && !v.is_undefined()
    }
}

fn call_export<'js>(
    module: &Module<'js, rquickjs::module::Evaluated>,
    name: &str,
) -> Option<Value<'js>> {
    let f: Function<'js> = module.get(name).ok()?;
    f.call(()).ok()
}

fn call_string(
    module: &Module<'_, rquickjs::module::Evaluated>,
    name: &str,
) -> Result<Option<String>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    if let Some(s) = v.as_string() {
        Ok(Some(s.to_string()?))
    } else {
        Ok(None)
    }
}

fn call_bool(module: &Module<'_, rquickjs::module::Evaluated>, name: &str) -> Result<Option<bool>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    Ok(Some(value_is_truthy(&v)))
}

fn call_f32(module: &Module<'_, rquickjs::module::Evaluated>, name: &str) -> Result<Option<f32>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    Ok(v.as_number().map(|n| n as f32))
}

fn call_u16_list(module: &Module<'_, rquickjs::module::Evaluated>, name: &str) -> Result<Vec<u16>> {
    let Some(v) = call_export(module, name) else {
        return Ok(Vec::new());
    };
    if let Some(n) = v.as_number() {
        return Ok(vec![n as u16]);
    }
    if let Some(arr) = v.as_array() {
        let mut out = Vec::new();
        for item in arr.iter::<Value>() {
            if let Ok(val) = item {
                if let Some(n) = val.as_number() {
                    out.push(n as u16);
                }
            }
        }
        return Ok(out);
    }
    Ok(Vec::new())
}

fn call_u32_pair(
    module: &Module<'_, rquickjs::module::Evaluated>,
    name: &str,
) -> Result<Option<[u32; 2]>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    if let Some(arr) = v.as_array() {
        let a = arr.get::<f64>(0).ok().map(|n| n.max(1.0) as u32);
        let b = arr.get::<f64>(1).ok().map(|n| n.max(1.0) as u32);
        if let (Some(w), Some(h)) = (a, b) {
            return Ok(Some([w, h]));
        }
    }
    Ok(None)
}

fn call_f32_pair(
    module: &Module<'_, rquickjs::module::Evaluated>,
    name: &str,
) -> Result<Option<[f32; 2]>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    if let Some(arr) = v.as_array() {
        let a = arr.get::<f64>(0).ok().map(|n| n as f32);
        let b = arr.get::<f64>(1).ok().map(|n| n as f32);
        if let (Some(x), Some(y)) = (a, b) {
            return Ok(Some([x, y]));
        }
    }
    Ok(None)
}

fn call_string_list(
    module: &Module<'_, rquickjs::module::Evaluated>,
    name: &str,
) -> Result<Option<Vec<String>>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    if let Some(arr) = v.as_array() {
        let mut out = Vec::new();
        for item in arr.iter::<Value>() {
            if let Ok(val) = item {
                if let Some(s) = val.as_string() {
                    if let Ok(st) = s.to_string() {
                        out.push(st);
                    }
                }
            }
        }
        return Ok(Some(out));
    }
    Ok(None)
}

fn call_point_list(
    module: &Module<'_, rquickjs::module::Evaluated>,
    name: &str,
) -> Result<Option<Vec<[f32; 2]>>> {
    let Some(v) = call_export(module, name) else {
        return Ok(None);
    };
    if let Some(arr) = v.as_array() {
        let mut out = Vec::new();
        for item in arr.iter::<Value>() {
            if let Ok(val) = item {
                if let Some(pt) = val.as_array() {
                    if let (Ok(x), Ok(y)) = (pt.get::<f64>(0), pt.get::<f64>(1)) {
                        out.push([x as f32, y as f32]);
                    }
                }
            }
        }
        return Ok(Some(out));
    }
    Ok(None)
}

fn call_parameters<'js>(
    ctx: &Ctx<'js>,
    module: &Module<'js, rquickjs::module::Evaluated>,
) -> Result<Vec<ControllableParameter>> {
    let Some(v) = call_export(module, "ControllableParameters") else {
        return Ok(Vec::new());
    };
    let Some(json_str) = ctx.json_stringify(v)? else {
        return Ok(Vec::new());
    };
    let raw = json_str.to_string()?;
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(property) = obj.get("property").and_then(|v| v.as_str()) else {
            continue;
        };
        let parse_num = |k: &str| -> Option<f64> {
            obj.get(k).and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
            })
        };
        let values = obj
            .get("values")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let default = obj.get("default").and_then(|v| {
            if let Some(b) = v.as_bool() {
                Some(ParamValue::Bool(b))
            } else if let Some(n) = v.as_f64() {
                Some(ParamValue::Number(n))
            } else {
                v.as_str().map(|s| ParamValue::String(s.to_string()))
            }
        });
        out.push(ControllableParameter {
            property: property.to_string(),
            group: obj
                .get("group")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            label: obj
                .get("label")
                .and_then(|v| v.as_str())
                .unwrap_or(property)
                .to_string(),
            description: obj
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            param_type: obj
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("textfield")
                .to_string(),
            min: parse_num("min"),
            max: parse_num("max"),
            values,
            default,
        });
    }
    Ok(out)
}

pub(crate) fn sleep_ms_bounded(ms: u64) {
    let clamped = ms.min(500);
    if clamped > 0 {
        std::thread::sleep(Duration::from_millis(clamped));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hid_and_deferred_plugins_and_validates_endpoints() {
        let hid_src = r##"
            export function Name() { return "Sample KB"; }
            export function VendorId() { return 0x1234; }
            export function ProductId() { return [0x5678, 0x5679]; }
            export function DeviceType() { return "keyboard"; }
            export function Size() { return [4, 1]; }
            export function LedNames() { return ["K1", "K2"]; }
            export function LedPositions() { return [[0, 0], [1, 0]]; }
            export function ControllableParameters() {
                return [
                    {"property":"LightingMode","type":"combobox","values":["Canvas","Forced"],"default":"Canvas"},
                    {"property":"forcedColor","type":"color","default":"#009bde"}
                ];
            }
            export function Validate(endpoint) {
                return endpoint.interface === 0 && endpoint.usage_page === 0xFF00;
            }
        "##;
        let meta = parse_plugin_metadata(Path::new("sample_kb.js"), hid_src).unwrap();
        assert_eq!(meta.name, "Sample KB");
        assert_eq!(meta.vendor_ids, vec![0x1234]);
        assert_eq!(meta.product_ids, vec![0x5678, 0x5679]);
        assert_eq!(meta.transport, PluginTransportKind::Hid);
        assert_eq!(meta.parameters.len(), 2);

        let ep_ok = HidEndpointInfo {
            path: "mock".into(),
            vendor_id: 0x1234,
            product_id: 0x5678,
            interface: 0,
            usage: 0,
            usage_page: 0xff00,
            collection: 0,
            serial_number: None,
            product_string: None,
            manufacturer_string: None,
        };
        assert!(validate_endpoint(&meta, &ep_ok));
        let mut ep_bad = ep_ok.clone();
        ep_bad.interface = 1;
        assert!(!validate_endpoint(&meta, &ep_bad));

        let smbus_src = r#"
            export function Name() { return "Sample RAM"; }
            export function Type() { return "SMBUS"; }
        "#;
        let smbus_meta = parse_plugin_metadata(Path::new("ram.js"), smbus_src).unwrap();
        assert_eq!(smbus_meta.transport, PluginTransportKind::Smbus);
    }

    #[test]
    fn scans_sample_directory_and_components() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let samples = manifest_dir.join("..").join("..").join("plugins").join("samples");
        let comps = samples.join("components");
        let reg = scan_directories(&[samples], &[comps]);
        assert!(reg.hid_plugins.len() >= 2);
        assert!(reg.components.contains_key("Sample 16 LED Fan"));
    }
}
