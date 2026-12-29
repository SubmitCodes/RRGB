// MIT License - Sample SignalRGB-compatible multi-channel ARGB + fan controller plugin for RRGB tests.
export function Name() { return "RRGB Sample ARGB Hub"; }
export function VendorId() { return 0x1209; }
export function ProductId() { return 0xAA02; }
export function Publisher() { return "RRGB"; }
export function DeviceType() { return "lightingcontroller"; }
export function SubdeviceController() { return true; }
export function Size() { return [4, 4]; }
export function DefaultPosition() { return [100, 80]; }
export function DefaultScale() { return 6.0; }

export function ControllableParameters() {
    return [
        { "property": "LightingMode", "group": "lighting", "label": "Lighting Mode", "type": "combobox", "values": ["Canvas", "Forced"], "default": "Canvas" },
        { "property": "forcedColor", "group": "lighting", "label": "Forced Color", "type": "color", "default": "#ff4400" },
        { "property": "colorOrder", "group": "lighting", "label": "Channel 1 Order", "type": "combobox", "values": ["GRB", "RGB", "BGR"], "default": "GRB" }
    ];
}

export function Initialize() {
    device.addChannel("Channel 1", 60);
    device.addChannel("Channel 2", 60);
    device.SetLedLimit(120);
    device.createFanControl("Fan 1");
}

export function Render() {
    const ch1 = device.channel("Channel 1");
    const count = ch1.LedCount();
    if (count > 0) {
        const data = LightingMode === "Forced"
            ? device.createColorArray(forcedColor, count, "Inline", colorOrder)
            : ch1.getColors("Inline", colorOrder);
        device.write([0xEC, 0x00, count].concat(data), 65);
    }
}

export function Shutdown(_suspending) {
    device.write([0xEC, 0xFF, 0x00], 65);
}

export function Validate(endpoint) {
    return endpoint.interface === -1 || endpoint.interface === 0;
}
