use crate::error::Result;
use crate::hid::HidTransport;
use crate::keyboard::Keyboard;
use crate::protocol::commands::{
    lighting_mode_name, parse_lighting_mode, LightingArea, MATRIX_COLS,
};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Tabs};
use ratatui::Terminal;
use std::io::{self, stdout};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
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
}

struct UiState {
    tab: Tab,
    message: String,
    row: u8,
    col: u8,
    layer: u8,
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
    let mut ui = UiState {
        tab: Tab::Status,
        message: "Tab/Shift-Tab switch panes, arrows move, Enter apply, q quit".into(),
        row: 1,
        col: 0,
        layer: 0,
    };

    loop {
        terminal.draw(|frame| draw(frame, keyboard, &ui))?;
        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Tab => ui.tab = ui.tab.next(),
                    KeyCode::BackTab => ui.tab = ui.tab.prev(),
                    KeyCode::Left => ui.col = ui.col.saturating_sub(1),
                    KeyCode::Right => ui.col = (ui.col + 1).min((MATRIX_COLS - 1) as u8),
                    KeyCode::Up => ui.row = ui.row.saturating_sub(1),
                    KeyCode::Down => ui.row = (ui.row + 1).min(5),
                    KeyCode::Char('o') if ui.tab == Tab::Lighting => {
                        match keyboard.set_lighting_open(true) {
                            Ok(_) => ui.message = "Lighting on".into(),
                            Err(err) => ui.message = err.to_string(),
                        }
                    }
                    KeyCode::Char('f') if ui.tab == Tab::Lighting => {
                        match keyboard.set_lighting_open(false) {
                            Ok(_) => ui.message = "Lighting off".into(),
                            Err(err) => ui.message = err.to_string(),
                        }
                    }
                    KeyCode::Char('+') | KeyCode::Char('=') if ui.tab == Tab::Lighting => {
                        if let Ok(base) = keyboard.lighting(LightingArea::Keyboard) {
                            let next = base.luminance.saturating_add(5).min(100);
                            match keyboard.set_brightness(next) {
                                Ok(_) => ui.message = format!("Brightness {next}"),
                                Err(err) => ui.message = err.to_string(),
                            }
                        }
                    }
                    KeyCode::Char('-') if ui.tab == Tab::Lighting => {
                        if let Ok(base) = keyboard.lighting(LightingArea::Keyboard) {
                            let next = base.luminance.saturating_sub(5);
                            match keyboard.set_brightness(next) {
                                Ok(_) => ui.message = format!("Brightness {next}"),
                                Err(err) => ui.message = err.to_string(),
                            }
                        }
                    }
                    KeyCode::Char('m') if ui.tab == Tab::Lighting => {
                        if let Ok(base) = keyboard.lighting(LightingArea::Keyboard) {
                            let next = if base.mode >= 16 { 0 } else { base.mode + 1 };
                            match keyboard.set_lighting_mode(next) {
                                Ok(_) => {
                                    ui.message =
                                        format!("Mode {next} ({})", lighting_mode_name(next))
                                }
                                Err(err) => ui.message = err.to_string(),
                            }
                        }
                    }
                    KeyCode::Char('r') if ui.tab == Tab::Lighting => {
                        match parse_lighting_mode("rainbow")
                            .and_then(|mode| keyboard.set_lighting_mode(mode))
                        {
                            Ok(_) => ui.message = "Mode rainbow".into(),
                            Err(err) => ui.message = err.to_string(),
                        }
                    }
                    KeyCode::Enter if ui.tab == Tab::Performance => {
                        match keyboard.performance(ui.row, ui.col) {
                            Ok(mut perf) => {
                                perf.mode = if perf.mode == 0 { 1 } else { 0 };
                                match keyboard.set_performance(ui.row, ui.col, &perf) {
                                    Ok(()) => {
                                        ui.message = format!(
                                            "Key {},{} mode {}",
                                            ui.row,
                                            ui.col,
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
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn draw(frame: &mut ratatui::Frame, keyboard: &mut Keyboard<Box<dyn HidTransport>>, ui: &UiState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(frame.area());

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
        Tab::Status => {
            let text = match keyboard.status() {
                Ok(status) => format!(
                    "Protocol {}\nBoard {:08X}  type {}/{}\nFirmware {}\nMagnetic {}  RGB {}  Knob {}\nLighting {}  mode {} ({})  brightness {}  speed {}\nProfile {}  sleep {} min",
                    status.protocol.dotted(),
                    status.info.board_id,
                    status.info.device_type,
                    status.info.sub_type,
                    status.info.app_version,
                    status.features.magnetic,
                    status.features.rgb,
                    status.features.knob,
                    if status.lighting.open { "on" } else { "off" },
                    status.lighting.mode,
                    lighting_mode_name(status.lighting.mode),
                    status.lighting.luminance,
                    status.lighting.speed,
                    status.profile,
                    status.sleep_minutes
                ),
                Err(err) => format!("Unable to read device: {err}"),
            };
            frame.render_widget(
                Paragraph::new(text).block(Block::default().borders(Borders::ALL).title("Device")),
                chunks[1],
            );
        }
        Tab::Lighting => {
            let text = match keyboard.lighting(LightingArea::Keyboard) {
                Ok(base) => format!(
                    "On: {}\nMode: {} ({})\nBrightness: {}\nSpeed: {}\nDirection: {}\nPalette index: {}\n\nKeys: o on, f off, +/- brightness, m next mode, r rainbow",
                    base.open,
                    base.mode,
                    lighting_mode_name(base.mode),
                    base.luminance,
                    base.speed,
                    if base.direction_forward { "forward" } else { "backward" },
                    base.select_static_color
                ),
                Err(err) => err.to_string(),
            };
            frame.render_widget(
                Paragraph::new(text)
                    .block(Block::default().borders(Borders::ALL).title("Lighting")),
                chunks[1],
            );
        }
        Tab::Keymap => {
            let mut items = Vec::new();
            match keyboard.keymap_row(ui.layer, ui.row) {
                Ok(codes) => {
                    for (col, code) in codes.iter().enumerate() {
                        let marker = if col as u8 == ui.col { ">" } else { " " };
                        items.push(ListItem::new(format!(
                            "{marker} r{} c{col:02}  keycode 0x{code:04X}",
                            ui.row
                        )));
                    }
                }
                Err(err) => items.push(ListItem::new(err.to_string())),
            }
            frame.render_widget(
                List::new(items).block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(format!("Keymap layer {} row {}", ui.layer, ui.row)),
                ),
                chunks[1],
            );
        }
        Tab::Macros => {
            let mut items = Vec::new();
            for id in 0..16 {
                match keyboard.macro_mode(id) {
                    Ok(mode) => items.push(ListItem::new(format!(
                        "M{id:02} valid={} actions={} repeat={} mode={}",
                        mode.valid, mode.action_count, mode.repeat, mode.mode
                    ))),
                    Err(err) => items.push(ListItem::new(format!("M{id:02} {err}"))),
                }
            }
            frame.render_widget(
                List::new(items).block(Block::default().borders(Borders::ALL).title("Macros")),
                chunks[1],
            );
        }
        Tab::Performance => {
            let text = match keyboard.performance(ui.row, ui.col) {
                Ok(perf) => format!(
                    "Key row {} col {}\nMode: {}\nActuation: {:.2} mm\nRapid trigger first: {:.2} mm\nRT press: {:.2} mm\nRT release: {:.2} mm\nPress deadzone: {:.2} mm\nRelease deadzone: {:.2} mm\n\nArrows select key, Enter toggles fixed/rapid-trigger",
                    ui.row,
                    ui.col,
                    if perf.mode == 1 { "rapid-trigger" } else { "fixed" },
                    perf.actuation_mm,
                    perf.rt_first_mm,
                    perf.rt_press_mm,
                    perf.rt_release_mm,
                    perf.press_dead_mm,
                    perf.release_dead_mm
                ),
                Err(err) => err.to_string(),
            };
            frame.render_widget(
                Paragraph::new(text)
                    .block(Block::default().borders(Borders::ALL).title("Hall-effect")),
                chunks[1],
            );
        }
    }

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ", Style::default()),
            Span::raw(&ui.message),
        ]))
        .block(Block::default().borders(Borders::ALL).title("Help")),
        chunks[2],
    );
}
