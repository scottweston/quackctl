use super::packet::{mm_to_um, push_u16_le, um_to_mm, Packet, REPORT_LEN};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

pub const CAT_DEVICE: u8 = 1;
pub const CAT_GLOBAL: u8 = 2;
pub const CAT_LAYOUT: u8 = 3;
pub const CAT_PERFORMANCE: u8 = 4;
pub const CAT_LIGHTING: u8 = 5;
pub const CAT_HIGHER_KEY: u8 = 6;
pub const CAT_MACRO: u8 = 7;
pub const CAT_FIRMWARE: u8 = 8;
pub const CAT_CUSTOM: u8 = 10;
pub const CAT_USB_MODE: u8 = 18;

pub const DEV_PROTOCOL: u8 = 1;
pub const DEV_INFO: u8 = 2;
pub const DEV_FEATURE: u8 = 3;

pub const G_RESET: u8 = 1;
pub const G_SAVE: u8 = 2;
pub const G_CONFIG: u8 = 3;
pub const G_SYSTEM: u8 = 4;
pub const G_RATE: u8 = 5;
pub const G_CALIBRATION: u8 = 6;
pub const G_AXIS_LIB: u8 = 7;
pub const G_LIGHT_AREA: u8 = 8;
pub const G_DEFAULT_AXIS: u8 = 9;
pub const G_DOUBLE_LIGHT: u8 = 10;
pub const G_SPECIAL_LIGHT: u8 = 11;
pub const G_RT_PRECISION: u8 = 12;
pub const G_SLEEP: u8 = 13;
pub const G_MACRO_SPACE: u8 = 14;

pub const RW_LIST: u8 = 0;
pub const RW_READ: u8 = 1;
pub const RW_WRITE: u8 = 2;

pub const LAYOUT_GET_ROW: u8 = 1;
pub const LAYOUT_SET_ROW: u8 = 2;
pub const LAYOUT_GET_KEY: u8 = 3;
pub const LAYOUT_SET_KEY: u8 = 4;
pub const LAYOUT_GET_STYLE: u8 = 5;
pub const LAYOUT_GET_DEFAULT: u8 = 6;

pub const PERF_GET: u8 = 1;
pub const PERF_SET: u8 = 2;
pub const PERF_AXIS_DATA: u8 = 3;

pub const LIGHT_READ: u8 = 1;
pub const LIGHT_WRITE: u8 = 2;
pub const LIGHT_CUSTOM_READ: u8 = 3;
pub const LIGHT_CUSTOM_WRITE: u8 = 4;
pub const LIGHT_KEYS_PER_PAGE: usize = 15;
pub const LIGHT_KEY_COUNT: usize = crate::layout::MATRIX_ROWS as usize * MATRIX_COLS;
pub const LIGHT_PAGE_COUNT: usize = LIGHT_KEY_COUNT.div_ceil(LIGHT_KEYS_PER_PAGE);
pub const LIGHT_CFG_BASE: u8 = 0;
pub const LIGHT_CFG_PALETTE: u8 = 1;
pub const LIGHT_CFG_CORRECTION: u8 = 2;

pub const MACRO_GET_MODE: u8 = 1;
pub const MACRO_SET_MODE: u8 = 2;
pub const MACRO_GET: u8 = 3;
pub const MACRO_SET: u8 = 4;

pub const MATRIX_COLS: usize = 21;
pub const MAX_ROWS: usize = 8;
pub const PALETTE_LEN: usize = 8;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProtocolVersion {
    pub main: u8,
    pub sub: u8,
    pub hardware: u8,
    pub software: u8,
}

