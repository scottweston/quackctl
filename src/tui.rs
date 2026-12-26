use crate::error::Result;
use crate::hid::HidTransport;
use crate::keyboard::Keyboard;
use crate::keycode::{format_hex, human_name, parse_keycode, short_label};
use crate::layout::{KeyboardLayout, LayoutSource, NavDir, MATRIX_ROWS};
use crate::protocol::commands::{lighting_mode_name, parse_lighting_mode, LightingTarget};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Tabs, Widget};
use ratatui::Terminal;
use std::io::{self, stdout};
use std::time::{Duration, Instant};

const MIN_WIDTH: u16 = 72;
const MIN_HEIGHT: u16 = 22;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Status,
    Lighting,
    Keymap,
    Macros,
    Performance,
}

impl Tab {
    fn all() -> [Tab; 5] {
        [
            Tab::Status,
            Tab::Lighting,
            Tab::Keymap,
            Tab::Macros,
            Tab::Performance,
        ]
    }

    fn title(self) -> &'static str {
        match self {
            Tab::Status => "Status",
            Tab::Lighting => "Lighting",
            Tab::Keymap => "Keymap",
            Tab::Macros => "Macros",
            Tab::Performance => "Hall-effect",
        }
    }

    fn next(self) -> Self {
        match self {
            Tab::Status => Tab::Lighting,
            Tab::Lighting => Tab::Keymap,
            Tab::Keymap => Tab::Macros,
            Tab::Macros => Tab::Performance,
            Tab::Performance => Tab::Status,
        }
    }

    fn prev(self) -> Self {
        match self {
            Tab::Status => Tab::Performance,
            Tab::Lighting => Tab::Status,
            Tab::Keymap => Tab::Lighting,
            Tab::Macros => Tab::Keymap,
            Tab::Performance => Tab::Macros,
        }
    }

    fn uses_keyboard(self) -> bool {
        matches!(self, Tab::Keymap | Tab::Performance)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusMode {
    Keyboard,
    Inspector,
}

#[derive(Clone, Copy)]
enum MacroScan {
    Discover,
    Slot { id: u8, count: u8 },
    Complete,
}

pub(crate) struct UiState {
    pub tab: Tab,
    pub message: String,
    panel: String,
    macro_scan: MacroScan,
    pub layer: u8,
    pub focus: usize,
    pub mode: FocusMode,
    pub remap_input: String,
    pub layout: KeyboardLayout,
    pub keymap: Vec<Vec<u16>>,
    pub lighting_target: LightingTarget,
    pub lighting_targets: Vec<LightingTarget>,
}

impl UiState {
    pub fn new(layout: KeyboardLayout) -> Self {
        let focus = layout.find_index(3, 1).unwrap_or(0);
        Self {
            tab: Tab::Status,
            message: "Ready".into(),
            panel: String::new(),
            macro_scan: MacroScan::Discover,
            layer: 0,
            focus,
            mode: FocusMode::Keyboard,
            remap_input: String::new(),
            layout,
            keymap: Vec::new(),
            lighting_target: LightingTarget::All,
            lighting_targets: vec![LightingTarget::All],
        }
    }

    pub fn cycle_lighting_target(&mut self, delta: isize) {
        if self.lighting_targets.is_empty() {
            self.lighting_target = LightingTarget::All;
            return;
        }
        let current = self
            .lighting_targets
            .iter()
            .position(|target| *target == self.lighting_target)
            .unwrap_or(0) as isize;
        let len = self.lighting_targets.len() as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        self.lighting_target = self.lighting_targets[next];
    }

    pub fn selected_key(&self) -> Option<&crate::layout::PhysicalKey> {
        self.layout.key(self.focus)
    }

    pub fn selected_code(&self) -> u16 {
        self.selected_key()
            .and_then(|key| {
                self.keymap
                    .get(key.row as usize)
                    .and_then(|row| row.get(key.col as usize))
                    .copied()
            })
            .unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventResult {
    Continue,
    Quit,
}

pub fn run(keyboard: &mut Keyboard<Box<dyn HidTransport>>) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let result = event_loop(&mut terminal, keyboard);
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    keyboard: &mut Keyboard<Box<dyn HidTransport>>,
) -> Result<()> {
    let mut ui = UiState::new(load_layout(keyboard));
    refresh_keymap(keyboard, &mut ui);
    refresh_lighting_targets(keyboard, &mut ui);

    let mut refresh_at = Instant::now();
    loop {
        if Instant::now() >= refresh_at {
            refresh_panel(keyboard, &mut ui);
            // Give queued input priority between macro reads.
            refresh_at = if ui.tab == Tab::Macros && !matches!(ui.macro_scan, MacroScan::Complete) {
                Instant::now()
            } else {
                Instant::now() + Duration::from_secs(3)
            };
        }
        terminal.draw(|frame| draw(frame, &ui))?;
        if event::poll(refresh_at.saturating_duration_since(Instant::now()))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                let prev = ui.tab;
                if handle_key(keyboard, &mut ui, key)? == EventResult::Quit {
                    break;
                }
                if prev != ui.tab
                    || matches!(ui.tab, Tab::Lighting | Tab::Performance)
                    || (ui.tab == Tab::Macros && matches!(ui.macro_scan, MacroScan::Discover))
                {
                    refresh_at = Instant::now();
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn load_layout(keyboard: &mut Keyboard<Box<dyn HidTransport>>) -> KeyboardLayout {
    match keyboard.layout_styles(MATRIX_ROWS) {
        Ok(styles) => KeyboardLayout::from_styles(&styles).unwrap_or_else(KeyboardLayout::ok_he_75),
        Err(_) => KeyboardLayout::ok_he_75(),
    }
}

pub(crate) fn refresh_keymap(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState) {
    match keyboard.keymap(ui.layer, MATRIX_ROWS) {
        Ok(map) => ui.keymap = map,
        Err(err) => ui.message = err.to_string(),
    }
}

pub(crate) fn refresh_lighting_targets(
    keyboard: &mut Keyboard<Box<dyn HidTransport>>,
    ui: &mut UiState,
) {
    match keyboard.lighting_areas() {
        Ok(areas) => {
            let mut targets = vec![LightingTarget::All];
            for info in areas {
                if let Ok(area) = info.area() {
                    targets.push(LightingTarget::Area(area));
                }
            }
            ui.lighting_targets = targets;
            if !ui.lighting_targets.contains(&ui.lighting_target) {
                ui.lighting_target = LightingTarget::All;
            }
        }
        Err(err) => ui.message = err.to_string(),
    }
}

pub(crate) fn handle_key(
    keyboard: &mut Keyboard<Box<dyn HidTransport>>,
    ui: &mut UiState,
    key: KeyEvent,
) -> Result<EventResult> {
    if ui.mode == FocusMode::Inspector {
        return handle_inspector_key(keyboard, ui, key);
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => return Ok(EventResult::Quit),
        KeyCode::Tab | KeyCode::BackTab => {
            ui.tab = if key.code == KeyCode::Tab {
                ui.tab.next()
            } else {
                ui.tab.prev()
            };
            ui.mode = FocusMode::Keyboard;
            match ui.tab {
                Tab::Macros => ui.macro_scan = MacroScan::Discover,
                Tab::Lighting => refresh_lighting_targets(keyboard, ui),
                // Hall-effect uses the already loaded keymap for labels.
                Tab::Keymap => refresh_keymap(keyboard, ui),
                _ => {}
            }
        }
        KeyCode::Char('r') if ui.tab == Tab::Macros => ui.macro_scan = MacroScan::Discover,
        KeyCode::Left if ui.tab.uses_keyboard() => {
            ui.focus = ui.layout.move_focus(ui.focus, NavDir::Left);
        }
        KeyCode::Right if ui.tab.uses_keyboard() => {
            ui.focus = ui.layout.move_focus(ui.focus, NavDir::Right);
        }
        KeyCode::Up if ui.tab.uses_keyboard() => {
            ui.focus = ui.layout.move_focus(ui.focus, NavDir::Up);
        }
        KeyCode::Down if ui.tab.uses_keyboard() => {
            ui.focus = ui.layout.move_focus(ui.focus, NavDir::Down);
        }
        KeyCode::Char('[') if ui.tab.uses_keyboard() => {
            ui.layer = ui.layer.saturating_sub(1);
            refresh_keymap(keyboard, ui);
            ui.message = format!("Layer {}", ui.layer);
        }
        KeyCode::Char(']') if ui.tab.uses_keyboard() => {
            ui.layer = ui.layer.saturating_add(1).min(3);
            refresh_keymap(keyboard, ui);
            ui.message = format!("Layer {}", ui.layer);
        }
        KeyCode::Enter if ui.tab.uses_keyboard() => {
            ui.mode = FocusMode::Inspector;
            ui.remap_input.clear();
            if let Some(key) = ui.selected_key() {
                ui.message = format!(
                    "Selected r{} c{}  {}  {}",
                    key.row,
                    key.col,
                    format_hex(ui.selected_code()),
                    human_name(ui.selected_code())
                );
            }
        }
        KeyCode::Char('[') if ui.tab == Tab::Lighting => {
            ui.cycle_lighting_target(-1);
            ui.message = format!("Lighting area {}", ui.lighting_target.as_arg());
        }
        KeyCode::Char(']') if ui.tab == Tab::Lighting => {
            ui.cycle_lighting_target(1);
            ui.message = format!("Lighting area {}", ui.lighting_target.as_arg());
        }
        KeyCode::Char('o') if ui.tab == Tab::Lighting => {
            match keyboard.set_lighting_open_on(ui.lighting_target, true) {
                Ok(_) => ui.message = format!("Lighting on ({})", ui.lighting_target.as_arg()),
                Err(err) => ui.message = err.to_string(),
            }
        }
        KeyCode::Char('f') if ui.tab == Tab::Lighting => {
            match keyboard.set_lighting_open_on(ui.lighting_target, false) {
                Ok(_) => ui.message = format!("Lighting off ({})", ui.lighting_target.as_arg()),
                Err(err) => ui.message = err.to_string(),
            }
        }
        KeyCode::Char('+') | KeyCode::Char('=') if ui.tab == Tab::Lighting => {
            if let Ok(areas) = keyboard.lighting_status(ui.lighting_target) {
                let current = areas
                    .first()
                    .map(|area| area.lighting.luminance)
                    .unwrap_or(0);
                let next = current.saturating_add(5).min(100);
                match keyboard.set_brightness_on(ui.lighting_target, next) {
                    Ok(_) => ui.message = format!("Brightness {next}"),
                    Err(err) => ui.message = err.to_string(),
                }
            }
        }
        KeyCode::Char('-') if ui.tab == Tab::Lighting => {
            if let Ok(areas) = keyboard.lighting_status(ui.lighting_target) {
                let current = areas
                    .first()
                    .map(|area| area.lighting.luminance)
                    .unwrap_or(0);
                let next = current.saturating_sub(5);
                match keyboard.set_brightness_on(ui.lighting_target, next) {
                    Ok(_) => ui.message = format!("Brightness {next}"),
                    Err(err) => ui.message = err.to_string(),
                }
            }
        }
        KeyCode::Char('m') if ui.tab == Tab::Lighting => {
            if let Ok(areas) = keyboard.lighting_status(ui.lighting_target) {
                let current = areas.first().map(|area| area.lighting.mode).unwrap_or(0);
                let next = if current >= 16 { 0 } else { current + 1 };
                match keyboard.set_lighting_mode_on(ui.lighting_target, next) {
                    Ok(_) => ui.message = format!("Mode {next} ({})", lighting_mode_name(next)),
                    Err(err) => ui.message = err.to_string(),
                }
            }
        }
        KeyCode::Char('r') if ui.tab == Tab::Lighting => {
            match parse_lighting_mode("rainbow")
                .and_then(|mode| keyboard.set_lighting_mode_on(ui.lighting_target, mode))
            {
                Ok(_) => ui.message = "Mode rainbow".into(),
                Err(err) => ui.message = err.to_string(),
            }
        }
        KeyCode::Char('t') if ui.tab == Tab::Performance => {
            toggle_rapid_trigger(keyboard, ui);
        }
        _ => {}
    }
    Ok(EventResult::Continue)
}

fn handle_inspector_key(
    keyboard: &mut Keyboard<Box<dyn HidTransport>>,
    ui: &mut UiState,
    key: KeyEvent,
) -> Result<EventResult> {
    match key.code {
        KeyCode::Esc => {
            ui.mode = FocusMode::Keyboard;
            ui.remap_input.clear();
            ui.message = "Back to keyboard".into();
        }
        KeyCode::Char('q') if ui.remap_input.is_empty() && ui.tab != Tab::Keymap => {
            return Ok(EventResult::Quit);
        }
        KeyCode::Backspace => {
            ui.remap_input.pop();
        }
        KeyCode::Enter => {
            if ui.tab == Tab::Keymap {
                apply_remap(keyboard, ui);
            } else if ui.tab == Tab::Performance {
                toggle_rapid_trigger(keyboard, ui);
            }
        }
        KeyCode::Char(ch) if ui.tab == Tab::Keymap && !ch.is_control() => {
            ui.remap_input.push(ch);
        }
        KeyCode::Char('t') if ui.tab == Tab::Performance => {
            toggle_rapid_trigger(keyboard, ui);
        }
        _ => {}
    }
    Ok(EventResult::Continue)
}

fn apply_remap(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState) {
    let Some(selected) = ui.selected_key().cloned() else {
        ui.message = "No key selected".into();
        return;
    };
    if ui.remap_input.trim().is_empty() {
        ui.message = "Type a key name or hex code, then Enter".into();
        return;
    }
    match parse_keycode(&ui.remap_input) {
        Ok(code) => match keyboard.set_key(ui.layer, selected.row, selected.col, code) {
            Ok(()) => {
                refresh_keymap(keyboard, ui);
                ui.message = format!(
                    "Set r{} c{} to {} ({})",
                    selected.row,
                    selected.col,
                    format_hex(code),
                    human_name(code)
                );
                ui.remap_input.clear();
            }
            Err(err) => ui.message = err.to_string(),
        },
        Err(err) => ui.message = err.to_string(),
    }
}

fn toggle_rapid_trigger(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState) {
    let Some(selected) = ui.selected_key() else {
        return;
    };
    match keyboard.performance(selected.row, selected.col) {
        Ok(mut perf) => {
            perf.mode = if perf.mode == 0 { 1 } else { 0 };
            match keyboard.set_performance(selected.row, selected.col, &perf) {
                Ok(()) => {
                    ui.message = format!(
                        "Key {},{} mode {}",
                        selected.row,
                        selected.col,
                        if perf.mode == 1 {
                            "rapid-trigger"
                        } else {
                            "fixed"
                        }
                    )
                }
                Err(err) => ui.message = err.to_string(),
            }
        }
        Err(err) => ui.message = err.to_string(),
    }
}

fn refresh_panel(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState) {
    ui.panel = match ui.tab {
        Tab::Status => read_status(keyboard),
        Tab::Lighting => read_lighting(keyboard, ui),
        Tab::Macros => return advance_macros(keyboard, ui),
        Tab::Performance => read_performance(keyboard, ui),
        Tab::Keymap => String::new(),
    };
}

pub(crate) fn draw(frame: &mut ratatui::Frame, ui: &UiState) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        let notice = format!(
            "Terminal too small for the virtual keyboard.\nNeed at least {MIN_WIDTH}x{MIN_HEIGHT}, currently {}x{}.\nResize the window, or use the keymap CLI.\n\nq quit",
            area.width, area.height
        );
        frame.render_widget(
            Paragraph::new(notice).block(Block::default().borders(Borders::ALL).title("quackctl")),
            area,
        );
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    let titles: Vec<Line> = Tab::all()
        .iter()
        .map(|tab| Line::from(tab.title()))
        .collect();
    let index = Tab::all().iter().position(|t| *t == ui.tab).unwrap_or(0);
    let tabs = Tabs::new(titles)
        .select(index)
        .block(Block::default().borders(Borders::ALL).title("quackctl"))
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        );
    frame.render_widget(tabs, chunks[0]);

    match ui.tab {
        Tab::Keymap => draw_keymap(frame, ui, chunks[1]),
        Tab::Performance => draw_performance(frame, ui, chunks[1]),
        tab => {
            let title = if tab == Tab::Status {
                "Device"
            } else {
                tab.title()
            };
            frame.render_widget(
                Paragraph::new(ui.panel.as_str())
                    .block(Block::default().borders(Borders::ALL).title(title)),
                chunks[1],
            );
        }
    }

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ", Style::default()),
            Span::raw(help_text(ui)),
        ]))
        .block(Block::default().borders(Borders::ALL).title("Help")),
        chunks[2],
    );
}

