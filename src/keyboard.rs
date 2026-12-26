use crate::error::{Error, Result};
use crate::hid::HidTransport;
use crate::protocol::commands::*;
use crate::protocol::Packet;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1000);
const RETRIES: usize = 3;

pub struct Keyboard<T: HidTransport> {
    transport: T,
    areas: Option<Vec<LightingAreaInfo>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub protocol: ProtocolVersion,
    pub info: DeviceInfo,
    pub features: DeviceFeatures,
    /// Main keyboard lighting, kept for backward-compatible `info` JSON.
    pub lighting: LightingBase,
    /// Every detected lighting zone, including decorative / accent areas.
    pub lighting_areas: Vec<LightingAreaStatus>,
    pub profile: u8,
    pub sleep_minutes: u16,
}

impl<T: HidTransport> Keyboard<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            areas: None,
        }
    }

    pub fn transport_mut(&mut self) -> &mut T {
        self.areas = None;
        &mut self.transport
    }

    fn request(&mut self, packet: Packet) -> Result<Packet> {
        let mut last_err = None;
        for _ in 0..RETRIES {
            match self.transport.transact(&packet, TIMEOUT) {
                Ok(response) => return Ok(response),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err.unwrap_or_else(|| crate::error::Error::msg("HID request failed")))
    }

    pub fn protocol_version(&mut self) -> Result<ProtocolVersion> {
        decode_protocol_version(&self.request(encode_protocol_version()?)?)
    }

    pub fn device_info(&mut self) -> Result<DeviceInfo> {
        decode_device_info(&self.request(encode_device_info()?)?)
    }

    pub fn device_features(&mut self) -> Result<DeviceFeatures> {
        decode_device_feature(&self.request(encode_device_feature()?)?)
    }

    /// Query `02 08 00` and return every lighting zone the firmware reports.
    /// If the query fails or returns nothing, probe areas 0–5 with a base read.
    pub fn lighting_areas(&mut self) -> Result<Vec<LightingAreaInfo>> {
        if let Some(areas) = &self.areas {
            return Ok(areas.clone());
        }
        let areas = match self
            .request(encode_lighting_areas()?)
            .and_then(|packet| decode_lighting_areas(&packet))
        {
            Ok(areas) if !areas.is_empty() => areas,
            _ => self.probe_lighting_areas()?,
        };
        self.areas = Some(areas.clone());
        Ok(areas)
    }

    fn probe_lighting_areas(&mut self) -> Result<Vec<LightingAreaInfo>> {
        let mut areas = Vec::new();
        for index in 0..MAX_LIGHTING_AREAS {
            let area = LightingArea::from_u8(index)?;
            match self.lighting(area) {
                Ok(_) => areas.push(LightingAreaInfo {
                    index,
                    effect_count: 0,
                    rows: 0,
                    cols: 0,
                }),
                Err(err) if index == 0 => return Err(err),
                Err(_) => break,
            }
        }
        Ok(areas)
    }

    pub fn resolve_lighting_areas(&mut self, target: LightingTarget) -> Result<Vec<LightingArea>> {
        Self::select_areas(&self.lighting_areas()?, target)
    }

    fn select_areas(
        detected: &[LightingAreaInfo],
        target: LightingTarget,
    ) -> Result<Vec<LightingArea>> {
        match target {
            LightingTarget::All => detected.iter().map(LightingAreaInfo::area).collect(),
            LightingTarget::Area(area) => {
                if detected.iter().any(|info| info.index == area.as_u8()) {
                    Ok(vec![area])
                } else {
                    let names: Vec<_> = detected.iter().map(LightingAreaInfo::name).collect();
                    Err(Error::Config(format!(
                        "lighting area '{}' is not present on this keyboard (detected: {})",
                        area.name(),
                        names.join(", ")
                    )))
                }
            }
        }
    }

    pub fn lighting(&mut self, area: LightingArea) -> Result<LightingBase> {
        decode_lighting_base(&self.request(encode_lighting_base_get(area)?)?)
    }

    pub fn lighting_status(&mut self, target: LightingTarget) -> Result<Vec<LightingAreaStatus>> {
        let detected = self.lighting_areas()?;
        let selected = Self::select_areas(&detected, target)?;
        let mut out = Vec::new();
        for area in selected {
            let info = detected
                .iter()
                .find(|info| info.index == area.as_u8())
                .cloned()
                .unwrap_or(LightingAreaInfo {
                    index: area.as_u8(),
                    effect_count: 0,
                    rows: 0,
                    cols: 0,
                });
            out.push(LightingAreaStatus {
                index: info.index,
                name: info.name(),
                label: info.label(),
                effect_count: info.effect_count,
                rows: info.rows,
                cols: info.cols,
                lighting: self.lighting(area)?,
            });
        }
        Ok(out)
    }

    pub fn set_lighting(&mut self, base: &LightingBase) -> Result<()> {
        self.request(encode_lighting_base_set(base)?)?;
        Ok(())
    }

    fn map_lighting_areas<F>(
        &mut self,
        target: LightingTarget,
        mut f: F,
    ) -> Result<Vec<LightingBase>>
    where
        F: FnMut(&mut LightingBase),
    {
        let areas = self.resolve_lighting_areas(target)?;
        let mut out = Vec::with_capacity(areas.len());
        for area in areas {
            let mut base = self.lighting(area)?;
            base.area = area.as_u8();
            f(&mut base);
            self.set_lighting(&base)?;
            out.push(base);
        }
        Ok(out)
    }

    pub fn set_lighting_open(&mut self, open: bool) -> Result<LightingBase> {
        self.set_lighting_open_on(LightingTarget::All, open)
            .map(first_lighting)
    }

    pub fn set_lighting_open_on(
        &mut self,
        target: LightingTarget,
        open: bool,
    ) -> Result<Vec<LightingBase>> {
        self.map_lighting_areas(target, |base| base.open = open)
    }

    pub fn set_brightness(&mut self, luminance: u8) -> Result<LightingBase> {
        self.set_brightness_on(LightingTarget::All, luminance)
            .map(first_lighting)
    }

    pub fn set_brightness_on(
        &mut self,
        target: LightingTarget,
        luminance: u8,
    ) -> Result<Vec<LightingBase>> {
        self.map_lighting_areas(target, |base| {
            base.luminance = luminance.min(100);
            if luminance > 0 {
                base.open = true;
            }
        })
    }

    pub fn set_lighting_mode(&mut self, mode: u8) -> Result<LightingBase> {
        self.set_lighting_mode_on(LightingTarget::All, mode)
            .map(first_lighting)
    }

    pub fn set_lighting_mode_on(
        &mut self,
        target: LightingTarget,
        mode: u8,
    ) -> Result<Vec<LightingBase>> {
        self.map_lighting_areas(target, |base| {
            base.mode = mode;
            base.open = true;
        })
    }

    pub fn set_lighting_speed(&mut self, speed: u8) -> Result<LightingBase> {
        self.set_lighting_speed_on(LightingTarget::All, speed)
            .map(first_lighting)
    }

    pub fn set_lighting_speed_on(
        &mut self,
        target: LightingTarget,
        speed: u8,
    ) -> Result<Vec<LightingBase>> {
        self.map_lighting_areas(target, |base| base.speed = speed.min(100))
    }

    fn key_lighting_page(&mut self, page: usize) -> Result<Packet> {
        let packet = self.request(Packet::encode(&[
            CAT_LIGHTING,
            LIGHT_CUSTOM_READ,
            LightingArea::Keyboard.as_u8(),
            page as u8,
        ])?)?;
        packet.require(crate::protocol::REPORT_LEN)?;
        Ok(packet)
    }

    /// Row-major physical matrix, independent of the active keymap layer.
    pub fn key_lighting(&mut self) -> Result<Vec<Option<Rgb>>> {
        let mut keys = Vec::with_capacity(LIGHT_KEY_COUNT);
        for page in 0..LIGHT_PAGE_COUNT {
            let packet = self.key_lighting_page(page)?;
            for slot in packet.data[4..]
                .chunks_exact(4)
                .take(LIGHT_KEY_COUNT - keys.len())
            {
                keys.push((slot[3] == 0xff).then_some(Rgb {
                    r: slot[2],
                    g: slot[1],
                    b: slot[0],
                }));
            }
        }
        Ok(keys)
    }

    pub fn set_key_lighting(&mut self, row: u8, col: u8, color: Option<Rgb>) -> Result<()> {
        if row >= crate::layout::MATRIX_ROWS || col as usize >= MATRIX_COLS {
            return Err(Error::InvalidPacket("invalid lighting key".into()));
        }
        let index = row as usize * MATRIX_COLS + col as usize;
        // Read immediately before writing to preserve neighbouring keys and padding.
        let mut packet = self.key_lighting_page(index / LIGHT_KEYS_PER_PAGE)?;
        packet.data[1] = LIGHT_CUSTOM_WRITE;
        let offset = 4 + (index % LIGHT_KEYS_PER_PAGE) * 4;
        if let Some(rgb) = color {
            packet.data[offset..offset + 4].copy_from_slice(&[rgb.b, rgb.g, rgb.r, 0xff]);
        } else {
            packet.data[offset + 3] = 0;
        }
        self.request(packet)?;
        Ok(())
    }

    pub fn palette(&mut self, area: LightingArea) -> Result<Vec<Rgb>> {
        decode_lighting_palette(&self.request(encode_lighting_palette_get(area)?)?)
    }

    pub fn set_palette(&mut self, area: LightingArea, colors: &[Rgb]) -> Result<()> {
        self.request(encode_lighting_palette_set(area, colors)?)?;
        Ok(())
    }

    pub fn set_color(&mut self, color: Rgb) -> Result<LightingBase> {
        self.set_color_on(LightingTarget::All, color)
            .map(first_lighting)
    }

    pub fn set_color_on(
        &mut self,
        target: LightingTarget,
        color: Rgb,
    ) -> Result<Vec<LightingBase>> {
        self.apply_lighting(
            target,
            &crate::config::LightingUpdate {
                color: Some(color),
                on: Some(true),
                ..Default::default()
            },
        )
    }

    pub fn apply_lighting(
        &mut self,
        target: LightingTarget,
        update: &crate::config::LightingUpdate,
    ) -> Result<Vec<LightingBase>> {
        let areas = self.resolve_lighting_areas(target)?;
        let mut out = Vec::with_capacity(areas.len());
        for area in areas {
            let mut base = self.lighting(area)?;
            update.apply(&mut base);
            if let Some(color) = update.color {
                let mut palette = self.palette(area)?;
                palette[0] = color;
                self.set_palette(area, &palette)?;
            }
            self.set_lighting(&base)?;
            out.push(base);
        }
        Ok(out)
    }

    pub fn keymap_row(&mut self, layer: u8, row: u8) -> Result<Vec<u16>> {
        let (_, _, codes) = decode_key_row(&self.request(encode_key_row_get(layer, row)?)?)?;
        Ok(codes)
    }

    pub fn set_keymap_row(&mut self, layer: u8, row: u8, codes: &[u16]) -> Result<()> {
        self.request(encode_key_row_set(layer, row, codes)?)?;
        Ok(())
    }

    pub fn set_key(&mut self, layer: u8, row: u8, col: u8, keycode: u16) -> Result<()> {
        self.request(encode_key_set(layer, row, col, keycode)?)?;
        Ok(())
    }

    pub fn keymap(&mut self, layer: u8, rows: u8) -> Result<Vec<Vec<u16>>> {
        let mut out = Vec::new();
        for row in 0..rows {
            out.push(self.keymap_row(layer, row)?);
        }
        Ok(out)
    }

    pub fn layout_style(&mut self, row: u8) -> Result<Vec<KeyStyle>> {
        decode_layout_style(&self.request(encode_layout_style_get(row)?)?, row)
    }

    pub fn layout_styles(&mut self, rows: u8) -> Result<Vec<KeyStyle>> {
        let mut keys = Vec::new();
        for row in 0..rows {
            keys.extend(self.layout_style(row)?);
        }
        Ok(keys)
    }

    pub fn performance(&mut self, row: u8, col: u8) -> Result<Performance> {
        decode_performance(&self.request(encode_performance_get(row, col)?)?)
    }

    pub fn set_performance(&mut self, row: u8, col: u8, perf: &Performance) -> Result<()> {
        let mut next = perf.clone();
        if next.axis_v2_id == 0
            || next.axis == 0
            || next.axis_range_max == 0
            || next.axis_coefficient == 0
        {
            let current = self.performance(row, col)?;
            if next.axis == 0 {
                next.axis = current.axis;
            }
            if next.axis_v2_id == 0 {
                next.axis_v2_id = current.axis_v2_id;
            }
            if next.axis_range_max == 0 {
                next.axis_range_max = current.axis_range_max;
            }
            if next.axis_coefficient == 0 {
                next.axis_coefficient = current.axis_coefficient;
            }
        }
        self.request(encode_performance_set(row, col, &next)?)?;
        Ok(())
    }

    // Interactive previews get one short attempt. Explicit operations still use
    // the normal timeout and retries, including reads made before writes.
    fn preview(&mut self, request: Packet) -> Result<Packet> {
        self.transport
            .transact(&request, Duration::from_millis(100))
    }

    pub(crate) fn preview_macro_count(&mut self) -> Result<u8> {
        decode_macro_count(&self.preview(encode_macro_space()?)?)
    }

    pub(crate) fn preview_macro_mode(&mut self, id: u8) -> Result<MacroMode> {
        decode_macro_mode(&self.preview(encode_macro_mode_get(id)?)?)
    }

    pub(crate) fn preview_performance(&mut self, row: u8, col: u8) -> Result<Performance> {
        decode_performance(&self.preview(encode_performance_get(row, col)?)?)
    }

    pub fn macro_mode(&mut self, macro_id: u8) -> Result<MacroMode> {
        decode_macro_mode(&self.request(encode_macro_mode_get(macro_id)?)?)
    }

    pub fn set_macro_mode(&mut self, mode: &MacroMode) -> Result<()> {
        self.request(encode_macro_mode_set(mode)?)?;
        Ok(())
    }

    pub fn macro_actions(&mut self, macro_id: u8) -> Result<Vec<MacroAction>> {
        let mode = self.macro_mode(macro_id)?;
        self.read_macro_actions(&mode)
    }

    pub fn read_macro_actions(&mut self, mode: &MacroMode) -> Result<Vec<MacroAction>> {
        if !mode.valid {
            return Ok(Vec::new());
        }
        let count = usize::from(mode.action_count);
        validate_macro_length(count)?;
        let mut all = Vec::with_capacity(count);
        while all.len() < count {
            let offset = all.len() as u8;
            let packet = self.request(encode_macro_get(mode.macro_id, offset)?)?;
            let n = (count - all.len()).min(15);
            packet.require(4 + 4 * n)?;
            let (_, _, page) = decode_macro_page(&packet)?;
            if page.len() < n {
                return Err(Error::InvalidPacket("incomplete macro page".into()));
            }
            all.extend(page.into_iter().take(n));
        }
        Ok(all)
    }

    pub fn set_macro(
        &mut self,
        macro_id: u8,
        actions: &[MacroAction],
        mode: u8,
        repeat: u16,
    ) -> Result<()> {
        validate_macro_length(actions.len())?;
        // Validate every page before the first write. Zero is the page terminator.
        if actions
            .iter()
            .any(|a| !a.press && a.delay_ms == 0 && a.keycode == 0)
        {
            return Err(Error::Config("empty macro action".into()));
        }
        let pages = (0..actions.len().max(1))
            .step_by(15)
            .map(|offset| {
                encode_macro_set(
                    macro_id,
                    offset as u8,
                    &actions[offset..actions.len().min(offset + 15)],
                )
            })
            .collect::<Result<Vec<_>>>()?;
        for page in pages {
            self.request(page)?;
        }
        self.set_macro_mode(&MacroMode {
            macro_id,
            valid: !actions.is_empty(),
            action_count: actions.len() as u16,
            repeat,
            mode,
        })?;
        Ok(())
    }

    pub fn profile(&mut self) -> Result<u8> {
        let response = self.request(encode_config_get()?)?;
        response.require(4)?;
        Ok(response.data[3])
    }

    pub fn set_profile(&mut self, index: u8) -> Result<()> {
        self.request(encode_config_set(index)?)?;
        Ok(())
    }

    pub fn sleep_minutes(&mut self) -> Result<u16> {
        decode_sleep(&self.request(encode_sleep_get()?)?)
    }

    pub fn set_sleep_minutes(&mut self, minutes: u16) -> Result<()> {
        self.request(encode_sleep_set(minutes)?)?;
        Ok(())
    }

    pub fn status(&mut self) -> Result<DeviceStatus> {
        let lighting_areas = self.lighting_status(LightingTarget::All)?;
        let lighting = lighting_areas
            .iter()
            .find(|area| area.index == 0)
            .or_else(|| lighting_areas.first())
            .map(|area| area.lighting.clone())
            .ok_or_else(|| Error::msg("keyboard did not report any lighting areas"))?;
        Ok(DeviceStatus {
            protocol: self.protocol_version()?,
            info: self.device_info()?,
            features: self.device_features()?,
            lighting,
            lighting_areas,
            profile: self.profile().unwrap_or(0),
            sleep_minutes: self.sleep_minutes().unwrap_or(0),
        })
    }
}

fn first_lighting(areas: Vec<LightingBase>) -> LightingBase {
    areas.into_iter().next().unwrap_or(LightingBase {
        area: 0,
        open: false,
        mode: 0,
        luminance: 0,
        speed: 0,
        direction_forward: true,
        select_static_color: 0,
    })
}

// The wire offset addresses individual actions with one byte.
fn validate_macro_length(count: usize) -> Result<()> {
    if count > usize::from(u8::MAX) + 1 {
        return Err(Error::Config(
            "macro exceeds 256 addressable actions".into(),
        ));
    }
    Ok(())
}
