use super::*;
use crate::protocol::{LightingArea, LightingAreaStatus, Rgb, MATRIX_COLS};

#[derive(Default)]
pub(super) struct Lighting {
    areas: Vec<LightingAreaStatus>,
    palette: Vec<Rgb>,
    overrides: Vec<Option<Rgb>>,
    area_error: Option<String>,
    override_error: Option<String>,
    pub(super) input: String,
}

impl Lighting {
    pub(super) fn refresh(&mut self, keyboard: &mut Keyboard<Box<dyn HidTransport>>) {
        self.refresh_areas(keyboard);
        if self.area_error.is_some() {
            return;
        }
        self.palette = keyboard.palette(LightingArea::Keyboard).unwrap_or_default();
        // Avoid repeating timeouts on firmware without custom lighting.
        if self.override_error.is_some() {
            return;
        }
        match keyboard.key_lighting() {
            Ok(keys) => self.overrides = keys,
            Err(err) => {
                self.overrides.clear();
                self.override_error = Some(format!("Overrides unavailable: {err}"));
            }
        }
    }

    pub(super) fn refresh_areas(&mut self, keyboard: &mut Keyboard<Box<dyn HidTransport>>) {
        match keyboard.lighting_status(LightingTarget::All) {
            Ok(areas) => {
                self.areas = areas;
                self.area_error = None;
            }
            Err(err) => {
                self.areas.clear();
                self.area_error = Some(err.to_string());
            }
        }
    }

    fn preview(&self, index: usize) -> Option<Rgb> {
        let base = &self
            .areas
            .iter()
            .find(|a| a.index == LightingArea::Keyboard.as_u8())?
            .lighting;
        if !base.open || base.luminance == 0 {
            return Some(Rgb::default());
        }
        let rgb = self.overrides.get(index).copied().flatten().or_else(|| {
            // Slot zero represents multicolour. Show a still of the palette across the board.
            let slot = match base.select_static_color {
                0 if !self.palette.is_empty() => {
                    (index % MATRIX_COLS + index / MATRIX_COLS) % self.palette.len()
                }
                n => n.checked_sub(1)? as usize,
            };
            self.palette.get(slot).copied()
        })?;
        let scale = |v: u8| (v as u16 * base.luminance.min(100) as u16 / 100) as u8;
        Some(Rgb {
            r: scale(rgb.r),
            g: scale(rgb.g),
            b: scale(rgb.b),
        })
    }

    pub(super) fn style(&self, row: u8, col: u8, focused: bool) -> Style {
        let index = row as usize * MATRIX_COLS + col as usize;
        let mut style = Style::default();
        if let Some(Rgb { r, g, b }) = self.preview(index) {
            let light = 299 * r as u32 + 587 * g as u32 + 114 * b as u32 > 128000;
            style =
                style
                    .bg(Color::Rgb(r, g, b))
                    .fg(if light { Color::Black } else { Color::White });
        }
        if self.overrides.get(index).is_some_and(Option::is_some) {
            style = style.add_modifier(Modifier::BOLD);
        }
        if focused {
            style = style.add_modifier(Modifier::REVERSED | Modifier::UNDERLINED);
        }
        style
    }
}

