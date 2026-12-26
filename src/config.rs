use crate::error::{Error, Result};
use crate::protocol::commands::{parse_lighting_mode, LightingBase, MacroAction, Performance, Rgb};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub daemon: DaemonConfig,
    #[serde(default)]
    pub device: DeviceConfig,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DaemonConfig {
    #[serde(default = "default_bind")]
    pub bind: String,
    #[serde(default)]
    pub token: Option<String>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            bind: default_bind(),
            token: None,
        }
    }
}

fn default_bind() -> String {
    "127.0.0.1:8787".into()
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DeviceConfig {
    #[serde(default)]
    pub mock: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct LightingConfig {
    /// `all` (default), an index, or a name such as `main` / `decorative1`.
    pub area: Option<String>,
    pub on: Option<bool>,
    pub brightness: Option<u8>,
    pub mode: Option<String>,
    pub speed: Option<u8>,
    pub color: Option<String>,
    pub direction: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct KeymapConfig {
    #[serde(default)]
    pub layer: u8,
    #[serde(default)]
    pub keys: Vec<KeyRemap>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyRemap {
    pub row: u8,
    pub col: u8,
    pub keycode: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct MacroFile {
    pub id: u8,
    #[serde(default)]
    pub mode: u8,
    #[serde(default = "default_repeat")]
    pub repeat: u16,
    #[serde(default)]
    pub actions: Vec<MacroActionConfig>,
}

fn default_repeat() -> u16 {
    1
}

pub type MacroActionConfig = MacroAction;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct PerformanceFile {
    #[serde(default)]
    pub keys: Vec<PerformanceKey>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PerformanceKey {
    pub row: u8,
    pub col: u8,
    #[serde(flatten)]
    pub settings: Performance,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct FullConfig {
    #[serde(default)]
    pub lighting: Option<LightingConfig>,
    #[serde(default)]
    pub keymap: Option<KeymapConfig>,
    #[serde(default)]
    pub macros: Option<Vec<MacroFile>>,
    #[serde(default)]
    pub performance: Option<PerformanceFile>,
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("quackctl")
}

pub fn default_config_path() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn load_app_config(path: Option<&Path>) -> Result<AppConfig> {
    if let Some(path) = path {
        return parse_toml_file(path);
    }
    match parse_toml_file(&default_config_path()) {
        Err(Error::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
            Ok(AppConfig::default())
        }
        result => result,
    }
}

pub fn parse_toml_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path)?;
    parse_toml(&text)
}

pub fn parse_toml<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T> {
    toml::from_str(text).map_err(|e| Error::Config(e.to_string()))
}

pub fn parse_json<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| Error::Config(e.to_string()))
}

pub fn load_full_config(path: &Path) -> Result<FullConfig> {
    let text = fs::read_to_string(path)?;
    if path.extension().and_then(|s| s.to_str()) == Some("json") {
        parse_json(&text)
    } else {
        parse_toml(&text)
    }
}

/// A fully parsed update, safe to apply without further user input validation.
#[derive(Default)]
pub struct LightingUpdate {
    pub on: Option<bool>,
    pub brightness: Option<u8>,
    pub mode: Option<u8>,
    pub speed: Option<u8>,
    pub direction_forward: Option<bool>,
    pub color: Option<Rgb>,
}

impl TryFrom<&LightingConfig> for LightingUpdate {
    type Error = Error;
    fn try_from(cfg: &LightingConfig) -> Result<Self> {
        Ok(Self {
            on: cfg.on,
            brightness: cfg.brightness,
            speed: cfg.speed,
            mode: cfg.mode.as_deref().map(parse_lighting_mode).transpose()?,
            direction_forward: cfg.direction.as_ref().map(|direction| {
                !matches!(
                    direction.to_ascii_lowercase().as_str(),
                    "backward" | "reverse" | "1"
                )
            }),
            color: lighting_color(cfg)?,
        })
    }
}

impl LightingUpdate {
    pub fn apply(&self, next: &mut LightingBase) {
        if let Some(on) = self.on {
            next.open = on;
        }
        if let Some(value) = self.brightness {
            next.luminance = value.min(100);
        }
        if let Some(mode) = self.mode {
            next.mode = mode;
        }
        if let Some(speed) = self.speed {
            next.speed = speed.min(100);
        }
        if let Some(forward) = self.direction_forward {
            next.direction_forward = forward;
        }
        if self.color.is_some() {
            next.select_static_color = 1;
        }
    }
}

pub fn apply_lighting_config(current: &LightingBase, cfg: &LightingConfig) -> Result<LightingBase> {
    let mut next = current.clone();
    LightingUpdate::try_from(cfg)?.apply(&mut next);
    Ok(next)
}

pub fn lighting_color(cfg: &LightingConfig) -> Result<Option<Rgb>> {
    cfg.color.as_deref().map(Rgb::parse).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_app_config_toml() {
        let cfg: AppConfig = parse_toml(
            r#"
            [daemon]
            bind = "0.0.0.0:9000"
            token = "secret"

            [device]
            mock = true
            "#,
        )
        .unwrap();
        assert_eq!(cfg.daemon.bind, "0.0.0.0:9000");
        assert_eq!(cfg.daemon.token.as_deref(), Some("secret"));
        assert!(cfg.device.mock);
    }

    #[test]
    fn parse_keymap_and_macros() {
        let keymap: KeymapConfig = parse_toml(
            r#"
            layer = 0
            [[keys]]
            row = 1
            col = 2
            keycode = 4
            "#,
        )
        .unwrap();
        assert_eq!(keymap.keys[0].keycode, 4);

        let macros: MacroFile = parse_json(
            r#"{
                "id": 1,
                "mode": 0,
                "repeat": 1,
                "actions": [{"press": true, "delay_ms": 10, "keycode": 4}]
            }"#,
        )
        .unwrap();
        assert_eq!(macros.actions[0].delay_ms, 10);
    }

    #[test]
    fn apply_lighting_config_updates_fields() {
        let current = LightingBase {
            area: 0,
            open: false,
            mode: 1,
            luminance: 10,
            speed: 5,
            direction_forward: true,
            select_static_color: 0,
        };
        let cfg = LightingConfig {
            area: None,
            on: Some(true),
            brightness: Some(80),
            mode: Some("rainbow".into()),
            speed: Some(30),
            color: Some("#FF0000".into()),
            direction: Some("backward".into()),
        };
        let next = apply_lighting_config(&current, &cfg).unwrap();
        assert!(next.open);
        assert_eq!(next.luminance, 80);
        assert_eq!(next.mode, 14);
        assert_eq!(next.speed, 30);
        assert!(!next.direction_forward);
        assert_eq!(next.select_static_color, 1);
        assert_eq!(lighting_color(&cfg).unwrap().unwrap().hex(), "#FF0000");
    }
}
