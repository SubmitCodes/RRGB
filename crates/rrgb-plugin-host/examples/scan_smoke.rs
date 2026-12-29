use rrgb_plugin_host::scan_directories;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: scan_smoke <plugins_dir> [components_dir]");
        std::process::exit(1);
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