impl ProtocolVersion {
    pub fn dotted(&self) -> String {
        format!(
            "{}.{}.{}.{}",
            self.main, self.sub, self.hardware, self.software
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceInfo {
    pub device_type: u8,
    pub sub_type: u8,
    pub board_id: u32,
    pub app_version: String,
    pub pcb_version: String,
    pub run_mode_version: u8,
    pub serial: String,
    pub timestamp: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceFeatures {
    pub mechanical: bool,
    pub magnetic: bool,
    pub optical: bool,
    pub inductive: bool,
    pub magnetic_3d: bool,
    pub usb: bool,
    pub mode_2_4g: bool,
    pub ble: bool,
    pub usb3: bool,
    pub rgb: bool,
    pub knob: bool,
}

pub const MAX_LIGHTING_AREAS: u8 = 6;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum LightingArea {
    Keyboard = 0,
    Decorate1 = 1,
    Decorate2 = 2,
    Decorate3 = 3,
    Decorate4 = 4,
    Decorate5 = 5,
}

impl LightingArea {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(index: u8) -> Result<Self> {
        match index {
            0 => Ok(Self::Keyboard),
            1 => Ok(Self::Decorate1),
            2 => Ok(Self::Decorate2),
            3 => Ok(Self::Decorate3),
            4 => Ok(Self::Decorate4),
            5 => Ok(Self::Decorate5),
            other => Err(Error::Config(format!(
                "lighting area index {other} is outside 0..={max}",
                max = MAX_LIGHTING_AREAS - 1
            ))),
        }
    }

    /// Protocol name used by the official configurator (`Keyboard`, `Decorate1`).
    pub fn protocol_name(self) -> &'static str {
        match self {
            Self::Keyboard => "Keyboard",
            Self::Decorate1 => "Decorate1",
            Self::Decorate2 => "Decorate2",
            Self::Decorate3 => "Decorate3",
            Self::Decorate4 => "Decorate4",
            Self::Decorate5 => "Decorate5",
        }
    }

    /// CLI / API name (`main`, `decorative1`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Keyboard => "main",
            Self::Decorate1 => "decorative1",
            Self::Decorate2 => "decorative2",
            Self::Decorate3 => "decorative3",
            Self::Decorate4 => "decorative4",
            Self::Decorate5 => "decorative5",
        }
    }

    /// Human-readable label matching the official UI (`Main Keyboard`, `Decorative1`).
    pub fn label(self) -> String {
        match self {
            Self::Keyboard => "Main Keyboard".into(),
            other => format!("Decorative{}", other.as_u8()),
        }
    }

    pub fn parse(name: &str) -> Result<Self> {
        let n = normalize_area_token(name);
        if let Ok(index) = n.parse::<u8>() {
            return Self::from_u8(index);
        }
        match n.as_str() {
            "keyboard" | "keys" | "main" | "mainkeyboard" | "key" => Ok(Self::Keyboard),
            "decorate1" | "decorative1" | "decorative" | "side" | "bar" | "accent" => {
                Ok(Self::Decorate1)
            }
            "decorate2" | "decorative2" => Ok(Self::Decorate2),
            "decorate3" | "decorative3" => Ok(Self::Decorate3),
            "decorate4" | "decorative4" => Ok(Self::Decorate4),
            "decorate5" | "decorative5" => Ok(Self::Decorate5),
            other => Err(Error::Config(format!("unknown lighting area '{other}'"))),
        }
    }
}

/// Which lighting zones a command should touch. Default is every detected area.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LightingTarget {
    #[default]
    All,
    Area(LightingArea),
}

impl LightingTarget {
    pub fn parse(name: &str) -> Result<Self> {
        let n = normalize_area_token(name);
        if n.is_empty() || n == "all" || n == "*" {
            return Ok(Self::All);
        }
        Ok(Self::Area(LightingArea::parse(name)?))
    }

    pub fn as_arg(self) -> String {
        match self {
            Self::All => "all".into(),
            Self::Area(area) => area.name().into(),
        }
    }
}

fn normalize_area_token(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .replace(['_', '-', ' '], "")
}

/// One lighting zone reported by `02 08 00`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LightingAreaInfo {
    pub index: u8,
    pub effect_count: u8,
    pub rows: u8,
    pub cols: u8,
}

impl LightingAreaInfo {
    pub fn area(&self) -> Result<LightingArea> {
        LightingArea::from_u8(self.index)
    }

    pub fn name(&self) -> String {
        self.area()
            .map(|area| area.name().to_string())
            .unwrap_or_else(|_| format!("area{}", self.index))
    }

    pub fn label(&self) -> String {
        self.area()
            .map(|area| area.label())
            .unwrap_or_else(|_| format!("Area {}", self.index))
    }
}

