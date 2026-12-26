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

#[test]
fn macro_boundaries_and_preflight() {
    let mut kb = Keyboard::new(MockTransport::new());
    let mut actions = vec![
        MacroAction {
            press: true,
            delay_ms: 4,
            keycode: 5
        };
        257
    ];
    for (i, a) in actions.iter_mut().enumerate() {
        a.delay_ms = i as u16;
    }
    for n in [256, 211, 31, 30, 16, 15, 1, 0] {
        kb.set_macro(0, &actions[..n], 0, 1).unwrap();
        assert_eq!(kb.macro_actions(0).unwrap(), actions[..n]);
    }
    kb.transport_mut().writes.clear();
    assert!(kb.set_macro(0, &actions, 0, 1).is_err());
    actions[16].delay_ms = 32768;
    assert!(kb.set_macro(0, &actions[..17], 0, 1).is_err());
    assert!(kb.transport_mut().writes.is_empty());
}

#[test]
fn short_reads_and_stale_replies() {
    use quackctl::{protocol::*, HidTransport};

    assert!(decode_lighting_base(&Packet::from_bytes(&[5, 1]).unwrap()).is_err());
    assert!(decode_lighting_areas(&Packet::from_bytes(&[2, 8, 0, 1]).unwrap()).is_err());
    let mut mock = MockTransport::new();
    mock.palettes[1][0] = Rgb::default();
    mock.write_report(&encode_lighting_base_get(LightingArea::Keyboard).unwrap())
        .unwrap();
    mock.write_report(&encode_lighting_palette_get(LightingArea::Decorate1).unwrap())
        .unwrap();
    let mut kb = Keyboard::new(mock);
    let base = kb.lighting(LightingArea::Decorate1).unwrap();
    assert_eq!(base.area, 1);
    assert!(base.open);
}

#[test]
fn discovery_cached_per_connection() {
    let mut kb = Keyboard::new(MockTransport::new());
    kb.status().unwrap();
    kb.status().unwrap();
    assert_eq!(
        kb.transport_mut()
            .writes
            .iter()
            .filter(|p| p.matches(2, 8))
            .count(),
        1
    );
}

#[test]
fn missing_axis_read_prevents_write() {
    use quackctl::{protocol::Packet, HidTransport, Result};
    struct Disconnected;
    impl HidTransport for Disconnected {
        fn write_report(&mut self, p: &Packet) -> Result<()> {
            assert!(p.matches(4, 1));
            Ok(())
        }
        fn read_report(&mut self, _: std::time::Duration) -> Result<Option<Packet>> {
            Ok(None)
        }
    }
    assert!(Keyboard::new(Disconnected)
        .set_performance(0, 0, &Performance::default())
        .is_err());
}

#[test]
fn macro_read_rejects_missing_actions() {
    let mut mock = MockTransport::new();
    mock.macro_modes[0].valid = true;
    mock.macro_modes[0].action_count = 1;
    assert!(Keyboard::new(mock).macro_actions(0).is_err());
}

#[test]
fn custom_lighting_preserves_neighbours_and_last_page_padding() {
    let mut mock = MockTransport::new();
    mock.custom_pages[8].fill(0x42);
    mock.custom_pages[8][..4].copy_from_slice(&[3, 2, 1, 255]);
    let mut kb = Keyboard::new(mock);
    let keys = kb.key_lighting().unwrap();
    assert_eq!(keys.len(), 126);
    assert_eq!(keys[120], Some(Rgb { r: 1, g: 2, b: 3 }));
    assert_eq!(keys[125], None);

    kb.transport_mut().custom_pages[8][7] = 255;
    let mut expected = kb.transport_mut().custom_pages[8];
    kb.set_key_lighting(5, 20, Some(Rgb { r: 4, g: 5, b: 6 }))
        .unwrap();
    expected[20..24].copy_from_slice(&[6, 5, 4, 255]);
    assert_eq!(kb.transport_mut().custom_pages[8], expected);
    let writes = &kb.transport_mut().writes;
    assert_eq!(&writes[9].data[..4], &[5, 3, 0, 8]);
    assert_eq!(&writes[10].data[..4], &[5, 4, 0, 8]);
    kb.set_key_lighting(5, 20, None).unwrap();
    expected[23] = 0;
    assert_eq!(kb.transport_mut().custom_pages[8], expected);
    assert!(kb.set_key_lighting(0, 21, None).is_err());
    assert!(kb.set_key_lighting(6, 0, None).is_err());
}