fn help_text(ui: &UiState) -> String {
    if ui.mode == FocusMode::Inspector {
        if ui.tab == Tab::Keymap {
            return format!(
                "{}  |  type name or hex, Enter apply, Esc back, Backspace edit",
                ui.message
            );
        }
        return format!("{}  |  t/Enter toggle RT, Esc back, q quit", ui.message);
    }
    match ui.tab {
        Tab::Macros => "r reload macros, Tab/Shift-Tab panes, q quit".into(),
        Tab::Lighting => format!(
            "{}  |  [/] area, o on, f off, +/- brightness, m mode, r rainbow, Tab panes, q quit",
            ui.message
        ),
        Tab::Keymap => format!(
            "{}  |  arrows move, Enter inspect, [/] layer, q quit",
            ui.message
        ),
        Tab::Performance => format!(
            "{}  |  arrows move, Enter inspect, t RT, q quit",
            ui.message
        ),
        _ => format!("{}  |  Tab/Shift-Tab panes, q quit", ui.message),
    }
}

fn read_status(keyboard: &mut Keyboard<Box<dyn HidTransport>>) -> String {
    match keyboard.status() {
        Ok(status) => format!(
            "Protocol {}\nBoard {:08X}  type {}/{}\nFirmware {}\nMagnetic {}  RGB {}  Knob {}\n{}\nProfile {}  sleep {} min",
            status.protocol.dotted(),
            status.info.board_id,
            status.info.device_type,
            status.info.sub_type,
            status.info.app_version,
            status.features.magnetic,
            status.features.rgb,
            status.features.knob,
            format_lighting_areas(&status.lighting_areas),
            status.profile,
            status.sleep_minutes
        ),
        Err(err) => format!("Unable to read device: {err}"),
    }
}

