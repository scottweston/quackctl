use quackctl::protocol::commands::{LightingArea, LightingTarget, MacroAction, Performance, Rgb};
use quackctl::{Keyboard, MockTransport};

#[test]
fn mock_keyboard_status_and_lighting() {
    let mut kb = Keyboard::new(MockTransport::new());
    let status = kb.status().unwrap();
    assert!(status.features.magnetic);
    assert!(status.lighting.open);
    assert_eq!(status.lighting_areas.len(), 2);
    assert_eq!(status.lighting_areas[0].name, "main");
    assert_eq!(status.lighting_areas[1].name, "decorative1");
    assert_eq!(status.lighting_areas[1].index, 1);

    kb.set_lighting_open(false).unwrap();
    assert!(!kb.lighting(LightingArea::Keyboard).unwrap().open);
    assert!(!kb.lighting(LightingArea::Decorate1).unwrap().open);

    kb.set_brightness(33).unwrap();
    let lighting = kb.lighting(LightingArea::Keyboard).unwrap();
    assert_eq!(lighting.luminance, 33);
    assert!(lighting.open);
    assert_eq!(kb.lighting(LightingArea::Decorate1).unwrap().luminance, 33);

    kb.set_lighting_mode(7).unwrap();
    assert_eq!(kb.lighting(LightingArea::Keyboard).unwrap().mode, 7);
    assert_eq!(kb.lighting(LightingArea::Decorate1).unwrap().mode, 7);

    kb.set_color(Rgb { r: 9, g: 8, b: 7 }).unwrap();
    assert_eq!(kb.palette(LightingArea::Keyboard).unwrap()[0].r, 9);
    assert_eq!(kb.palette(LightingArea::Decorate1).unwrap()[0].r, 9);
}

#[test]
fn lighting_can_target_a_single_area() {
    let mut kb = Keyboard::new(MockTransport::new());
    kb.set_brightness_on(LightingTarget::Area(LightingArea::Decorate1), 12)
        .unwrap();
    assert_eq!(kb.lighting(LightingArea::Keyboard).unwrap().luminance, 50);
    assert_eq!(kb.lighting(LightingArea::Decorate1).unwrap().luminance, 12);

    kb.set_lighting_open_on(LightingTarget::Area(LightingArea::Keyboard), false)
        .unwrap();
    assert!(!kb.lighting(LightingArea::Keyboard).unwrap().open);
    assert!(kb.lighting(LightingArea::Decorate1).unwrap().open);

    let decorative = kb
        .lighting_status(LightingTarget::parse("decorative1").unwrap())
        .unwrap();
    assert_eq!(decorative.len(), 1);
    assert_eq!(decorative[0].label, "Decorative1");
}

#[test]
fn mock_reports_lighting_areas_from_global_query() {
    let mut kb = Keyboard::new(MockTransport::new());
    let areas = kb.lighting_areas().unwrap();
    assert_eq!(areas.len(), 2);
    assert_eq!(areas[0].index, 0);
    assert_eq!(areas[0].rows, 6);
    assert_eq!(areas[1].index, 1);
    assert_eq!(areas[1].cols, 20);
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
