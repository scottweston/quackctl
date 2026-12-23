use crate::error::Result;
use crate::hid::HidTransport;
use crate::protocol::commands::*;
use crate::protocol::Packet;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(1000);
const RETRIES: usize = 3;

pub struct Keyboard<T: HidTransport> {
    transport: T,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub protocol: ProtocolVersion,
    pub info: DeviceInfo,
    pub features: DeviceFeatures,
    pub lighting: LightingBase,
    pub profile: u8,
    pub sleep_minutes: u16,
}

impl<T: HidTransport> Keyboard<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn transport_mut(&mut self) -> &mut T {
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

    pub fn lighting(&mut self, area: LightingArea) -> Result<LightingBase> {
        decode_lighting_base(&self.request(encode_lighting_base_get(area)?)?)
    }

    pub fn set_lighting(&mut self, base: &LightingBase) -> Result<()> {
        self.request(encode_lighting_base_set(base)?)?;
        Ok(())
    }

    pub fn set_lighting_open(&mut self, open: bool) -> Result<LightingBase> {
        let mut base = self.lighting(LightingArea::Keyboard)?;
        base.open = open;
        self.set_lighting(&base)?;
        Ok(base)
    }

    pub fn set_brightness(&mut self, luminance: u8) -> Result<LightingBase> {
        let mut base = self.lighting(LightingArea::Keyboard)?;
        base.luminance = luminance.min(100);
        if luminance > 0 {
            base.open = true;
        }
        self.set_lighting(&base)?;
        Ok(base)
    }

    pub fn set_lighting_mode(&mut self, mode: u8) -> Result<LightingBase> {
        let mut base = self.lighting(LightingArea::Keyboard)?;
        base.mode = mode;
        base.open = true;
        self.set_lighting(&base)?;
        Ok(base)
    }

    pub fn set_lighting_speed(&mut self, speed: u8) -> Result<LightingBase> {
        let mut base = self.lighting(LightingArea::Keyboard)?;
        base.speed = speed.min(100);
        self.set_lighting(&base)?;
        Ok(base)
    }

    pub fn palette(&mut self, area: LightingArea) -> Result<Vec<Rgb>> {
        decode_lighting_palette(&self.request(encode_lighting_palette_get(area)?)?)
    }

    pub fn set_palette(&mut self, area: LightingArea, colors: &[Rgb]) -> Result<()> {
        self.request(encode_lighting_palette_set(area, colors)?)?;
        Ok(())
    }

    pub fn set_color(&mut self, color: Rgb) -> Result<LightingBase> {
        let mut palette = self.palette(LightingArea::Keyboard)?;
        if palette.is_empty() {
            palette = vec![Rgb::default(); PALETTE_LEN];
        }
        palette[0] = color;
        self.set_palette(LightingArea::Keyboard, &palette)?;
        let mut base = self.lighting(LightingArea::Keyboard)?;
        base.select_static_color = 1;
        base.open = true;
        self.set_lighting(&base)?;
        Ok(base)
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
        if next.axis_v2_id == 0 || next.axis == 0 {
            if let Ok(current) = self.performance(row, col) {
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
        }
        self.request(encode_performance_set(row, col, &next)?)?;
        Ok(())
    }

    pub fn macro_mode(&mut self, macro_id: u8) -> Result<MacroMode> {
        decode_macro_mode(&self.request(encode_macro_mode_get(macro_id)?)?)
    }

    pub fn set_macro_mode(&mut self, mode: &MacroMode) -> Result<()> {
        self.request(encode_macro_mode_set(mode)?)?;
        Ok(())
    }

    pub fn macro_actions(&mut self, macro_id: u8) -> Result<Vec<MacroAction>> {
        let mut all = Vec::new();
        let mut offset = 0u8;
        loop {
            let (_, _, page) =
                decode_macro_page(&self.request(encode_macro_get(macro_id, offset)?)?)?;
            if page.is_empty() {
                break;
            }
            let n = page.len();
            all.extend(page);
            if n < 15 {
                break;
            }
            offset = offset.saturating_add(15);
            if offset > 200 {
                break;
            }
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
        let mut offset = 0usize;
        while offset < actions.len() || offset == 0 {
            let end = (offset + 15).min(actions.len());
            let page = if actions.is_empty() {
                &[]
            } else {
                &actions[offset..end]
            };
            self.request(encode_macro_set(macro_id, offset as u8, page)?)?;
            if actions.is_empty() || end == actions.len() {
                break;
            }
            offset = end;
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
        Ok(DeviceStatus {
            protocol: self.protocol_version()?,
            info: self.device_info()?,
            features: self.device_features()?,
            lighting: self.lighting(LightingArea::Keyboard)?,
            profile: self.profile().unwrap_or(0),
            sleep_minutes: self.sleep_minutes().unwrap_or(0),
        })
    }
}
