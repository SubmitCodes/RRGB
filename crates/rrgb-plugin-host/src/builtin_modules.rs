use rquickjs::loader::{Loader, Resolver};
use rquickjs::{Ctx, Error, Module, Runtime};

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
        let src = match key {
            "@SignalRGB/Errors" => {
                r#"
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
            }
            "@SignalRGB/systeminfo" => {
                r#"
                const systeminfo = {
                    motherboard() { return { manufacturer: "", product: "", model: "", version: "" }; },
                    bios() { return { vendor: "", version: "" }; },
                    os() { return { name: "Windows", platform: "win32" }; },
                    cpu() { return { vendor: "", model: "" }; },
                    gpu() { return []; }
                };
                export default systeminfo;
                "#
            }
            "@SignalRGB/lcd" => {
                r#"
                const LCD = {
                    createCanvas() { return null; },
                    render() { return []; },
                    isEnabled() { return false; },
                    getFrame() { return []; }
                };
                export default LCD;
                "#
            }
            "@SignalRGB/permissions" => {
                r#"
                const permissions = {
                    request() { return false; },
                    has() { return false; }
                };
                export default permissions;
                "#
            }
            "@SignalRGB/serial" => {
                r#"
                const serial = {
                    connect() { return false; },
                    disconnect() {},
                    write() { return 0; },
                    read() { return []; },
                    isConnected() { return false; }
                };
                export default serial;
                "#
            }
            "@SignalRGB/DeviceDiscovery" => {
                r#"
                const DeviceDiscovery = {
                    register() {},
                    broadcast() {},
                    list() { return []; }
                };
                export default DeviceDiscovery;
                "#
            }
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