/// Detected zone plus its current base lighting settings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LightingAreaStatus {
    pub index: u8,
    pub name: String,
    pub label: String,
    pub effect_count: u8,
    pub rows: u8,
    pub cols: u8,
    pub lighting: LightingBase,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LightingBase {
    pub area: u8,
    pub open: bool,
    pub mode: u8,
    pub luminance: u8,
    pub speed: u8,
    pub direction_forward: bool,
    pub select_static_color: u8,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub fn parse(text: &str) -> Result<Self> {
        let t = text.trim().trim_start_matches('#');
        if t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&t[0..2], 16)
                .map_err(|_| Error::Config(format!("invalid color '{text}'")))?;
            let g = u8::from_str_radix(&t[2..4], 16)
                .map_err(|_| Error::Config(format!("invalid color '{text}'")))?;
            let b = u8::from_str_radix(&t[4..6], 16)
                .map_err(|_| Error::Config(format!("invalid color '{text}'")))?;
            return Ok(Self { r, g, b });
        }
        let parts: Vec<_> = text.split(',').map(str::trim).collect();
        if parts.len() == 3 {
            let parse = |s: &str| {
                s.parse::<u8>()
                    .map_err(|_| Error::Config(format!("invalid color '{text}'")))
            };
            return Ok(Self {
                r: parse(parts[0])?,
                g: parse(parts[1])?,
                b: parse(parts[2])?,
            });
        }
        Err(Error::Config(format!(
            "color must be #RRGGBB or R,G,B, got '{text}'"
        )))
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Performance {
    pub mode: u8,
    pub actuation_mm: f32,
    pub release_mm: f32,
    pub rt_first_mm: f32,
    pub rt_press_mm: f32,
    pub rt_release_mm: f32,
    pub press_dead_mm: f32,
    pub release_dead_mm: f32,
    pub axis: u8,
    pub calibrate: u8,
    pub axis_v2_id: u16,
    pub axis_range_max: u16,
    pub axis_coefficient: u16,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            mode: 0,
            actuation_mm: 2.0,
            release_mm: 0.0,
            rt_first_mm: 1.0,
            rt_press_mm: 0.3,
            rt_release_mm: 0.3,
            press_dead_mm: 0.0,
            release_dead_mm: 0.0,
            axis: 0,
            calibrate: 0,
            axis_v2_id: 0,
            axis_range_max: 0,
            axis_coefficient: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MacroAction {
    pub press: bool,
    pub delay_ms: u16,
    pub keycode: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MacroMode {
    pub macro_id: u8,
    pub valid: bool,
    pub action_count: u16,
    pub repeat: u16,
    pub mode: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct KeyStyle {
    pub row: u8,
    pub col: u8,
    /// Horizontal position in key units. Firmware reports quarter-units.
    pub x: f32,
    /// Vertical position in key units. Firmware reports quarter-units.
    pub y: f32,
    pub size: u8,
}

pub fn lighting_mode_name(mode: u8) -> &'static str {
    match mode {
        0 => "off-or-static",
        1 => "ripple",
        2 => "ebb-and-flow",
        3 => "ripple-gently",
        4 => "rotating-storm",
        5 => "lucky-rainbow",
        6 => "shining-rainbow",
        7 => "shining",
        8 => "moving-window",
        9 => "wave-transformation",
        10 => "shift",
        11 => "sine-curve",
        12 => "cloud-flow",
        13 => "blooming",
        14 => "rainbow",
        15 => "rainfall",
        16 => "jump",
        _ => "unknown",
    }
}

pub fn parse_lighting_mode(name: &str) -> Result<u8> {
    let n = name.trim().to_ascii_lowercase().replace('_', "-");
    if let Ok(v) = n.parse::<u8>() {
        return Ok(v);
    }
    let mode = match n.as_str() {
        "off" | "static" | "off-or-static" => 0,
        "ripple" => 1,
        "ebb-and-flow" | "ebb" => 2,
        "ripple-gently" => 3,
        "rotating-storm" => 4,
        "lucky-rainbow" => 5,
        "shining-rainbow" => 6,
        "shining" => 7,
        "moving-window" => 8,
        "wave-transformation" | "wave" => 9,
        "shift" => 10,
        "sine-curve" | "sine" => 11,
        "cloud-flow" | "cloud" => 12,
        "blooming" => 13,
        "rainbow" => 14,
        "rainfall" | "rain" => 15,
        "jump" => 16,
        other => return Err(Error::Config(format!("unknown lighting mode '{other}'"))),
    };
    Ok(mode)
}

pub fn encode_protocol_version() -> Result<Packet> {
    Packet::encode(&[CAT_DEVICE, DEV_PROTOCOL])
}

pub fn encode_device_info() -> Result<Packet> {
    Packet::encode(&[CAT_DEVICE, DEV_INFO])
}

pub fn encode_device_feature() -> Result<Packet> {
    Packet::encode(&[CAT_DEVICE, DEV_FEATURE])
}

pub fn decode_protocol_version(packet: &Packet) -> Result<ProtocolVersion> {
    expect(packet, CAT_DEVICE, DEV_PROTOCOL, 6)?;
    Ok(ProtocolVersion {
        main: packet.data[2],
        sub: packet.data[3],
        hardware: packet.data[4],
        software: packet.data[5],
    })
}

pub fn decode_device_info(packet: &Packet) -> Result<DeviceInfo> {
    expect(packet, CAT_DEVICE, DEV_INFO, 41)?;
    let board_id = u32::from_be_bytes([
        packet.data[4],
        packet.data[5],
        packet.data[6],
        packet.data[7],
    ]);
    let app_version = packet.data[8..12]
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join(".");
    let pcb_version = packet.data[12..16]
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join("-");
    let serial = packet.data[17..29]
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join("");
    let timestamp = packet.data[29..41]
        .iter()
        .copied()
        .filter(|b| *b != 0)
        .map(char::from)
        .collect();
    Ok(DeviceInfo {
        device_type: packet.data[2],
        sub_type: packet.data[3],
        board_id,
        app_version,
        pcb_version,
        run_mode_version: packet.data[16],
        serial,
        timestamp,
    })
}

pub fn decode_device_feature(packet: &Packet) -> Result<DeviceFeatures> {
    expect(packet, CAT_DEVICE, DEV_FEATURE, 5)?;
    let axis = packet.data[2];
    let conn = packet.data[3];
    let basic = packet.data[4];
    Ok(DeviceFeatures {
        mechanical: axis & 1 != 0,
        magnetic: axis & 2 != 0,
        optical: axis & 4 != 0,
        inductive: axis & 8 != 0,
        magnetic_3d: axis & 16 != 0,
        usb: conn & 1 != 0,
        mode_2_4g: conn & 2 != 0,
        ble: conn & 4 != 0,
        usb3: conn & 8 != 0,
        rgb: basic & 1 != 0,
        knob: basic & 2 != 0,
    })
}

pub fn encode_lighting_base_get(area: LightingArea) -> Result<Packet> {
    Packet::encode(&[CAT_LIGHTING, LIGHT_READ, area.as_u8(), LIGHT_CFG_BASE])
}

pub fn encode_lighting_base_set(base: &LightingBase) -> Result<Packet> {
    Packet::encode(&[
        CAT_LIGHTING,
        LIGHT_WRITE,
        base.area,
        LIGHT_CFG_BASE,
        u8::from(base.open),
        base.mode,
        base.luminance.min(100),
        base.speed.min(100),
        u8::from(!base.direction_forward),
        base.select_static_color,
    ])
}

pub fn decode_lighting_base(packet: &Packet) -> Result<LightingBase> {
    expect(packet, CAT_LIGHTING, LIGHT_READ, 10)?;
    Ok(LightingBase {
        area: packet.data[2],
        open: packet.data[4] != 0,
        mode: packet.data[5],
        luminance: packet.data[6],
        speed: packet.data[7],
        direction_forward: packet.data[8] == 0,
        select_static_color: packet.data[9],
    })
}

pub fn encode_lighting_palette_get(area: LightingArea) -> Result<Packet> {
    Packet::encode(&[CAT_LIGHTING, LIGHT_READ, area.as_u8(), LIGHT_CFG_PALETTE])
}

pub fn encode_lighting_palette_set(area: LightingArea, colors: &[Rgb]) -> Result<Packet> {
    let mut fields = vec![CAT_LIGHTING, LIGHT_WRITE, area.as_u8(), LIGHT_CFG_PALETTE];
    for i in 0..PALETTE_LEN {
        let c = colors.get(i).copied().unwrap_or_default();
        // Configurator stores palette entries as B, G, R, H.
        fields.extend_from_slice(&[c.b, c.g, c.r, 0]);
    }
    Packet::encode(&fields)
}

pub fn decode_lighting_palette(packet: &Packet) -> Result<Vec<Rgb>> {
    expect(packet, CAT_LIGHTING, LIGHT_READ, 4 + PALETTE_LEN * 4)?;
    let mut colors = Vec::with_capacity(PALETTE_LEN);
    for i in 0..PALETTE_LEN {
        let o = 4 + i * 4;
        colors.push(Rgb {
            b: packet.data[o],
            g: packet.data[o + 1],
            r: packet.data[o + 2],
        });
    }
    Ok(colors)
}

pub fn encode_key_row_get(layer: u8, row: u8) -> Result<Packet> {
    Packet::encode(&[CAT_LAYOUT, LAYOUT_GET_ROW, layer, row])
}

pub fn encode_key_row_set(layer: u8, row: u8, keycodes: &[u16]) -> Result<Packet> {
    let mut fields = vec![CAT_LAYOUT, LAYOUT_SET_ROW, layer, row];
    for code in keycodes.iter().take(MATRIX_COLS) {
        push_u16_le(&mut fields, *code);
    }
    Packet::encode(&fields)
}

pub fn decode_key_row(packet: &Packet) -> Result<(u8, u8, Vec<u16>)> {
    expect(packet, CAT_LAYOUT, LAYOUT_GET_ROW, 4 + MATRIX_COLS * 2)?;
    let mut codes = Vec::with_capacity(MATRIX_COLS);
    for i in 0..MATRIX_COLS {
        let off = 4 + i * 2;
        if off + 1 >= packet.data.len() {
            break;
        }
        codes.push(packet.u16_le(off)?);
    }
    Ok((packet.data[2], packet.data[3], codes))
}

pub fn encode_key_set(layer: u8, row: u8, col: u8, keycode: u16) -> Result<Packet> {
    let mut fields = vec![CAT_LAYOUT, LAYOUT_SET_KEY, layer, row, col];
    push_u16_le(&mut fields, keycode);
    Packet::encode(&fields)
}

pub fn encode_layout_style_get(row: u8) -> Result<Packet> {
    Packet::encode(&[CAT_LAYOUT, LAYOUT_GET_STYLE, row])
}

pub fn decode_layout_style(packet: &Packet, row: u8) -> Result<Vec<KeyStyle>> {
    expect(packet, CAT_LAYOUT, LAYOUT_GET_STYLE, 3)?;
    if packet.data[2] == 0xFF {
        return Ok(Vec::new());
    }
    packet.require(3 + MATRIX_COLS * 2)?;
    let mut keys = Vec::new();
    for col in 0..MATRIX_COLS {
        let off = 3 + col * 2;
        if off + 1 >= 64 {
            break;
        }
        let packed = packet.u16_le(off)?;
        if packed == 0 {
            continue;
        }
        keys.push(KeyStyle {
            row,
            col: col as u8,
            y: ((packed >> 11) & 0x1F) as f32 / 4.0,
            x: ((packed >> 4) & 0x7F) as f32 / 4.0,
            size: (packed & 0x0F) as u8,
        });
    }
    Ok(keys)
}

pub fn encode_performance_get(row: u8, col: u8) -> Result<Packet> {
    Packet::encode(&[CAT_PERFORMANCE, PERF_GET, row, col])
}

pub fn encode_performance_set(row: u8, col: u8, perf: &Performance) -> Result<Packet> {
    let mut fields = vec![CAT_PERFORMANCE, PERF_SET, row, col, perf.mode];
    for mm in [
        perf.actuation_mm,
        perf.release_mm,
        perf.rt_first_mm,
        perf.rt_press_mm,
        perf.rt_release_mm,
        perf.press_dead_mm,
        perf.release_dead_mm,
    ] {
        push_u16_le(&mut fields, mm_to_um(mm));
    }
    fields.push(perf.axis);
    fields.push(perf.calibrate);
    push_u16_le(&mut fields, perf.axis_v2_id);
    push_u16_le(&mut fields, perf.axis_range_max);
    push_u16_le(&mut fields, perf.axis_coefficient);
    Packet::encode(&fields)
}

pub fn decode_performance(packet: &Packet) -> Result<Performance> {
    expect(packet, CAT_PERFORMANCE, PERF_GET, 27)?;
    Ok(Performance {
        mode: packet.data[4],
        actuation_mm: um_to_mm(packet.u16_le(5)?),
        release_mm: um_to_mm(packet.u16_le(7)?),
        rt_first_mm: um_to_mm(packet.u16_le(9)?),
        rt_press_mm: um_to_mm(packet.u16_le(11)?),
        rt_release_mm: um_to_mm(packet.u16_le(13)?),
        press_dead_mm: um_to_mm(packet.u16_le(15)?),
        release_dead_mm: um_to_mm(packet.u16_le(17)?),
        axis: packet.data[19],
        calibrate: packet.data[20],
        axis_v2_id: packet.u16_le(21)?,
        axis_range_max: packet.u16_le(23)?,
        axis_coefficient: packet.u16_le(25)?,
    })
}

pub fn encode_macro_mode_get(macro_id: u8) -> Result<Packet> {
    Packet::encode(&[CAT_MACRO, MACRO_GET_MODE, macro_id])
}

pub fn encode_macro_mode_set(mode: &MacroMode) -> Result<Packet> {
    let mut fields = vec![
        CAT_MACRO,
        MACRO_SET_MODE,
        mode.macro_id,
        u8::from(mode.valid),
    ];
    push_u16_le(&mut fields, mode.action_count);
    push_u16_le(&mut fields, mode.repeat);
    fields.push(mode.mode);
    Packet::encode(&fields)
}

pub fn decode_macro_mode(packet: &Packet) -> Result<MacroMode> {
    expect(packet, CAT_MACRO, MACRO_GET_MODE, 9)?;
    Ok(MacroMode {
        macro_id: packet.data[2],
        valid: packet.data[3] == 1,
        action_count: packet.u16_le(4)?,
        repeat: packet.u16_le(6)?,
        mode: packet.data[8],
    })
}

pub fn encode_macro_get(macro_id: u8, offset: u8) -> Result<Packet> {
    Packet::encode(&[CAT_MACRO, MACRO_GET, macro_id, offset])
}

pub fn encode_macro_set(macro_id: u8, offset: u8, actions: &[MacroAction]) -> Result<Packet> {
    let mut fields = vec![CAT_MACRO, MACRO_SET, macro_id, offset];
    for action in actions.iter().take(15) {
        if action.delay_ms > 32767 {
            return Err(Error::InvalidPacket("macro delay exceeds 32767 ms".into()));
        }
        let packed = (u32::from(action.press) << 31)
            | (u32::from(action.delay_ms) << 16)
            | u32::from(action.keycode);
        fields.extend_from_slice(&packed.to_le_bytes());
    }
    Packet::encode(&fields)
}

pub fn decode_macro_page(packet: &Packet) -> Result<(u8, u8, Vec<MacroAction>)> {
    expect(packet, CAT_MACRO, MACRO_GET, 4)?;
    let mut actions = Vec::new();
    let mut off = 4;
    while off + 3 < packet.payload().len() {
        let packed = u32::from_le_bytes([
            packet.data[off],
            packet.data[off + 1],
            packet.data[off + 2],
            packet.data[off + 3],
        ]);
        if packed == 0 {
            break;
        }
        actions.push(MacroAction {
            press: packed >> 31 == 1,
            delay_ms: ((packed >> 16) & 0x7FFF) as u16,
            keycode: (packed & 0xFFFF) as u16,
        });
        off += 4;
    }
    Ok((packet.data[2], packet.data[3], actions))
}

pub fn encode_config_list() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_CONFIG, RW_LIST])
}