pub(super) fn adjust_area(
    keyboard: &mut Keyboard<Box<dyn HidTransport>>,
    target: LightingTarget,
    ch: char,
) -> Result<String> {
    match ch {
        'o' | 'f' => {
            keyboard.set_lighting_open_on(target, ch == 'o')?;
            Ok(format!(
                "Lighting {} ({})",
                if ch == 'o' { "on" } else { "off" },
                target.as_arg()
            ))
        }
        'r' => {
            keyboard.set_lighting_mode_on(target, parse_lighting_mode("rainbow")?)?;
            Ok("Mode rainbow".into())
        }
        _ => {
            let areas = keyboard.lighting_status(target)?;
            let base = &areas
                .first()
                .ok_or_else(|| crate::Error::msg("No lighting areas"))?
                .lighting;
            let delta = if matches!(ch, '-' | ',') { -5 } else { 5 };
            match ch {
                'm' => {
                    let mode = if base.mode >= 16 { 0 } else { base.mode + 1 };
                    keyboard.set_lighting_mode_on(target, mode)?;
                    Ok(format!("Mode {mode} ({})", lighting_mode_name(mode)))
                }
                ',' | '.' => {
                    let speed = base.speed.saturating_add_signed(delta).min(100);
                    keyboard.set_lighting_speed_on(target, speed)?;
                    Ok(format!("Speed {speed}"))
                }
                '+' | '=' | '-' => {
                    let brightness = base.luminance.saturating_add_signed(delta).min(100);
                    keyboard.set_brightness_on(target, brightness)?;
                    Ok(format!("Brightness {brightness}"))
                }
                _ => unreachable!(),
            }
        }
    }
}

pub(super) fn apply(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState, clear: bool) {
    let Some(key) = ui.selected_key() else { return };
    let (row, col) = (key.row, key.col);
    let color = if clear {
        None
    } else {
        match Rgb::parse(&ui.lighting.input) {
            Ok(rgb) => Some(rgb),
            Err(_) => {
                ui.message = "Enter six hex digits (RRGGBB)".into();
                return;
            }
        }
    };
    match keyboard.set_key_lighting(row, col, color) {
        Ok(()) => {
            ui.mode = FocusMode::Keyboard;
            ui.lighting.input.clear();
            ui.message = if clear {
                "Override removed"
            } else {
                "Override saved"
            }
            .into();
            ui.lighting.override_error = None;
            ui.lighting.refresh(keyboard);
        }
        Err(err) => ui.message = err.to_string(),
    }
}

pub(super) fn edit(
    keyboard: &mut Keyboard<Box<dyn HidTransport>>,
    ui: &mut UiState,
    code: KeyCode,
) {
    match code {
        KeyCode::Esc => {
            ui.mode = FocusMode::Keyboard;
            ui.message = "Back to keyboard".into();
        }
        KeyCode::Backspace => {
            ui.lighting.input.pop();
        }
        KeyCode::Delete => apply(keyboard, ui, true),
        KeyCode::Enter => apply(keyboard, ui, false),
        KeyCode::Char(c) if c.is_ascii_hexdigit() && ui.lighting.input.len() < 6 => {
            ui.lighting.input.push(c.to_ascii_uppercase());
        }
        _ => {}
    }
}

