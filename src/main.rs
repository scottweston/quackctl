use anyhow::Result;
use clap::{Parser, Subcommand};
use quackctl::config::{
    load_app_config, load_full_config, parse_toml_file, FullConfig, KeymapConfig, LightingConfig,
    MacroFile, PerformanceFile,
};
use quackctl::daemon::{reconnecting_state, serve};
use quackctl::hid::{format_device_line, list_candidates, list_known_vid_interfaces};
use quackctl::protocol::commands::{
    lighting_mode_name, parse_lighting_mode, LightingAreaStatus, LightingTarget, Rgb,
};
use quackctl::{open_keyboard, Keyboard};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "quackctl",
    version = env!("QUACKCTL_VERSION"),
    about = "Offline control for the Ducky OK-HE-75"
)]
struct Cli {
    /// Use the in-memory mock keyboard (no hardware required)
    #[arg(long, global = true, env = "QUACKCTL_MOCK")]
    mock: bool,

    /// Optional config file (defaults to ~/.config/quackctl/config.toml)
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// List matching HID interfaces
    Devices {
        /// Print every HID interface for known vendor IDs, including collections
        /// that are not selected as the vendor control interface
        #[arg(long, visible_alias = "verbose")]
        all: bool,
    },
    /// Show protocol, firmware, lighting, and profile status
    Info,
    /// Lighting controls
    Lighting {
        #[command(subcommand)]
        command: LightingCmd,
    },
    /// Apply a keymap file (TOML or JSON)
    Keymap {
        #[command(subcommand)]
        command: KeymapCmd,
    },
    /// Apply a macro file (TOML or JSON)
    Macro {
        #[command(subcommand)]
        command: MacroCmd,
    },
    /// Hall-effect actuation / rapid trigger
    Perf {
        #[command(subcommand)]
        command: PerfCmd,
    },
    /// Apply a combined config file
    Apply { path: PathBuf },
    /// Interactive terminal UI
    Tui,
    /// HTTP webhook daemon for Home Assistant
    Daemon {
        #[arg(long)]
        bind: Option<String>,
        #[arg(long)]
        token: Option<String>,
    },
}

#[derive(clap::Args, Debug, Clone)]
struct AreaArg {
    /// Lighting area: `all` (default), index (`0`, `1`), or name (`main`, `decorative1`)
    #[arg(long, short = 'a', default_value = "all")]
    area: String,
}

#[derive(Subcommand, Debug)]
enum LightingCmd {
    Status {
        #[command(flatten)]
        area: AreaArg,
    },
    On {
        #[command(flatten)]
        area: AreaArg,
    },
    Off {
        #[command(flatten)]
        area: AreaArg,
    },
    Brightness {
        value: u8,
        #[command(flatten)]
        area: AreaArg,
    },
    Mode {
        value: String,
        #[command(flatten)]
        area: AreaArg,
    },
    Speed {
        value: u8,
        #[command(flatten)]
        area: AreaArg,
    },
    Color {
        value: String,
        #[command(flatten)]
        area: AreaArg,
    },
    Sleep {
        minutes: Option<u16>,
    },
}

#[derive(Subcommand, Debug)]
enum KeymapCmd {
    Dump {
        #[arg(long, default_value_t = 0)]
        layer: u8,
        #[arg(long, default_value_t = 6)]
        rows: u8,
    },
    Apply {
        path: PathBuf,
    },
    Set {
        row: u8,
        col: u8,
        keycode: u16,
        #[arg(long, default_value_t = 0)]
        layer: u8,
    },
}

#[derive(Subcommand, Debug)]
enum MacroCmd {
    Dump { id: u8 },
    Apply { path: PathBuf },
}

