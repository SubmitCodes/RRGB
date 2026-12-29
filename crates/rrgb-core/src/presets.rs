use crate::model::ComponentDef;
use std::f32::consts::TAU;

fn make_ring_fan(name: &str, led_count: u32) -> ComponentDef {
    let mut coords = Vec::with_capacity(led_count as usize);
    let mut names = Vec::with_capacity(led_count as usize);
    let mut mapping = Vec::with_capacity(led_count as usize);
    let r = 3.5_f32;
    for i in 0..led_count {
        let angle = (i as f32 / led_count as f32) * TAU - std::f32::consts::FRAC_PI_2;
        coords.push([4.0 + r * angle.cos(), 4.0 + r * angle.sin()]);
        names.push(format!("LED {}", i + 1));
        mapping.push(i);
    }
    ComponentDef {
        product_name: name.into(),
        display_name: name.into(),
        brand: "Generic".into(),
        kind: "Fan".into(),
        led_count,
        width: 8,
        height: 8,
        led_mapping: mapping,
        led_coordinates: coords,
        led_names: names,
        image_url: None,
    }
}

fn make_strip(name: &str, led_count: u32) -> ComponentDef {
    let mut coords = Vec::with_capacity(led_count as usize);
    let mut names = Vec::with_capacity(led_count as usize);
    let mut mapping = Vec::with_capacity(led_count as usize);
    for i in 0..led_count {
        coords.push([i as f32, 0.0]);
        names.push(format!("LED {}", i + 1));
        mapping.push(i);
    }
    ComponentDef {
        product_name: name.into(),
        display_name: name.into(),
        brand: "Generic".into(),
        kind: "Strip".into(),
        led_count,
        width: led_count.max(1),
        height: 1,
        led_mapping: mapping,
        led_coordinates: coords,
        led_names: names,
        image_url: None,
    }
}

/// Built-in catalog of LED fans, strips, and AIO pump heads requiring zero external JSON files.
pub fn builtin_component_presets() -> Vec<ComponentDef> {
    vec![
        make_ring_fan("ARGB Fan - 8 LED (Corsair SP/ML)", 8),
        make_ring_fan("ARGB Fan - 12 LED (Corsair HD/LL Inner)", 12),
        make_ring_fan("ARGB Fan - 16 LED (Corsair LL / Generic)", 16),
        make_ring_fan("ARGB Fan - 20 LED (Lian Li / High Density)", 20),
        make_ring_fan("ARGB Fan - 24 LED (Dual Ring)", 24),
        make_ring_fan("ARGB Fan - 34 LED (Corsair QL)", 34),
        make_ring_fan("AIO Pump Head - 16 LED", 16),
        make_ring_fan("AIO Pump Head - 24 LED (Capellix)", 24),
        make_strip("LED Strip - 10 LED", 10),
        make_strip("LED Strip - 15 LED", 15),
        make_strip("LED Strip - 30 LED", 30),
        make_strip("LED Strip - 60 LED", 60),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_presets_have_valid_coordinates() {
        let presets = builtin_component_presets();
        assert!(presets.len() >= 10);
        for p in presets {
            assert_eq!(p.led_coordinates.len(), p.led_count as usize);
            assert_eq!(p.led_names.len(), p.led_count as usize);
        }
    }
}