pub fn encode_config_get() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_CONFIG, RW_READ])
}

pub fn encode_config_set(index: u8) -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_CONFIG, RW_WRITE, index])
}

pub fn encode_config_name_get(index: u8) -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_CONFIG, 3, index])
}

pub fn encode_sleep_get() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_SLEEP, 1])
}

pub fn encode_sleep_set(minutes: u16) -> Result<Packet> {
    let mut fields = vec![CAT_GLOBAL, G_SLEEP, 0];
    push_u16_le(&mut fields, minutes);
    Packet::encode(&fields)
}

pub fn decode_sleep(packet: &Packet) -> Result<u16> {
    expect(packet, CAT_GLOBAL, G_SLEEP, 5)?;
    packet.u16_le(3)
}

pub fn encode_rt_precision() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_RT_PRECISION, 0])
}

pub fn encode_lighting_areas() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_LIGHT_AREA, 0])
}

/// Decode `02 08 00`: byte 3 is the zone count, then `[index, effects, rows, cols]`.
pub fn decode_lighting_areas(packet: &Packet) -> Result<Vec<LightingAreaInfo>> {
    expect(packet, CAT_GLOBAL, G_LIGHT_AREA, 4)?;
    let total = packet.data[3] as usize;
    if total == 0 {
        return Ok(Vec::new());
    }
    let need = 4 + total.saturating_mul(4);
    if need > REPORT_LEN {
        return Err(Error::InvalidPacket(format!(
            "lighting area count {total} does not fit in a HID report"
        )));
    }
    packet.require(need)?;
    let mut areas = Vec::with_capacity(total);
    for i in 0..total {
        let off = 4 + i * 4;
        areas.push(LightingAreaInfo {
            index: packet.data[off],
            effect_count: packet.data[off + 1],
            rows: packet.data[off + 2],
            cols: packet.data[off + 3],
        });
    }
    Ok(areas)
}

