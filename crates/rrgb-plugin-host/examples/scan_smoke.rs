use rrgb_core::{CanvasFrame, LayoutPlacement};
use rrgb_plugin_host::discovery::load_plugin_metadata;
use rrgb_plugin_host::{HidEndpointInfo, MockHidConnection, PluginSession, scan_directories};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: scan_smoke <plugins_dir> [components_dir] | --test-plugin <plugin.js>");
        std::process::exit(1);
    }
    if args[0] == "--test-plugin" {
        for p in &args[1..] {
            let meta = match load_plugin_metadata(Path::new(p)) {
                Ok(m) => m,
                Err(e) => {
                    println!("LOAD ERR {p}: {e}");
                    continue;
                }
            };
            let ep = HidEndpointInfo {
                path: "mock://test".into(),
                vendor_id: meta.vendor_ids.first().copied().unwrap_or(0),
                product_id: meta.product_ids.first().copied().unwrap_or(0),
                interface: 0,
                usage: 0,
                usage_page: 0xff00,
                collection: 0,
                serial_number: None,
                product_string: Some(meta.name.clone()),
                manufacturer_string: None,
            };
            let conn = MockHidConnection::new(ep);
            let mut session = match PluginSession::new(
                meta.clone(),
                Box::new(conn),
                BTreeMap::new(),
                LayoutPlacement::default(),
                BTreeMap::new(),
                BTreeMap::new(),
                Arc::new(BTreeMap::new()),
            ) {
                Ok(s) => s,
                Err(e) => {
                    println!("NEW ERR {}: {e}", meta.name);
                    continue;
                }
            };
            match session.initialize(&BTreeMap::new()) {
                Ok(()) => println!("INIT OK: {}", meta.name),
                Err(e) => println!("INIT ERR {}: {e}", meta.name),
            }
            match session.render(Arc::new(CanvasFrame::default()), 1.0) {
                Ok(()) => println!("RENDER OK: {}", meta.name),
                Err(e) => println!("RENDER ERR {}: {e}", meta.name),
            }
        }
        return;
    }
    let plugin_dirs = vec![PathBuf::from(&args[0])];
    let comp_dirs = args.get(1).map(|p| vec![PathBuf::from(p)]).unwrap_or_default();
    let reg = scan_directories(&plugin_dirs, &comp_dirs);
    let loaded = reg.hid_plugins.len();
    let deferred = reg
        .diagnostics
        .iter()
        .filter(|d| matches!(d.status, rrgb_core::PluginLoadStatus::Deferred(_)))
        .count();
    let failed = reg
        .diagnostics
        .iter()
        .filter(|d| matches!(d.status, rrgb_core::PluginLoadStatus::Error(_)))
        .count();
    println!(
        "Scanned {} total plugins: {} HID loaded, {} deferred, {} errors | {} components",
        reg.diagnostics.len(),
        loaded,
        deferred,
        failed,
        reg.components.len()
    );
    for d in reg
        .diagnostics
        .iter()
        .filter(|d| matches!(d.status, rrgb_core::PluginLoadStatus::Error(_)))
        .take(10)
    {
        println!("  ERR {:?}: {:?}", d.file_path.file_name(), d.status);
    }
}