fn format_lighting_areas(areas: &[crate::protocol::commands::LightingAreaStatus]) -> String {
    if areas.is_empty() {
        return "Lighting: none reported".into();
    }
    areas
        .iter()
        .map(|area| {
            format!(
                "{} ({}) {}  mode {} ({})  brightness {}  speed {}",
                area.name,
                area.label,
                if area.lighting.open { "on" } else { "off" },
                area.lighting.mode,
                lighting_mode_name(area.lighting.mode),
                area.lighting.luminance,
                area.lighting.speed
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn read_lighting(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &UiState) -> String {
    match keyboard.lighting_status(LightingTarget::All) {
        Ok(areas) => {
            let selected = ui.lighting_target.as_arg();
            let mut lines = vec![format!("Selected: {selected}"), "Areas:".into()];
            for area in &areas {
                let marker = match ui.lighting_target {
                    LightingTarget::All => "*",
                    LightingTarget::Area(target) if target.as_u8() == area.index => ">",
                    _ => " ",
                };
                lines.push(format!(
                    "{marker} {} ({}) index={}  on={}  mode={} ({})  brightness={}  speed={}  {}x{}",
                    area.name,
                    area.label,
                    area.index,
                    area.lighting.open,
                    area.lighting.mode,
                    lighting_mode_name(area.lighting.mode),
                    area.lighting.luminance,
                    area.lighting.speed,
                    area.rows,
                    area.cols
                ));
            }
            lines.push(String::new());
            lines.push(
                "Keys: [/] select area, o on, f off, +/- brightness, m next mode, r rainbow".into(),
            );
            lines.join("\n")
        }
        Err(err) => err.to_string(),
    }
}

/// Read at most one report before returning to the input loop. Leave a
/// completed or failed scan alone until the user re-enters or requests reload.
fn advance_macros(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &mut UiState) {
    use MacroScan::*;
    ui.macro_scan = match ui.macro_scan {
        Discover => {
            // Older firmware may omit the space query. Limit fallback probing
            // to the known macro keycodes and stop at the first missing reply.
            let count = keyboard.preview_macro_count().unwrap_or(16);
            if count == 0 {
                ui.panel = "No macro slots reported".into();
                Complete
            } else {
                ui.panel = "Reading macros…".into();
                Slot { id: 0, count }
            }
        }
        Slot { id, count } => {
            if id == 0 {
                ui.panel.clear();
            } else {
                ui.panel.push('\n');
            }
            match keyboard.preview_macro_mode(id) {
                Ok(mode) => {
                    ui.panel.push_str(&format!(
                        "M{id:02} valid={} actions={} repeat={} mode={}",
                        mode.valid, mode.action_count, mode.repeat, mode.mode
                    ));
                    if id + 1 < count {
                        Slot { id: id + 1, count }
                    } else {
                        Complete
                    }
                }
                Err(err) => {
                    ui.panel.push_str(&format!("M{id:02} {err}"));
                    Complete
                }
            }
        }
        Complete => Complete,
    };
}

fn draw_keymap(frame: &mut ratatui::Frame, ui: &UiState, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(6)])
        .split(area);
    let source = match ui.layout.source {
        LayoutSource::Device => "device geometry",
        LayoutSource::Fallback => "built-in OK-HE-75 layout",
    };
    let title = format!("OK-HE-75  layer {}  ({source})", ui.layer);
    frame.render_widget(
        VirtualKeyboard { ui }.block(Block::default().borders(Borders::ALL).title(title)),
        chunks[0],
    );
    frame.render_widget(inspector_paragraph(ui, false), chunks[1]);
}

fn draw_performance(frame: &mut ratatui::Frame, ui: &UiState, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(7)])
        .split(area);
    frame.render_widget(
        VirtualKeyboard { ui }.block(
            Block::default()
                .borders(Borders::ALL)
                .title("OK-HE-75  Hall-effect"),
        ),
        chunks[0],
    );
    frame.render_widget(
        Paragraph::new(ui.panel.as_str())
            .block(Block::default().borders(Borders::ALL).title("Selected key")),
        chunks[1],
    );
}