pub(super) fn draw(frame: &mut ratatui::Frame, ui: &UiState, area: Rect) {
    let lighting = &ui.lighting;
    let chunks = Layout::vertical([
        Constraint::Min(9),
        Constraint::Length(4 + lighting.areas.len() as u16),
    ])
    .split(area);
    let title = format!("Main Keyboard · layer {} · colour preview", ui.layer);
    frame.render_widget(
        VirtualKeyboard { ui }.block(Block::default().borders(Borders::ALL).title(title)),
        chunks[0],
    );
    let mut lines = Vec::new();
    if let Some(key) = ui.selected_key() {
        let index = key.row as usize * MATRIX_COLS + key.col as usize;
        let status = match lighting.overrides.get(index) {
            Some(Some(Rgb { r, g, b })) => format!("override #{r:02X}{g:02X}{b:02X}"),
            Some(None) => "area effect".into(),
            None => "unknown".into(),
        };
        let mut line = format!(
            "{}  r{} c{}  {status}",
            short_label(ui.selected_code()),
            key.row,
            key.col
        );
        if ui.mode == FocusMode::Inspector {
            line.push_str(&format!("   New colour #{:_<6}", lighting.input));
        }
        lines.push(line);
    }
    for area in &lighting.areas {
        let marker = match ui.lighting_target {
            LightingTarget::All => "*",
            LightingTarget::Area(target) if target.as_u8() == area.index => ">",
            _ => " ",
        };
        let base = &area.lighting;
        lines.push(format!(
            "{marker} {:11} {:3}  {:19} brightness {:3}  speed {:3}",
            area.name,
            if base.open { "on" } else { "off" },
            lighting_mode_name(base.mode),
            base.luminance,
            base.speed
        ));
    }
    lines.push(
        lighting
            .area_error
            .as_ref()
            .or(lighting.override_error.as_ref())
            .unwrap_or(&ui.message)
            .to_string(),
    );
    let title = format!(
        "Area: {}  [/] area  o/f on/off  +/- brightness  ,/. speed",
        ui.lighting_target.as_arg()
    );
    frame.render_widget(
        Paragraph::new(lines.join("\n")).block(Block::default().borders(Borders::ALL).title(title)),
        chunks[1],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockTransport;
    use crossterm::event::KeyModifiers;
    use ratatui::{backend::TestBackend, Terminal};

    fn press(kb: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState, code: KeyCode) {
        handle_key(kb, ui, KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
    }

    #[test]
    fn lighting_reads_edits_and_removes_physical_overrides() {
        let mut kb: Keyboard<Box<dyn HidTransport>> = Keyboard::new(Box::new(MockTransport::new()));
        let mut ui = UiState::new(load_layout(&mut kb));
        refresh_keymap(&mut kb, &mut ui);
        let rgb = Rgb::parse("224466").unwrap();
        kb.set_key_lighting(3, 1, Some(rgb)).unwrap();
        press(&mut kb, &mut ui, KeyCode::Tab);
        refresh_panel(&mut kb, &mut ui);
        let mut terminal = Terminal::new(TestBackend::new(MIN_WIDTH, MIN_HEIGHT)).unwrap();
        terminal
            .draw(|frame| super::super::draw(frame, &ui))
            .unwrap();
        let rendered = super::super::tests::buffer_text(&terminal);
        for label in ["override #224466", "speed  20", "decorative1", "Enter RGB"] {
            assert!(rendered.contains(label), "{rendered}");
        }
        assert!(terminal
            .backend()
            .buffer()
            .content
            .iter()
            .any(|cell| cell.bg == Color::Rgb(17, 34, 51)));
        let focus = ui.focus;
        press(&mut kb, &mut ui, KeyCode::Right);
        assert_ne!(focus, ui.focus);
        press(&mut kb, &mut ui, KeyCode::Left);
        assert_eq!(focus, ui.focus);
        for ch in [']', ']', '.', '+', 'm'] {
            press(&mut kb, &mut ui, KeyCode::Char(ch));
        }
        assert_eq!(ui.layer, 0);
        let areas = kb.lighting_status(LightingTarget::All).unwrap();
        assert_eq!(areas[0].lighting.speed, 20);
        let accent = &areas[1].lighting;
        assert_eq!((accent.speed, accent.luminance, accent.mode), (20, 85, 4));
        press(&mut kb, &mut ui, KeyCode::Enter);
        press(&mut kb, &mut ui, KeyCode::Char('f'));
        press(&mut kb, &mut ui, KeyCode::Enter);
        assert_eq!(ui.mode, FocusMode::Inspector);
        assert_eq!(kb.key_lighting().unwrap()[64], Some(rgb));
        for ch in "f00aa".chars() {
            press(&mut kb, &mut ui, KeyCode::Char(ch));
        }
        press(&mut kb, &mut ui, KeyCode::Enter);
        assert_eq!(
            kb.key_lighting().unwrap()[64],
            Some(Rgb::parse("ff00aa").unwrap())
        );
        assert_eq!(ui.mode, FocusMode::Keyboard);
        press(&mut kb, &mut ui, KeyCode::Delete);
        assert_eq!(kb.key_lighting().unwrap()[64], None);
        assert_eq!(ui.lighting.overrides[64], None);
    }
}