#[derive(Subcommand, Debug)]
enum PerfCmd {
    Get {
        row: u8,
        col: u8,
    },
    Set {
        row: u8,
        col: u8,
        #[arg(long)]
        actuation: Option<f32>,
        #[arg(long)]
        rapid_trigger: bool,
        #[arg(long)]
        rt_press: Option<f32>,
        #[arg(long)]
        rt_release: Option<f32>,
    },
    Apply {
        path: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let app_cfg = load_app_config(cli.config.as_deref())?;
    let mock = cli.mock || app_cfg.device.mock;

    match cli.command {
        Commands::Devices { all } => {
            if mock {
                println!("mock\tMOCK:0000\tDucky OK-HE mock");
                return Ok(());
            }
            if all {
                let devices = list_known_vid_interfaces()?;
                if devices.is_empty() {
                    println!("No HID interfaces found for known vendor IDs.");
                }
                for d in devices {
                    println!("{}", format_device_line(&d, true));
                }
            } else {
                let devices = list_candidates()?;
                if devices.is_empty() {
                    println!("No matching HID interfaces found.");
                    println!(
                        "If the keyboard is plugged in, run `quackctl devices --all` to dump VID, PID, interface, usage page, usage, path, and product for every interface of known vendor IDs."
                    );
                }
                for d in devices {
                    println!("{}", format_device_line(&d, false));
                }
            }
        }
        Commands::Info => {
            let mut kb = open_keyboard(mock)?;
            let status = kb.status()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        Commands::Lighting { command } => {
            let mut kb = open_keyboard(mock)?;
            handle_lighting(&mut kb, command)?;
        }
        Commands::Keymap { command } => {
            let mut kb = open_keyboard(mock)?;
            handle_keymap(&mut kb, command)?;
        }
        Commands::Macro { command } => {
            let mut kb = open_keyboard(mock)?;
            handle_macro(&mut kb, command)?;
        }
        Commands::Perf { command } => {
            let mut kb = open_keyboard(mock)?;
            handle_perf(&mut kb, command)?;
        }
        Commands::Apply { path } => {
            let mut kb = open_keyboard(mock)?;
            let cfg = load_full_config(&path)?;
            apply_full(&mut kb, cfg)?;
            println!("Applied {}", path.display());
        }
        Commands::Tui => {
            let mut kb = open_keyboard(mock)?;
            quackctl::tui::run(&mut kb)?;
        }
        Commands::Daemon { bind, token } => {
            let mut daemon_cfg = app_cfg.daemon;
            if let Some(bind) = bind {
                daemon_cfg.bind = bind;
            }
            if let Some(token) = token {
                daemon_cfg.token = Some(token);
            }
            let state = reconnecting_state(&daemon_cfg, move || open_keyboard(mock));
            serve(state, &daemon_cfg.bind).await?;
        }
    }
    Ok(())
}

fn parse_area_arg(area: &AreaArg) -> Result<LightingTarget> {
    LightingTarget::parse(&area.area).map_err(Into::into)
}

fn print_lighting_status(areas: &[LightingAreaStatus]) {
    for area in areas {
        let base = &area.lighting;
        println!(
            "{} ({}) index={} on={} mode={} ({}) brightness={} speed={} color_index={} size={}x{}",
            area.name,
            area.label,
            area.index,
            base.open,
            base.mode,
            lighting_mode_name(base.mode),
            base.luminance,
            base.speed,
            base.select_static_color,
            area.rows,
            area.cols
        );
    }
}

fn handle_lighting(
    kb: &mut Keyboard<Box<dyn quackctl::HidTransport>>,
    command: LightingCmd,
) -> Result<()> {
    match command {
        LightingCmd::Status { area } => {
            let target = parse_area_arg(&area)?;
            print_lighting_status(&kb.lighting_status(target)?);
        }
        LightingCmd::On { area } => {
            let target = parse_area_arg(&area)?;
            kb.set_lighting_open_on(target, true)?;
            println!("lighting on ({})", target.as_arg());
        }
        LightingCmd::Off { area } => {
            let target = parse_area_arg(&area)?;
            kb.set_lighting_open_on(target, false)?;
            println!("lighting off ({})", target.as_arg());
        }
        LightingCmd::Brightness { value, area } => {
            let target = parse_area_arg(&area)?;
            kb.set_brightness_on(target, value)?;
            println!("brightness {value} ({})", target.as_arg());
        }
        LightingCmd::Mode { value, area } => {
            let target = parse_area_arg(&area)?;
            let mode = parse_lighting_mode(&value)?;
            kb.set_lighting_mode_on(target, mode)?;
            println!(
                "mode {mode} ({}) ({})",
                lighting_mode_name(mode),
                target.as_arg()
            );
        }
        LightingCmd::Speed { value, area } => {
            let target = parse_area_arg(&area)?;
            kb.set_lighting_speed_on(target, value)?;
            println!("speed {value} ({})", target.as_arg());
        }
        LightingCmd::Color { value, area } => {
            let target = parse_area_arg(&area)?;
            kb.set_color_on(target, Rgb::parse(&value)?)?;
            println!("color {value} ({})", target.as_arg());
        }
        LightingCmd::Sleep { minutes } => {
            if let Some(minutes) = minutes {
                kb.set_sleep_minutes(minutes)?;
                println!("sleep {minutes} min");
            } else {
                println!("sleep {} min", kb.sleep_minutes()?);
            }
        }
    }
    Ok(())
}

fn handle_keymap(
    kb: &mut Keyboard<Box<dyn quackctl::HidTransport>>,
    command: KeymapCmd,
) -> Result<()> {
    match command {
        KeymapCmd::Dump { layer, rows } => {
            let mut map = KeymapConfig {
                layer,
                keys: Vec::new(),
            };
            for row in 0..rows {
                for (col, keycode) in kb.keymap_row(layer, row)?.into_iter().enumerate() {
                    map.keys.push(quackctl::config::KeyRemap {
                        row,
                        col: col as u8,
                        keycode,
                    });
                }
            }
            println!("{}", serde_json::to_string_pretty(&map)?);
        }
        KeymapCmd::Apply { path } => {
            let cfg: KeymapConfig = if path.extension().and_then(|s| s.to_str()) == Some("json") {
                serde_json::from_str(&std::fs::read_to_string(&path)?)?
            } else {
                parse_toml_file(&path)?
            };
            for key in cfg.keys {
                kb.set_key(cfg.layer, key.row, key.col, key.keycode)?;
            }
            println!("keymap applied");
        }
        KeymapCmd::Set {
            row,
            col,
            keycode,
            layer,
        } => {
            kb.set_key(layer, row, col, keycode)?;
            println!("set layer {layer} {row},{col} -> {keycode:#06x}");
        }
    }
    Ok(())
}

fn handle_macro(
    kb: &mut Keyboard<Box<dyn quackctl::HidTransport>>,
    command: MacroCmd,
) -> Result<()> {
    match command {
        MacroCmd::Dump { id } => {
            let mode = kb.macro_mode(id)?;
            let file = MacroFile {
                id,
                mode: mode.mode,
                repeat: mode.repeat,
                actions: kb.read_macro_actions(&mode)?,
            };
            println!("{}", serde_json::to_string_pretty(&file)?);
        }
        MacroCmd::Apply { path } => {
            let cfg: MacroFile = if path.extension().and_then(|s| s.to_str()) == Some("json") {
                serde_json::from_str(&std::fs::read_to_string(&path)?)?
            } else {
                parse_toml_file(&path)?
            };
            kb.set_macro(cfg.id, &cfg.actions, cfg.mode, cfg.repeat)?;
            println!("macro {} applied", cfg.id);
        }
    }
    Ok(())
}

fn handle_perf(kb: &mut Keyboard<Box<dyn quackctl::HidTransport>>, command: PerfCmd) -> Result<()> {
    match command {
        PerfCmd::Get { row, col } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&kb.performance(row, col)?)?
            );
        }
        PerfCmd::Set {
            row,
            col,
            actuation,
            rapid_trigger,
            rt_press,
            rt_release,
        } => {
            let mut perf = kb.performance(row, col)?;
            if let Some(actuation) = actuation {
                perf.actuation_mm = actuation;
            }
            if rapid_trigger {
                perf.mode = 1;
            }
            if let Some(rt_press) = rt_press {
                perf.rt_press_mm = rt_press;
            }
            if let Some(rt_release) = rt_release {
                perf.rt_release_mm = rt_release;
            }
            kb.set_performance(row, col, &perf)?;
            println!("updated performance for {row},{col}");
        }
        PerfCmd::Apply { path } => {
            let cfg: PerformanceFile = if path.extension().and_then(|s| s.to_str()) == Some("json")
            {
                serde_json::from_str(&std::fs::read_to_string(&path)?)?
            } else {
                parse_toml_file(&path)?
            };
            for key in cfg.keys {
                kb.set_performance(key.row, key.col, &key.settings)?;
            }
            println!("performance applied");
        }
    }
    Ok(())
}

