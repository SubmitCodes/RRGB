// MIT License - Sample SignalRGB-compatible HID peripheral plugin for RRGB tests.
export function Name() { return "RRGB Sample HID Keyboard"; }
export function VendorId() { return 0x1209; }
export function ProductId() { return 0xAA01; }
export function Publisher() { return "RRGB"; }
export function DeviceType() { return "keyboard"; }
export function Size() { return [6, 2]; }
export function DefaultPosition() { return [160, 120]; }
export function DefaultScale() { return 8.0; }
export function ConflictingProcesses() { return []; }

export function ControllableParameters() {
    return [
        { "property": "shutdownColor", "group": "lighting", "label": "Shutdown Color", "type": "color", "default": "#000000" },
        { "property": "LightingMode", "group": "lighting", "label": "Lighting Mode", "type": "combobox", "values": ["Canvas", "Forced"], "default": "Canvas" },
        { "property": "forcedColor", "group": "lighting", "label": "Forced Color", "type": "color", "default": "#009bde" }
    ];
}

const vLedNames = ["Esc", "F1", "F2", "F3", "F4", "F5", "A", "S", "D", "F", "G", "H"];
const vLedPositions = [
    [0, 0], [1, 0], [2, 0], [3, 0], [4, 0], [5, 0],
    [0, 1], [1, 1], [2, 1], [3, 1], [4, 1], [5, 1]
];

export function LedNames() { return vLedNames; }
export function LedPositions() { return vLedPositions; }

export function Initialize() {
    device.log("Sample HID Keyboard initialized");
}

export function Render() {
    const packet = [0x01];
    for (let i = 0; i < vLedPositions.length; i++) {
        const pos = vLedPositions[i];
        const c = LightingMode === "Forced" ? hexToRgb(forcedColor) : device.color(pos[0], pos[1]);
        packet.push(c[0], c[1], c[2]);
    }
    device.write(packet, 65);
}

export function Shutdown(SystemSuspending) {
    const c = SystemSuspending ? [0, 0, 0] : hexToRgb(shutdownColor);
    const packet = [0x01];
    for (let i = 0; i < vLedPositions.length; i++) {
        packet.push(c[0], c[1], c[2]);
    }
    device.write(packet, 65);
}

export function Validate(endpoint) {
    return endpoint.interface === 0 && endpoint.usage_page === 0xFF00;
}

function hexToRgb(hex) {
    const m = /^#?([a-f\d]{2})([a-f\d]{2})([a-f\d]{2})$/i.exec(hex || "#000000");
    if (!m) return [0, 0, 0];
    return [parseInt(m[1], 16), parseInt(m[2], 16), parseInt(m[3], 16)];
}