pub fn encode_macro_space() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_MACRO_SPACE, 0])
}

pub fn decode_macro_count(packet: &Packet) -> Result<u8> {
    expect(packet, CAT_GLOBAL, G_MACRO_SPACE, 4)?;
    Ok(packet.data[3])
}

pub fn encode_system_get() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_SYSTEM, RW_READ])
}

pub fn encode_rate_get() -> Result<Packet> {
    Packet::encode(&[CAT_GLOBAL, G_RATE, RW_READ])
}

fn expect(packet: &Packet, category: u8, command: u8, min_len: usize) -> Result<()> {
    packet.require(min_len)?;
    if !packet.matches(category, command) {
        return Err(Error::UnexpectedResponse {
            expected_category: category,
            expected_command: command,
            got_category: packet.category(),
            got_command: packet.command(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_query_packets() {
        assert_eq!(
            &encode_protocol_version().unwrap().data[..2],
            &[CAT_DEVICE, DEV_PROTOCOL]
        );
        assert_eq!(
            &encode_device_info().unwrap().data[..2],
            &[CAT_DEVICE, DEV_INFO]
        );
        assert_eq!(
            &encode_device_feature().unwrap().data[..2],
            &[CAT_DEVICE, DEV_FEATURE]
        );
    }

    #[test]
    fn decode_protocol_and_info() {
        let mut proto = Packet::encode(&[1, 1, 1, 2, 3, 4]).unwrap();
        let v = decode_protocol_version(&proto).unwrap();
        assert_eq!(v.dotted(), "1.2.3.4");

        proto = Packet::new();
        proto.data[0] = 1;
        proto.data[1] = 2;
        proto.data[2] = 0;
        proto.data[3] = 4;
        proto.data[4..8].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        proto.data[8..12].copy_from_slice(&[1, 0, 6, 0]);
        proto.data[12..16].copy_from_slice(&[1, 2, 3, 4]);
        proto.data[16] = 1;
        proto.data[29..33].copy_from_slice(b"2026");
        let info = decode_device_info(&proto).unwrap();
        assert_eq!(info.board_id, 0x12345678);
        assert_eq!(info.app_version, "1.0.6.0");
        assert_eq!(info.timestamp, "2026");
    }

    #[test]
    fn lighting_round_trip() {
        let base = LightingBase {
            area: 0,
            open: true,
            mode: 14,
            luminance: 40,
            speed: 20,
            direction_forward: true,
            select_static_color: 1,
        };
        let encoded = encode_lighting_base_set(&base).unwrap();
        assert_eq!(&encoded.data[..10], &[5, 2, 0, 0, 1, 14, 40, 20, 0, 1]);

        let mut reply = encoded.clone();
        reply.data[1] = LIGHT_READ;
        let decoded = decode_lighting_base(&reply).unwrap();
        assert_eq!(decoded, base);
    }

    #[test]
    fn palette_uses_bgr_order() {
        let colors = [Rgb { r: 1, g: 2, b: 3 }];
        let packet = encode_lighting_palette_set(LightingArea::Keyboard, &colors).unwrap();
        assert_eq!(&packet.data[4..8], &[3, 2, 1, 0]);
        let mut reply = packet;
        reply.data[1] = LIGHT_READ;
        let decoded = decode_lighting_palette(&reply).unwrap();
        assert_eq!(decoded[0], Rgb { r: 1, g: 2, b: 3 });
    }

    #[test]
    fn keymap_row_round_trip() {
        let codes: Vec<u16> = (0..21).map(|i| 0x04 + i).collect();
        let packet = encode_key_row_set(0, 2, &codes).unwrap();
        assert_eq!(&packet.data[..4], &[3, 2, 0, 2]);
        assert_eq!(packet.u16_le(4).unwrap(), 0x04);
        let mut reply = packet;
        reply.data[1] = LAYOUT_GET_ROW;
        let (layer, row, decoded) = decode_key_row(&reply).unwrap();
        assert_eq!((layer, row), (0, 2));
        assert_eq!(decoded, codes);
    }

    #[test]
    fn performance_encodes_micrometres() {
        let perf = Performance {
            mode: 1,
            actuation_mm: 1.5,
            rt_press_mm: 0.2,
            rt_release_mm: 0.25,
            ..Performance::default()
        };
        let packet = encode_performance_set(1, 3, &perf).unwrap();
        assert_eq!(&packet.data[..5], &[4, 2, 1, 3, 1]);
        assert_eq!(packet.u16_le(5).unwrap(), 1500);
        assert_eq!(packet.u16_le(11).unwrap(), 200);
        let mut reply = packet;
        reply.data[1] = PERF_GET;
        let decoded = decode_performance(&reply).unwrap();
        assert_eq!(decoded.mode, 1);
        assert!((decoded.actuation_mm - 1.5).abs() < 0.001);
        assert!((decoded.rt_press_mm - 0.2).abs() < 0.001);
    }

    #[test]
    fn macro_action_packing() {
        let actions = [MacroAction {
            press: true,
            delay_ms: 20,
            keycode: 0x04,
        }];
        let packet = encode_macro_set(2, 0, &actions).unwrap();
        let packed = u32::from_le_bytes(packet.data[4..8].try_into().unwrap());
        assert_eq!(packed >> 31, 1);
        assert_eq!((packed >> 16) & 0x7FFF, 20);
        assert_eq!(packed & 0xFFFF, 0x04);
        let mut reply = packet;
        reply.data[1] = MACRO_GET;
        let (id, offset, decoded) = decode_macro_page(&reply).unwrap();
        assert_eq!((id, offset), (2, 0));
        assert_eq!(decoded, actions);
    }

    #[test]
    fn color_and_mode_parsers() {
        assert_eq!(
            Rgb::parse("#112233").unwrap(),
            Rgb {
                r: 0x11,
                g: 0x22,
                b: 0x33
            }
        );
        assert_eq!(Rgb::parse("1,2,3").unwrap(), Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(parse_lighting_mode("rainbow").unwrap(), 14);
        assert_eq!(parse_lighting_mode("16").unwrap(), 16);
        assert!(parse_lighting_mode("nope").is_err());
    }

    #[test]
    fn lighting_area_names_and_indexes() {
        assert_eq!(LightingArea::parse("main").unwrap(), LightingArea::Keyboard);
        assert_eq!(
            LightingArea::parse("Main Keyboard").unwrap(),
            LightingArea::Keyboard
        );
        assert_eq!(LightingArea::parse("0").unwrap(), LightingArea::Keyboard);
        assert_eq!(
            LightingArea::parse("decorative1").unwrap(),
            LightingArea::Decorate1
        );
        assert_eq!(
            LightingArea::parse("Decorate1").unwrap(),
            LightingArea::Decorate1
        );
        assert_eq!(LightingArea::parse("1").unwrap(), LightingArea::Decorate1);
        assert_eq!(LightingTarget::parse("all").unwrap(), LightingTarget::All);
        assert_eq!(LightingTarget::parse("").unwrap(), LightingTarget::All);
        assert_eq!(
            LightingTarget::parse("decorative1").unwrap(),
            LightingTarget::Area(LightingArea::Decorate1)
        );
        assert!(LightingArea::parse("nope").is_err());
        assert!(LightingArea::from_u8(9).is_err());
    }

    #[test]
    fn decode_two_lighting_areas() {
        let packet =
            Packet::encode(&[CAT_GLOBAL, G_LIGHT_AREA, 0, 2, 0, 21, 6, 16, 1, 8, 1, 20]).unwrap();
        let areas = decode_lighting_areas(&packet).unwrap();
        assert_eq!(areas.len(), 2);
        assert_eq!(areas[0].index, 0);
        assert_eq!(areas[0].rows, 6);
        assert_eq!(areas[0].cols, 16);
        assert_eq!(areas[0].name(), "main");
        assert_eq!(areas[1].index, 1);
        assert_eq!(areas[1].effect_count, 8);
        assert_eq!(areas[1].rows, 1);
        assert_eq!(areas[1].cols, 20);
        assert_eq!(areas[1].name(), "decorative1");
        assert_eq!(areas[1].label(), "Decorative1");
    }

    #[test]
    fn lighting_packets_encode_area_index() {
        let packet = encode_lighting_base_get(LightingArea::Decorate1).unwrap();
        assert_eq!(&packet.data[..4], &[5, 1, 1, 0]);
        let mut base = LightingBase {
            area: LightingArea::Decorate1.as_u8(),
            open: true,
            mode: 3,
            luminance: 40,
            speed: 20,
            direction_forward: true,
            select_static_color: 1,
        };
        let encoded = encode_lighting_base_set(&base).unwrap();
        assert_eq!(&encoded.data[..4], &[5, 2, 1, 0]);
        base.open = false;
        let encoded = encode_lighting_base_set(&base).unwrap();
        assert_eq!(encoded.data[2], 1);
        assert_eq!(encoded.data[4], 0);
    }

    #[test]
    fn layout_style_uses_quarter_units() {
        let mut packet = Packet::new();
        packet.data[0] = CAT_LAYOUT;
        packet.data[1] = LAYOUT_GET_STYLE;
        // x=3.75u, y=5.25u, size 9 (6.25u spacebar) in quarter-units.
        let packed: u16 = (21 << 11) | (15 << 4) | 9;
        packet.data[3 + 3 * 2..3 + 3 * 2 + 2].copy_from_slice(&packed.to_le_bytes());
        let keys = decode_layout_style(&packet, 5).unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].row, 5);
        assert_eq!(keys[0].col, 3);
        assert!((keys[0].x - 3.75).abs() < f32::EPSILON);
        assert!((keys[0].y - 5.25).abs() < f32::EPSILON);
        assert_eq!(keys[0].size, 9);
    }
}

#[test]
fn color_syntax() {
    assert!(Rgb::parse("1é234").is_err());
    assert_eq!(Rgb::parse("10,0,0").unwrap().r, 10);
}