fn read_performance(keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &UiState) -> String {
    match ui.selected_key() {
        Some(key) => match keyboard.preview_performance(key.row, key.col) {
            Ok(perf) => format!(
                "Key {}  r{} c{}  layer {}\nKeycode {}  {}\nMode: {}\nActuation: {:.2} mm   RT press: {:.2} mm   RT release: {:.2} mm\nPress deadzone: {:.2} mm   Release deadzone: {:.2} mm",
                short_label(ui.selected_code()),
                key.row,
                key.col,
                ui.layer,
                format_hex(ui.selected_code()),
                human_name(ui.selected_code()),
                if perf.mode == 1 { "rapid-trigger" } else { "fixed" },
                perf.actuation_mm,
                perf.rt_press_mm,
                perf.rt_release_mm,
                perf.press_dead_mm,
                perf.release_dead_mm
            ),
            Err(err) => err.to_string(),
        },
        None => "No key selected".into(),
    }
}

fn inspector_paragraph(ui: &UiState, _performance: bool) -> Paragraph<'_> {
    let text = match ui.selected_key() {
        Some(key) => {
            let code = ui.selected_code();
            let remap = if ui.mode == FocusMode::Inspector {
                format!("Remap: {}_", ui.remap_input)
            } else {
                "Press Enter to inspect and remap this key".into()
            };
            format!(
                "Matrix r{} c{}    Layer {}\nKeycode {}    {}\n{}",
                key.row,
                key.col,
                ui.layer,
                format_hex(code),
                human_name(code),
                remap
            )
        }
        None => "No key selected".into(),
    };
    Paragraph::new(text).block(
        Block::default()
            .borders(Borders::ALL)
            .title("Key inspector"),
    )
}

