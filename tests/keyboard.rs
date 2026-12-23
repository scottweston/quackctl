use quackctl::protocol::commands::{LightingArea, MacroAction, Performance, Rgb};
use quackctl::{Keyboard, MockTransport};

#[test]
fn mock_keyboard_status_and_lighting() {
    let mut kb = Keyboard::new(MockTransport::new());
    let status = kb.status().unwrap();
    assert!(status.features.magnetic);
    assert!(status.lighting.open);

    kb.set_lighting_open(false).unwrap();
    assert!(!kb.lighting(LightingArea::Keyboard).unwrap().open);

    kb.set_brightness(33).unwrap();
    let lighting = kb.lighting(LightingArea::Keyboard).unwrap();
    assert_eq!(lighting.luminance, 33);
    assert!(lighting.open);

    kb.set_lighting_mode(7).unwrap();
    assert_eq!(kb.lighting(LightingArea::Keyboard).unwrap().mode, 7);

    kb.set_color(Rgb { r: 9, g: 8, b: 7 }).unwrap();
    assert_eq!(kb.palette(LightingArea::Keyboard).unwrap()[0].r, 9);
}

#[test]
fn mock_keymap_macro_and_performance() {
    let mut kb = Keyboard::new(MockTransport::new());
    kb.set_key(0, 1, 0, 0x2C).unwrap();
    assert_eq!(kb.keymap_row(0, 1).unwrap()[0], 0x2C);

    let actions = vec![
        MacroAction {
            press: true,
            delay_ms: 5,
            keycode: 4,
        },
        MacroAction {
            press: false,
            delay_ms: 5,
            keycode: 4,
        },
    ];
    kb.set_macro(1, &actions, 0, 1).unwrap();
    assert_eq!(kb.macro_actions(1).unwrap(), actions);
    assert!(kb.macro_mode(1).unwrap().valid);

    let perf = Performance {
        mode: 1,
        actuation_mm: 1.2,
        ..Performance::default()
    };
    kb.set_performance(1, 2, &perf).unwrap();
    let read = kb.performance(1, 2).unwrap();
    assert_eq!(read.mode, 1);
    assert!((read.actuation_mm - 1.2).abs() < 0.001);
}
