use rquickjs::loader::{Loader, Resolver};
use rquickjs::{Ctx, Error, Module, Runtime};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::ptr;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};

fn read_bios_reg_string(value_name: &str) -> String {
    let subkey: Vec<u16> = "HARDWARE\\DESCRIPTION\\System\\BIOS\0"
        .encode_utf16()
        .collect();
    let vname: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut hkey = ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return String::new();
        }
        let mut ty: u32 = 0;
        let mut size: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            vname.as_ptr(),
            ptr::null(),
            &mut ty,
            ptr::null_mut(),
            &mut size,
        );
        let mut out = String::new();
        if res == ERROR_SUCCESS && ty == REG_SZ && size >= 2 {
            let mut buf = vec![0u16; (size as usize) / 2];
            if RegQueryValueExW(
                hkey,
                vname.as_ptr(),
                ptr::null(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut size,
            ) == ERROR_SUCCESS
            {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                out = OsString::from_wide(&buf[..len])
                    .to_string_lossy()
                    .into_owned();
            }
        }
        RegCloseKey(hkey);
        out
    }
}

/// Built-in ES module resolver for `@SignalRGB/*` virtual modules.
pub struct SignalRgbResolver;

impl Resolver for SignalRgbResolver {
    fn resolve<'js>(&mut self, _ctx: &Ctx<'js>, _base: &str, name: &str) -> rquickjs::Result<String> {
        if name.starts_with("@SignalRGB/") {
            Ok(name.to_string())
        } else {
            Err(Error::new_resolving(_base, name))
        }
    }
}

/// Built-in ES module loader providing lightweight shims for `@SignalRGB/*` imports.
pub struct SignalRgbLoader;

impl Loader for SignalRgbLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
    ) -> rquickjs::Result<Module<'js, rquickjs::module::Declared>> {
        let key = name.trim_end_matches(".js");
        let src: String = match key {
            "@SignalRGB/Errors" => r#"
                export class ContextError extends Error {
                    constructor(msg, ctx) {
                        super(msg || "ContextError");
                        this.name = "ContextError";
                        this.context = ctx || {};
                    }
                }
                export const globalContext = {
                    add() {},
                    set() {},
                    get() { return undefined; },
                    clear() {}
                };
                export const Assert = {
                    isTrue(cond, msg) { if (!cond) throw new ContextError(msg || "Assertion failed"); },
                    isFalse(cond, msg) { if (cond) throw new ContextError(msg || "Assertion failed"); },
                    isNotNull(val, msg) { if (val === null || val === undefined) throw new ContextError(msg || "Expected non-null"); },
                    isNumber(val, msg) { if (typeof val !== "number") throw new ContextError(msg || "Expected number"); },
                    isString(val, msg) { if (typeof val !== "string") throw new ContextError(msg || "Expected string"); },
                    isArray(val, msg) { if (!Array.isArray(val)) throw new ContextError(msg || "Expected array"); },
                    equal(a, b, msg) { if (a !== b) throw new ContextError(msg || `Expected ${a} === ${b}`); }
                };
                export default { Assert, ContextError, globalContext };
                "#
            .to_string(),
            "@SignalRGB/systeminfo" => {
                let mfg = serde_json::to_string(&read_bios_reg_string("BaseBoardManufacturer"))
                    .unwrap_or_else(|_| "\"\"".into());
                let prod = serde_json::to_string(&read_bios_reg_string("BaseBoardProduct"))
                    .unwrap_or_else(|_| "\"\"".into());
                let ver = serde_json::to_string(&read_bios_reg_string("BaseBoardVersion"))
                    .unwrap_or_else(|_| "\"\"".into());
                format!(
                    r#"
                    const mbInfo = {{
                        manufacturer: {mfg},
                        model: {prod},
                        product: {prod},
                        version: {ver}
                    }};
                    const systeminfo = {{
                        GetMotherboardInfo() {{ return Object.assign({{}}, mbInfo); }},
                        motherboard() {{ return Object.assign({{}}, mbInfo); }},
                        bios() {{ return {{ vendor: {mfg}, version: {ver} }}; }},
                        os() {{ return {{ name: "Windows", platform: "win32" }}; }},
                        cpu() {{ return {{ vendor: "", model: "" }}; }},
                        gpu() {{ return []; }}
                    }};
                    export default systeminfo;
                    "#
                )
            }
            "@SignalRGB/lcd" => r#"
                const LCD = {
                    createCanvas() { return null; },
                    render() { return []; },
                    isEnabled() { return false; },
                    getFrame() { return []; }
                };
                export default LCD;
                "#
            .to_string(),
            "@SignalRGB/permissions" => r#"
                const permissions = {
                    request() { return false; },
                    has() { return false; }
                };
                export default permissions;
                "#
            .to_string(),
            "@SignalRGB/serial" => r#"
                const serial = {
                    connect() { return false; },
                    disconnect() {},
                    write() { return 0; },
                    read() { return []; },
                    isConnected() { return false; }
                };
                export default serial;
                "#
            .to_string(),
            "@SignalRGB/DeviceDiscovery" => r#"
                const DeviceDiscovery = {
                    register() {},
                    broadcast() {},
                    list() { return []; }
                };
                export default DeviceDiscovery;
                "#
            .to_string(),
            _ => {
                return Err(Error::new_loading(name));
            }
        };
        Module::declare(ctx.clone(), name, src)
    }
}

pub fn attach_signalrgb_loader(rt: &Runtime) {
    rt.set_loader(SignalRgbResolver, SignalRgbLoader);
}