struct VirtualKeyboard<'a> {
    ui: &'a UiState,
}

impl<'a> VirtualKeyboard<'a> {
    fn block(self, block: Block<'static>) -> VirtualKeyboardBlock<'a> {
        VirtualKeyboardBlock { inner: self, block }
    }
}

struct VirtualKeyboardBlock<'a> {
    inner: VirtualKeyboard<'a>,
    block: Block<'static>,
}

impl Widget for VirtualKeyboardBlock<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let inner = self.block.inner(area);
        self.block.render(area, buf);
        render_keys(self.inner.ui, inner, buf);
    }
}

fn render_keys(ui: &UiState, area: Rect, buf: &mut Buffer) {
    if area.width < 8 || area.height < 4 {
        return;
    }
    let width_units = ui.layout.width_units().max(1.0);
    let height_units = ui.layout.height_units().max(1.0);
    let unit_w = ((area.width as f32) / width_units).floor().max(3.0) as u16;
    let unit_h = if area.height as f32 >= height_units * 3.0 {
        3
    } else if area.height as f32 >= height_units * 2.0 {
        2
    } else {
        1
    };
    let used_w = (width_units * unit_w as f32).ceil() as u16;
    let used_h = (height_units * unit_h as f32).ceil() as u16;
    let origin_x = area.x + area.width.saturating_sub(used_w) / 2;
    let origin_y = area.y + area.height.saturating_sub(used_h.min(area.height)) / 2;

    for (index, key) in ui.layout.keys.iter().enumerate() {
        let x = origin_x + (key.x * unit_w as f32).round() as u16;
        let y = origin_y + (key.y * unit_h as f32).round() as u16;
        let w = ((key.w * unit_w as f32).round() as u16).max(3);
        let h = ((key.h * unit_h as f32).round() as u16).max(1);
        if x >= area.x + area.width || y >= area.y + area.height {
            continue;
        }
        let code = ui
            .keymap
            .get(key.row as usize)
            .and_then(|row| row.get(key.col as usize))
            .copied()
            .unwrap_or(key.default_code);
        let mut label = if key.kind == crate::layout::KeyKind::Knob {
            "Knob".to_string()
        } else {
            short_label(code)
        };
        let inset = if h > 1 { 2 } else { 0 };
        let max_label = w.saturating_sub(inset).max(1) as usize;
        label = fit_label(&label, max_label);
        let style = if index == ui.focus {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else if key.kind == crate::layout::KeyKind::Knob {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::White)
        };
        paint_key(
            buf,
            area,
            Rect {
                x,
                y,
                width: w,
                height: h,
            },
            &label,
            style,
        );
    }
}

