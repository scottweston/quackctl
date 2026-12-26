use super::transport::HidTransport;
use crate::error::Result;
use crate::layout::{default_keymap, pack_style, size_code_for_width, KeyboardLayout, MATRIX_ROWS};
use crate::protocol::commands::*;
use crate::protocol::packet::Packet;
use crate::protocol::REPORT_LEN;
use std::collections::VecDeque;
use std::time::Duration;

fn default_palette() -> Vec<Rgb> {
    vec![
        Rgb { r: 255, g: 0, b: 0 },
        Rgb { r: 0, g: 255, b: 0 },
        Rgb { r: 0, g: 0, b: 255 },
        Rgb {
            r: 255,
            g: 255,
            b: 255,
        },
        Rgb {
            r: 255,
            g: 255,
            b: 0,
        },
        Rgb {
            r: 0,
            g: 255,
            b: 255,
        },
        Rgb {
            r: 255,
            g: 0,
            b: 255,
        },
        Rgb {
            r: 32,
            g: 32,
            b: 32,
        },
    ]
}

/// In-memory keyboard used by unit tests and `--mock`.
#[derive(Debug)]
pub struct MockTransport {
    pub protocol: ProtocolVersion,
    pub info: DeviceInfo,
    pub features: DeviceFeatures,
    pub lighting: LightingBase,
    pub lightings: Vec<LightingBase>,
    pub lighting_areas: Vec<LightingAreaInfo>,
    pub custom_pages: [[u8; REPORT_LEN - 4]; LIGHT_PAGE_COUNT],
    pub palette: Vec<Rgb>,
    pub palettes: Vec<Vec<Rgb>>,
    pub keymap: Vec<Vec<u16>>,
    pub performance: Vec<Vec<Performance>>,
    pub macros: Vec<Vec<MacroAction>>,
    pub macro_modes: Vec<MacroMode>,
    pub sleep_minutes: u16,
    pub profile: u8,
    pending: VecDeque<Packet>,
    pub writes: Vec<Packet>,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl MockTransport {
    pub fn new() -> Self {
        let rows = MATRIX_ROWS as usize;
        let cols = MATRIX_COLS;
        let keymap = default_keymap();
        debug_assert_eq!(keymap.len(), rows);
        debug_assert_eq!(keymap[0].len(), cols);
        Self {
            protocol: ProtocolVersion {
                main: 1,
                sub: 1,
                hardware: 4,
                software: 0,
            },
            info: DeviceInfo {
                device_type: 0,
                sub_type: 4,
                board_id: 0x0000_7500,
                app_version: "1.0.6.0".into(),
                pcb_version: "1-0-0-0".into(),
                run_mode_version: 1,
                serial: "000000000000".into(),
                timestamp: "2026mock".into(),
            },
            features: DeviceFeatures {
                mechanical: false,
                magnetic: true,
                optical: false,
                inductive: false,
                magnetic_3d: false,
                usb: true,
                mode_2_4g: false,
                ble: false,
                usb3: true,
                rgb: true,
                knob: true,
            },
            lighting: LightingBase {
                area: 0,
                open: true,
                mode: 14,
                luminance: 50,
                speed: 20,
                direction_forward: true,
                select_static_color: 0,
            },
            lightings: vec![
                LightingBase {
                    area: 0,
                    open: true,
                    mode: 14,
                    luminance: 50,
                    speed: 20,
                    direction_forward: true,
                    select_static_color: 0,
                },
                LightingBase {
                    area: 1,
                    open: true,
                    mode: 3,
                    luminance: 80,
                    speed: 15,
                    direction_forward: true,
                    select_static_color: 0,
                },
            ],
            lighting_areas: vec![
                LightingAreaInfo {
                    index: 0,
                    effect_count: 21,
                    rows: 6,
                    cols: 16,
                },
                LightingAreaInfo {
                    index: 1,
                    effect_count: 8,
                    rows: 1,
                    cols: 20,
                },
            ],
            custom_pages: [[0; REPORT_LEN - 4]; LIGHT_PAGE_COUNT],
            palette: default_palette(),
            palettes: vec![default_palette(), default_palette()],
            keymap,
            performance: vec![vec![Performance::default(); cols]; rows],
            macros: vec![Vec::new(); 16],
            macro_modes: (0..16)
                .map(|id| MacroMode {
                    macro_id: id,
                    valid: false,
                    action_count: 0,
                    repeat: 1,
                    mode: 0,
                })
                .collect(),
            sleep_minutes: 5,
            profile: 0,
            pending: VecDeque::new(),
            writes: Vec::new(),
        }
    }

    fn reply(&mut self, packet: Packet) {
        self.pending.push_back(packet);
    }

    fn handle(&mut self, request: &Packet) -> Result<()> {
        let cat = request.category();
        let cmd = request.command();
        match (cat, cmd) {
            (CAT_DEVICE, DEV_PROTOCOL) => {
                self.reply(Packet::encode(&[
                    CAT_DEVICE,
                    DEV_PROTOCOL,
                    self.protocol.main,
                    self.protocol.sub,
                    self.protocol.hardware,
                    self.protocol.software,
                ])?);
            }
            (CAT_DEVICE, DEV_INFO) => {
                let mut p = Packet::new();
                p.data[0] = CAT_DEVICE;
                p.data[1] = DEV_INFO;
                p.data[2] = self.info.device_type;
                p.data[3] = self.info.sub_type;
                p.data[4..8].copy_from_slice(&self.info.board_id.to_be_bytes());
                p.data[8..12].copy_from_slice(&[1, 0, 6, 0]);
                p.data[12..16].copy_from_slice(&[1, 0, 0, 0]);
                p.data[16] = self.info.run_mode_version;
                let ts = self.info.timestamp.as_bytes();
                let n = ts.len().min(12);
                p.data[29..29 + n].copy_from_slice(&ts[..n]);
                self.reply(p);
            }
            (CAT_DEVICE, DEV_FEATURE) => {
                let mut axis = 0u8;
                if self.features.mechanical {
                    axis |= 1;
                }
                if self.features.magnetic {
                    axis |= 2;
                }
                let mut conn = 0u8;
                if self.features.usb {
                    conn |= 1;
                }
                if self.features.usb3 {
                    conn |= 8;
                }
                let mut basic = 0u8;
                if self.features.rgb {
                    basic |= 1;
                }
                if self.features.knob {
                    basic |= 2;
                }
                self.reply(Packet::encode(&[
                    CAT_DEVICE,
                    DEV_FEATURE,
                    axis,
                    conn,
                    basic,
                    0,
                ])?);
            }
            (CAT_LIGHTING, LIGHT_CUSTOM_READ | LIGHT_CUSTOM_WRITE) => {
                let page = self
                    .custom_pages
                    .get_mut(request.data[3] as usize)
                    .ok_or_else(|| crate::Error::InvalidPacket("invalid lighting page".into()))?;
                let mut reply = request.clone();
                if cmd == LIGHT_CUSTOM_WRITE {
                    page.copy_from_slice(&request.data[4..]);
                } else {
                    reply.data[4..].copy_from_slice(page);
                }
                self.reply(reply);
            }
            (CAT_LIGHTING, LIGHT_READ) => {
                let area = request.data[2] as usize;
                let cfg = request.data[3];
                if cfg == LIGHT_CFG_PALETTE {
                    let palette = self
                        .palettes
                        .get(area)
                        .cloned()
                        .unwrap_or_else(default_palette);
                    let lighting_area =
                        LightingArea::from_u8(request.data[2]).unwrap_or(LightingArea::Keyboard);
                    let mut p = encode_lighting_palette_set(lighting_area, &palette)?;
                    p.data[1] = LIGHT_READ;
                    p.data[2] = request.data[2];
                    self.reply(p);
                } else {
                    let lighting =
                        self.lightings
                            .get(area)
                            .cloned()
                            .unwrap_or_else(|| LightingBase {
                                area: request.data[2],
                                open: false,
                                mode: 0,
                                luminance: 0,
                                speed: 0,
                                direction_forward: true,
                                select_static_color: 0,
                            });
                    let mut p = encode_lighting_base_set(&lighting)?;
                    p.data[1] = LIGHT_READ;
                    p.data[2] = request.data[2];
                    self.reply(p);
                }
            }
            (CAT_LIGHTING, LIGHT_WRITE) => {
                let area = request.data[2] as usize;
                let cfg = request.data[3];
                if cfg == LIGHT_CFG_PALETTE {
                    let mut r = request.clone();
                    r.data[1] = LIGHT_READ;
                    let palette = decode_lighting_palette(&r)?;
                    if area >= self.palettes.len() {
                        self.palettes.resize(area + 1, default_palette());
                    }
                    self.palettes[area] = palette.clone();
                    if area == 0 {
                        self.palette = palette;
                    }
                    self.reply(request.clone());
                } else {
                    let mut r = request.clone();
                    r.data[1] = LIGHT_READ;
                    let mut lighting = decode_lighting_base(&r)?;
                    lighting.area = request.data[2];
                    if area >= self.lightings.len() {
                        self.lightings.resize(
                            area + 1,
                            LightingBase {
                                area: request.data[2],
                                open: false,
                                mode: 0,
                                luminance: 0,
                                speed: 0,
                                direction_forward: true,
                                select_static_color: 0,
                            },
                        );
                    }
                    self.lightings[area] = lighting.clone();
                    if area == 0 {
                        self.lighting = lighting;
                    }
                    self.reply(request.clone());
                }
            }
            (CAT_LAYOUT, LAYOUT_GET_ROW) => {
                let layer = request.data[2];
                let row = request.data[3] as usize;
                let codes = self
                    .keymap
                    .get(row)
                    .cloned()
                    .unwrap_or_else(|| vec![0; MATRIX_COLS]);
                let mut p = encode_key_row_set(layer, row as u8, &codes)?;
                p.data[1] = LAYOUT_GET_ROW;
                self.reply(p);
            }
            (CAT_LAYOUT, LAYOUT_SET_ROW) => {
                let row = request.data[3] as usize;
                let (_, _, codes) = decode_key_row(&{
                    let mut r = request.clone();
                    r.data[1] = LAYOUT_GET_ROW;
                    r
                })?;
                if row < self.keymap.len() {
                    self.keymap[row] = codes;
                }
                self.reply(request.clone());
            }
            (CAT_LAYOUT, LAYOUT_SET_KEY) => {
                let row = request.data[3] as usize;
                let col = request.data[4] as usize;
                let code = request.u16_le(5)?;
                if let Some(r) = self.keymap.get_mut(row) {
                    if let Some(slot) = r.get_mut(col) {
                        *slot = code;
                    }
                }
                self.reply(request.clone());
            }
            (CAT_LAYOUT, LAYOUT_GET_STYLE) => {
                let row = request.data[2];
                let mut p = Packet::new();
                p.data[0] = CAT_LAYOUT;
                p.data[1] = LAYOUT_GET_STYLE;
                if row >= MATRIX_ROWS {
                    p.data[2] = 0xFF;
                } else {
                    let layout = KeyboardLayout::ok_he_75();
                    for key in layout.keys.iter().filter(|key| key.row == row) {
                        let size = size_code_for_width(key.w, key.kind);
                        let packed = pack_style(key.x, key.y, size);
                        let off = 3 + key.col as usize * 2;
                        p.data[off..off + 2].copy_from_slice(&packed.to_le_bytes());
                    }
                }
                self.reply(p);
            }
            (CAT_PERFORMANCE, PERF_GET) => {
                let row = request.data[2] as usize;
                let col = request.data[3] as usize;
                let perf = self
                    .performance
                    .get(row)
                    .and_then(|r| r.get(col))
                    .cloned()
                    .unwrap_or_default();
                let mut p = encode_performance_set(row as u8, col as u8, &perf)?;
                p.data[1] = PERF_GET;
                self.reply(p);
            }
            (CAT_PERFORMANCE, PERF_SET) => {
                let row = request.data[2] as usize;
                let col = request.data[3] as usize;
                let mut r = request.clone();
                r.data[1] = PERF_GET;
                let perf = decode_performance(&r)?;
                if let Some(slot) = self.performance.get_mut(row).and_then(|r| r.get_mut(col)) {
                    *slot = perf;
                }
                self.reply(request.clone());
            }
            (CAT_MACRO, MACRO_GET_MODE) => {
                let id = request.data[2] as usize;
                let mode = self.macro_modes.get(id).cloned().unwrap_or(MacroMode {
                    macro_id: id as u8,
                    valid: false,
                    action_count: 0,
                    repeat: 1,
                    mode: 0,
                });
                let mut p = encode_macro_mode_set(&mode)?;
                p.data[1] = MACRO_GET_MODE;
                self.reply(p);
            }
            (CAT_MACRO, MACRO_SET_MODE) => {
                let mut r = request.clone();
                r.data[1] = MACRO_GET_MODE;
                let mode = decode_macro_mode(&r)?;
                if let Some(slot) = self.macro_modes.get_mut(mode.macro_id as usize) {
                    *slot = mode;
                }
                self.reply(request.clone());
            }
            (CAT_MACRO, MACRO_GET) => {
                let id = request.data[2] as usize;
                let offset = request.data[3];
                let actions = self.macros.get(id).cloned().unwrap_or_default();
                let start = offset as usize;
                let page = actions.get(start..).unwrap_or(&[]);
                let mut p = encode_macro_set(id as u8, offset, page)?;
                p.data[1] = MACRO_GET;
                self.reply(p);
            }
            (CAT_MACRO, MACRO_SET) => {
                let id = request.data[2] as usize;
                let mut r = request.clone();
                r.data[1] = MACRO_GET;
                let (_, _, actions) = decode_macro_page(&r)?;
                if let Some(slot) = self.macros.get_mut(id) {
                    let offset = usize::from(request.data[3]);
                    if offset > slot.len() {
                        return Err(crate::Error::InvalidPacket(
                            "non-contiguous macro page".into(),
                        ));
                    }
                    slot.truncate(offset);
                    slot.extend(actions);
                }
                self.reply(request.clone());
            }
            (CAT_GLOBAL, G_SLEEP) => {
                if request.data[2] == 0 {
                    self.sleep_minutes = request.u16_le(3)?;
                }
                let mut fields = vec![CAT_GLOBAL, G_SLEEP, request.data[2]];
                fields.extend_from_slice(&self.sleep_minutes.to_le_bytes());
                self.reply(Packet::encode(&fields)?);
            }
            (CAT_GLOBAL, G_CONFIG) => {
                if request.data[2] == RW_WRITE {
                    self.profile = request.data[3];
                }
                self.reply(Packet::encode(&[
                    CAT_GLOBAL,
                    G_CONFIG,
                    request.data[2],
                    if request.data[2] == RW_LIST {
                        4
                    } else {
                        self.profile
                    },
                ])?);
            }
            (CAT_GLOBAL, G_RT_PRECISION) => {
                self.reply(Packet::encode(&[CAT_GLOBAL, G_RT_PRECISION, 0, 10])?);
            }
            (CAT_GLOBAL, G_LIGHT_AREA) => {
                let mut fields = vec![CAT_GLOBAL, G_LIGHT_AREA, 0, self.lighting_areas.len() as u8];
                for area in &self.lighting_areas {
                    fields.extend_from_slice(&[
                        area.index,
                        area.effect_count,
                        area.rows,
                        area.cols,
                    ]);
                }
                self.reply(Packet::encode(&fields)?);
            }
            (CAT_GLOBAL, G_MACRO_SPACE) => {
                self.reply(Packet::encode(&[
                    CAT_GLOBAL,
                    G_MACRO_SPACE,
                    0,
                    self.macro_modes.len() as u8,
                    0,
                    4,
                ])?);
            }
            (CAT_GLOBAL, G_SYSTEM) | (CAT_GLOBAL, G_RATE) => {
                self.reply(Packet::encode(&[cat, cmd, request.data[2], 0])?);
            }
            _ => {
                let mut p = Packet::new();
                p.data[..REPORT_LEN.min(2)].copy_from_slice(&[cat, cmd]);
                self.reply(p);
            }
        }
        Ok(())
    }
}

impl HidTransport for MockTransport {
    fn write_report(&mut self, packet: &Packet) -> Result<()> {
        self.writes.push(packet.clone());
        self.handle(packet)
    }

    fn read_report(&mut self, _timeout: Duration) -> Result<Option<Packet>> {
        Ok(self.pending.pop_front())
    }
}