fn apply_full(kb: &mut Keyboard<Box<dyn quackctl::HidTransport>>, cfg: FullConfig) -> Result<()> {
    if let Some(lighting) = cfg.lighting {
        apply_lighting_file(kb, &lighting)?;
    }
    if let Some(keymap) = cfg.keymap {
        for key in keymap.keys {
            kb.set_key(keymap.layer, key.row, key.col, key.keycode)?;
        }
    }
    if let Some(macros) = cfg.macros {
        for mac in macros {
            kb.set_macro(mac.id, &mac.actions, mac.mode, mac.repeat)?;
        }
    }
    if let Some(perf) = cfg.performance {
        for key in perf.keys {
            kb.set_performance(key.row, key.col, &key.settings)?;
        }
    }
    Ok(())
}

fn apply_lighting_file(
    kb: &mut Keyboard<Box<dyn quackctl::HidTransport>>,
    cfg: &LightingConfig,
) -> Result<()> {
    let target = match &cfg.area {
        Some(area) => LightingTarget::parse(area)?,
        None => LightingTarget::All,
    };
    let mut update = quackctl::config::LightingUpdate::try_from(cfg)?;
    if update.color.is_some() {
        update.on.get_or_insert(true);
    }
    kb.apply_lighting(target, &update)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use quackctl::protocol::LightingArea;
    #[test]
    fn file_color_respects_off_and_invalid_color_leaves_state_alone() {
        let mut kb = open_keyboard(true).unwrap();
        let mut cfg = LightingConfig {
            on: Some(false),
            color: Some("#102030".into()),
            ..Default::default()
        };
        apply_lighting_file(&mut kb, &cfg).unwrap();
        cfg.on = Some(true);
        cfg.color = Some("invalid".into());
        assert!(apply_lighting_file(&mut kb, &cfg).is_err());
        for area in [LightingArea::Keyboard, LightingArea::Decorate1] {
            assert!(!kb.lighting(area).unwrap().open);
            assert_eq!(kb.palette(area).unwrap()[0].hex(), "#102030");
        }
    }
}