fn fit_label(label: &str, max: usize) -> String {
    if label.chars().count() <= max {
        return label.to_string();
    }
    let shorter = match label {
        "Knob" => "Vol",
        "PgUp" => "PUp",
        "PgDn" => "PDn",
        "Ctrl" => "Ctl",
        "Shift" => "Sft",
        "Space" => "Spc",
        "Bksp" => "Bks",
        "Caps" => "Cap",
        "Enter" => "Ent",
        other => other,
    };
    shorter.chars().take(max).collect()
}

fn paint_key(buf: &mut Buffer, area: Rect, rect: Rect, label: &str, style: Style) {
    let max_x = area.x + area.width;
    let max_y = area.y + area.height;
    for dy in 0..rect.height {
        for dx in 0..rect.width {
            let cx = rect.x + dx;
            let cy = rect.y + dy;
            if cx >= max_x || cy >= max_y || cx < area.x || cy < area.y {
                continue;
            }
            let cell = &mut buf[(cx, cy)];
            cell.set_style(style);
            let ch = if rect.height > 1 {
                let left = dx == 0;
                let right = dx + 1 == rect.width;
                let top = dy == 0;
                let bottom = dy + 1 == rect.height;
                match (top, bottom, left, right) {
                    (true, _, true, _) => "┌",
                    (true, _, _, true) => "┐",
                    (_, true, true, _) => "└",
                    (_, true, _, true) => "┘",
                    (true, _, _, _) | (_, true, _, _) => "─",
                    (_, _, true, _) | (_, _, _, true) => "│",
                    _ => " ",
                }
            } else {
                " "
            };
            cell.set_symbol(ch);
        }
    }
    let label_y = if rect.height >= 3 {
        rect.y + rect.height / 2
    } else {
        rect.y
    };
    let inset = if rect.height > 1 { 1 } else { 0 };
    let inner = rect.width.saturating_sub(inset * 2);
    let pad = inset + inner.saturating_sub(label.chars().count() as u16) / 2;
    for (i, ch) in label.chars().enumerate() {
        let cx = rect.x + pad + i as u16;
        if cx >= rect.x + rect.width.saturating_sub(inset) || cx >= max_x || label_y >= max_y {
            break;
        }
        if cx < area.x || label_y < area.y {
            continue;
        }
        buf[(cx, label_y)]
            .set_symbol(&ch.to_string())
            .set_style(style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Keyboard, MockTransport};
    use crossterm::event::{KeyEvent, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn mock_keyboard() -> Keyboard<Box<dyn HidTransport>> {
        Keyboard::new(Box::new(MockTransport::new()))
    }

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol().to_string())
            .collect()
    }

    #[test]
    fn mock_layout_loads_from_device_geometry() {
        let mut kb = mock_keyboard();
        let layout = load_layout(&mut kb);
        assert_eq!(layout.source, LayoutSource::Device);
        assert!(layout.keys.len() >= 80);
        assert!(layout.find_index(5, 3).is_some());
    }

    #[test]
    fn keymap_navigation_and_inspector_round_trip() {
        let mut kb = mock_keyboard();
        let mut ui = UiState::new(load_layout(&mut kb));
        ui.tab = Tab::Keymap;
        refresh_keymap(&mut kb, &mut ui);
        ui.focus = ui.layout.find_index(3, 1).unwrap();
        assert_eq!(human_name(ui.selected_code()), "A");
        assert_eq!(format_hex(ui.selected_code()), "0x0004");

        handle_key(&mut kb, &mut ui, press(KeyCode::Right)).unwrap();
        assert_eq!(human_name(ui.selected_code()), "S");

        handle_key(&mut kb, &mut ui, press(KeyCode::Enter)).unwrap();
        assert_eq!(ui.mode, FocusMode::Inspector);

        for ch in "Mute".chars() {
            handle_key(&mut kb, &mut ui, press(KeyCode::Char(ch))).unwrap();
        }
        handle_key(&mut kb, &mut ui, press(KeyCode::Enter)).unwrap();
        assert_eq!(ui.selected_code(), 0x20E2);
        assert_eq!(human_name(ui.selected_code()), "Mute");

        handle_key(&mut kb, &mut ui, press(KeyCode::Esc)).unwrap();
        assert_eq!(ui.mode, FocusMode::Keyboard);
        assert_eq!(
            handle_key(&mut kb, &mut ui, press(KeyCode::Char('q'))).unwrap(),
            EventResult::Quit
        );
    }

    #[test]
    fn hex_remap_and_escape_returns_to_keyboard() {
        let mut kb = mock_keyboard();
        let mut ui = UiState::new(load_layout(&mut kb));
        ui.tab = Tab::Keymap;
        refresh_keymap(&mut kb, &mut ui);
        ui.focus = ui.layout.find_index(0, 0).unwrap();
        handle_key(&mut kb, &mut ui, press(KeyCode::Enter)).unwrap();
        for ch in "0x002C".chars() {
            handle_key(&mut kb, &mut ui, press(KeyCode::Char(ch))).unwrap();
        }
        handle_key(&mut kb, &mut ui, press(KeyCode::Enter)).unwrap();
        assert_eq!(kb.keymap_row(0, 0).unwrap()[0], 0x002C);
        handle_key(&mut kb, &mut ui, press(KeyCode::Esc)).unwrap();
        assert_eq!(ui.mode, FocusMode::Keyboard);
    }

    #[test]
    fn renders_virtual_keyboard_and_small_terminal_notice() {
        let mut kb = mock_keyboard();
        let mut ui = UiState::new(load_layout(&mut kb));
        ui.tab = Tab::Keymap;
        refresh_keymap(&mut kb, &mut ui);

        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| draw(frame, &ui)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Esc"), "{text}");
        assert!(text.contains("Space"), "{text}");
        assert!(text.contains("Key inspector"), "{text}");
        assert!(text.contains("0x0004"), "{text}");
        assert!(text.contains('A'), "{text}");

        let mut standard = Terminal::new(TestBackend::new(80, 24)).unwrap();
        standard.draw(|frame| draw(frame, &ui)).unwrap();
        let standard_text = buffer_text(&standard);
        assert!(standard_text.contains("Esc"), "{standard_text}");
        assert!(standard_text.contains("0x0004"), "{standard_text}");
        assert!(
            !standard_text.contains("Terminal too small"),
            "{standard_text}"
        );

        let mut small = Terminal::new(TestBackend::new(40, 12)).unwrap();
        small.draw(|frame| draw(frame, &ui)).unwrap();
        let notice = buffer_text(&small);
        assert!(notice.contains("Terminal too small"), "{notice}");
    }

    // Model a board with eight slots. Some firmware may advertise more
    // slots than it answers, or ignore the discovery request altogether.
    struct EightSlots {
        mock: MockTransport,
        discovery: bool,
        writes: std::sync::Arc<std::sync::Mutex<Vec<[u8; 3]>>>,
    }

    impl HidTransport for EightSlots {
        fn write_report(&mut self, p: &crate::protocol::Packet) -> Result<()> {
            let header = [p.data[0], p.data[1], p.data[2]];
            self.writes.lock().unwrap().push(header);
            match header {
                [2, 14, _] if !self.discovery => Ok(()),
                [7, 1, id] if id >= 8 => Ok(()),
                _ => self.mock.write_report(p),
            }
        }
        fn read_report(&mut self, timeout: Duration) -> Result<Option<crate::protocol::Packet>> {
            assert!(timeout <= Duration::from_millis(100));
            self.mock.read_report(timeout)
        }
    }

    #[test]
    fn macro_scan_respects_capacity_and_never_polls_a_timeout_again_while_idle() {
        for (discovery, reported, reads) in
            [(true, 8, 8), (true, 16, 9), (false, 16, 9), (true, 0, 0)]
        {
            let mut mock = MockTransport::new();
            mock.macro_modes.truncate(reported);
            let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let mut kb: Keyboard<Box<dyn HidTransport>> = Keyboard::new(Box::new(EightSlots {
                mock,
                discovery,
                writes: writes.clone(),
            }));
            let mut ui = UiState::new(KeyboardLayout::ok_he_75());
            ui.tab = Tab::Keymap;
            handle_key(&mut kb, &mut ui, press(KeyCode::Tab)).unwrap();
            for _ in 0..24 {
                let before = writes.lock().unwrap().len();
                refresh_panel(&mut kb, &mut ui);
                assert!(writes.lock().unwrap().len() <= before + 1);
            }
            let mut expected = vec![[2, 14, 0]];
            expected.extend((0..reads).map(|id| [7, 1, id]));
            assert_eq!(*writes.lock().unwrap(), expected);
            assert_eq!(ui.panel.contains("M07"), reported > 0);
            assert_eq!(ui.panel.contains("M08"), reads == 9);
            handle_key(&mut kb, &mut ui, press(KeyCode::Char('r'))).unwrap();
            refresh_panel(&mut kb, &mut ui);
            assert_eq!(writes.lock().unwrap().last(), Some(&[2, 14, 0]));
        }
    }

    #[test]
    fn tab_interrupts_macro_scan_without_reloading_keymap() {
        let writes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut kb: Keyboard<Box<dyn HidTransport>> = Keyboard::new(Box::new(EightSlots {
            mock: MockTransport::new(),
            discovery: true,
            writes: writes.clone(),
        }));
        let mut ui = UiState::new(KeyboardLayout::ok_he_75());
        ui.tab = Tab::Macros;
        refresh_panel(&mut kb, &mut ui);
        refresh_panel(&mut kb, &mut ui);
        handle_key(&mut kb, &mut ui, press(KeyCode::Tab)).unwrap();
        refresh_panel(&mut kb, &mut ui);
        assert!(ui.tab == Tab::Performance);
        assert!(ui.panel.contains("Actuation"));
        assert_eq!(
            *writes.lock().unwrap(),
            vec![
                [2, 14, 0],
                [7, 1, 0],
                [4, 1, ui.selected_key().unwrap().row]
            ]
        );
    }

    #[test]
    fn lighting_and_macros_tabs_still_render() {
        let mut kb = mock_keyboard();
        let mut ui = UiState::new(load_layout(&mut kb));
        ui.tab = Tab::Lighting;
        refresh_panel(&mut kb, &mut ui);
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| draw(frame, &ui)).unwrap();
        let lighting = buffer_text(&terminal);
        assert!(lighting.contains("brightness"), "{lighting}");
        assert!(lighting.contains("decorative1"), "{lighting}");
        assert!(lighting.contains("Main Keyboard"), "{lighting}");

        ui.tab = Tab::Macros;
        refresh_panel(&mut kb, &mut ui);
        refresh_panel(&mut kb, &mut ui);
        terminal.draw(|frame| draw(frame, &ui)).unwrap();
        assert!(buffer_text(&terminal).contains("M00"));
    }
}
