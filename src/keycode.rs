use crate::error::{Error, Result};

/// Format a protocol keycode as 16-bit hexadecimal, e.g. `0x0004`.
pub fn format_hex(code: u16) -> String {
    format!("0x{code:04X}")
}

/// Human-readable name for a protocol keycode.
pub fn human_name(code: u16) -> String {
    if let Some(combo) = combo_name(code) {
        return combo;
    }
    if let Some(name) = lookup_name(code) {
        return name.to_string();
    }
    format!("Unknown ({})", format_hex(code))
}

/// Compact label for drawing on a virtual keycap.
pub fn short_label(code: u16) -> String {
    if (0x1001..0x2000).contains(&code) {
        return "Combo".into();
    }
    match code {
        0x0000 => "·".into(),
        0x0001 => "▽".into(),
        0x0028 => "Ent".into(),
        0x0029 => "Esc".into(),
        0x002A => "Bksp".into(),
        0x002B => "Tab".into(),
        0x002C => "Space".into(),
        0x0039 => "Caps".into(),
        0x004C => "Del".into(),
        0x0049 => "Ins".into(),
        0x004A => "Home".into(),
        0x004B => "PgUp".into(),
        0x004D => "End".into(),
        0x004E => "PgDn".into(),
        0x004F => "→".into(),
        0x0050 => "←".into(),
        0x0051 => "↓".into(),
        0x0052 => "↑".into(),
        0x00E0 | 0x00E4 => "Ctrl".into(),
        0x00E1 | 0x00E5 => "Shift".into(),
        0x00E2 | 0x00E6 => "Alt".into(),
        0x00E3 | 0x00E7 => "Win".into(),
        0xF101 => "Fn".into(),
        0xF100 => "Fn0".into(),
        0xF102 => "Fn2".into(),
        0xF103 => "Fn3".into(),
        0x001E => "1".into(),
        0x001F => "2".into(),
        0x0020 => "3".into(),
        0x0021 => "4".into(),
        0x0022 => "5".into(),
        0x0023 => "6".into(),
        0x0024 => "7".into(),
        0x0025 => "8".into(),
        0x0026 => "9".into(),
        0x0027 => "0".into(),
        0x002D => "-".into(),
        0x002E => "=".into(),
        0x002F => "[".into(),
        0x0030 => "]".into(),
        0x0031 => "\\".into(),
        0x0033 => ";".into(),
        0x0034 => "'".into(),
        0x0035 => "`".into(),
        0x0036 => ",".into(),
        0x0037 => ".".into(),
        0x0038 => "/".into(),
        other => {
            let name = human_name(other);
            if name.starts_with("Unknown") {
                format_hex(other)
            } else {
                name
            }
        }
    }
}

/// Parse a keycode from hex (`0x0004`, `0004`) or a human-readable name.
pub fn parse_keycode(input: &str) -> Result<u16> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err(Error::Config("keycode is empty".into()));
    }
    if let Some((code, _)) = NAMED_KEYS.iter().find(|(_, name)| *name == raw) {
        return Ok(*code);
    }
    if let Some(code) = parse_hex(raw) {
        return Ok(code);
    }
    if let Some(code) = parse_combo(raw) {
        return Ok(code);
    }
    let needle = normalize_name(raw);
    if needle.is_empty() {
        return Err(Error::Config(format!("unknown keycode '{raw}'")));
    }
    for (code, name) in NAMED_KEYS {
        if normalize_name(name) == needle {
            return Ok(*code);
        }
    }
    for (alias, code) in ALIASES {
        if normalize_name(alias) == needle {
            return Ok(*code);
        }
    }
    Err(Error::Config(format!(
        "unknown keycode '{raw}'; use a name such as A, Left Shift, Enter, Mute, Fn, or hex 0x0004"
    )))
}

fn parse_hex(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    // Bare decimal-looking tokens such as "4" are treated as names first only
    // when they are not valid hex with a 0x prefix. A lone "4" is ambiguous;
    // prefer hex when the user typed 0x…, otherwise require hex digits with
    // a leading 0 or more than one digit so "A" stays a letter.
    let looks_hex = trimmed.starts_with("0x")
        || trimmed.starts_with("0X")
        || (hex.len() >= 2 && hex.chars().all(|c| c.is_ascii_hexdigit()) && hex.starts_with('0'));
    if !looks_hex {
        return None;
    }
    u16::from_str_radix(hex, 16).ok()
}

fn combo_name(code: u16) -> Option<String> {
    if code <= 4096 || code >= 8192 {
        return None;
    }
    let packed = code - 4096;
    let mods = (packed >> 8) as u8;
    let key = packed & 0xFF;
    let mut parts = Vec::new();
    if mods & 1 != 0 {
        parts.push("Ctrl");
    }
    if mods & 2 != 0 {
        parts.push("Shift");
    }
    if mods & 4 != 0 {
        parts.push("Alt");
    }
    if mods & 8 != 0 {
        parts.push("Win");
    }
    if parts.is_empty() {
        return Some(format!("Combo {}", format_hex(code)));
    }
    let key_name = human_name(key);
    Some(format!("{}+{key_name}", parts.join("+")))
}

fn parse_combo(raw: &str) -> Option<u16> {
    if !raw.contains('+') {
        return None;
    }
    let mut mods = 0u8;
    let mut key = None;
    for part in raw.split('+') {
        match normalize_name(part).as_str() {
            "ctrl" | "control" | "lctrl" | "rctrl" | "leftctrl" | "rightctrl" => mods |= 1,
            "shift" | "lshift" | "rshift" | "leftshift" | "rightshift" => mods |= 2,
            "alt" | "lalt" | "ralt" | "leftalt" | "rightalt" => mods |= 4,
            "win" | "gui" | "lgui" | "rgui" | "leftwin" | "rightwin" | "super" => mods |= 8,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(parse_keycode(part).ok()?);
            }
        }
    }
    let key = key?;
    if mods == 0 || key > 0xFF {
        return None;
    }
    Some(4096 | (u16::from(mods) << 8) | key)
}

fn lookup_name(code: u16) -> Option<&'static str> {
    NAMED_KEYS
        .iter()
        .find(|(candidate, _)| *candidate == code)
        .map(|(_, name)| *name)
}

fn normalize_name(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .replace([' ', '-', '_', '.'], "")
}

const NAMED_KEYS: &[(u16, &str)] = &[
    (0x0000, "Empty"),
    (0x0001, "Transparent"),
    (0x0004, "A"),
    (0x0005, "B"),
    (0x0006, "C"),
    (0x0007, "D"),
    (0x0008, "E"),
    (0x0009, "F"),
    (0x000A, "G"),
    (0x000B, "H"),
    (0x000C, "I"),
    (0x000D, "J"),
    (0x000E, "K"),
    (0x000F, "L"),
    (0x0010, "M"),
    (0x0011, "N"),
    (0x0012, "O"),
    (0x0013, "P"),
    (0x0014, "Q"),
    (0x0015, "R"),
    (0x0016, "S"),
    (0x0017, "T"),
    (0x0018, "U"),
    (0x0019, "V"),
    (0x001A, "W"),
    (0x001B, "X"),
    (0x001C, "Y"),
    (0x001D, "Z"),
    (0x001E, "1"),
    (0x001F, "2"),
    (0x0020, "3"),
    (0x0021, "4"),
    (0x0022, "5"),
    (0x0023, "6"),
    (0x0024, "7"),
    (0x0025, "8"),
    (0x0026, "9"),
    (0x0027, "0"),
    (0x0028, "Enter"),
    (0x0029, "Esc"),
    (0x002A, "Backspace"),
    (0x002B, "Tab"),
    (0x002C, "Space"),
    (0x002D, "-"),
    (0x002E, "="),
    (0x002F, "["),
    (0x0030, "]"),
    (0x0031, "\\"),
    (0x0033, ";"),
    (0x0034, "'"),
    (0x0035, "`"),
    (0x0036, ","),
    (0x0037, "."),
    (0x0038, "/"),
    (0x0039, "Caps Lock"),
    (0x003A, "F1"),
    (0x003B, "F2"),
    (0x003C, "F3"),
    (0x003D, "F4"),
    (0x003E, "F5"),
    (0x003F, "F6"),
    (0x0040, "F7"),
    (0x0041, "F8"),
    (0x0042, "F9"),
    (0x0043, "F10"),
    (0x0044, "F11"),
    (0x0045, "F12"),
    (0x0046, "Print Screen"),
    (0x0047, "Scroll Lock"),
    (0x0048, "Pause"),
    (0x0049, "Insert"),
    (0x004A, "Home"),
    (0x004B, "Page Up"),
    (0x004C, "Delete"),
    (0x004D, "End"),
    (0x004E, "Page Down"),
    (0x004F, "Right"),
    (0x0050, "Left"),
    (0x0051, "Down"),
    (0x0052, "Up"),
    (0x0053, "Num Lock"),
    (0x0065, "Menu"),
    (0x00E0, "Left Ctrl"),
    (0x00E1, "Left Shift"),
    (0x00E2, "Left Alt"),
    (0x00E3, "Left Win"),
    (0x00E4, "Right Ctrl"),
    (0x00E5, "Right Shift"),
    (0x00E6, "Right Alt"),
    (0x00E7, "Right Win"),
    (0x206F, "Brightness Up"),
    (0x2070, "Brightness Down"),
    (0x20B5, "Next Track"),
    (0x20B6, "Previous Track"),
    (0x20B7, "Stop"),
    (0x20CD, "Play/Pause"),
    (0x20E2, "Mute"),
    (0x20E9, "Volume Up"),
    (0x20EA, "Volume Down"),
    (0xF100, "Fn0"),
    (0xF101, "Fn"),
    (0xF102, "Fn2"),
    (0xF103, "Fn3"),
    (0xF200, "Reset"),
    (0xF201, "Windows Layout"),
    (0xF202, "Mac Layout"),
    (0xF203, "Calibrate"),
    (0xF205, "Config 1"),
    (0xF206, "Config 2"),
    (0xF207, "Config 3"),
    (0xF208, "Config 4"),
    (0xF209, "Lock Win"),
    (0xF20A, "Web Page"),
    (0xF300, "Lighting Mode"),
    (0xF301, "Lighting Color"),
    (0xF302, "Lighting Brightness Up"),
    (0xF303, "Lighting Brightness Down"),
    (0xF304, "Lighting Speed Up"),
    (0xF305, "Lighting Speed Down"),
    (0xF306, "Lighting Previous"),
    (0xF307, "Lighting On/Off"),
    (0xF308, "Lighting Direction"),
    (0xF500, "Macro 0"),
    (0xF501, "Macro 1"),
    (0xF502, "Macro 2"),
    (0xF503, "Macro 3"),
    (0xF504, "Macro 4"),
    (0xF505, "Macro 5"),
    (0xF506, "Macro 6"),
    (0xF507, "Macro 7"),
    (0xF508, "Macro 8"),
    (0xF509, "Macro 9"),
    (0xF50A, "Macro 10"),
    (0xF50B, "Macro 11"),
    (0xF50C, "Macro 12"),
    (0xF50D, "Macro 13"),
    (0xF50E, "Macro 14"),
    (0xF50F, "Macro 15"),
];

const ALIASES: &[(&str, u16)] = &[
    ("escape", 0x0029),
    ("return", 0x0028),
    ("bksp", 0x002A),
    ("spacebar", 0x002C),
    ("caps", 0x0039),
    ("capslock", 0x0039),
    ("del", 0x004C),
    ("ins", 0x0049),
    ("pgup", 0x004B),
    ("pgdn", 0x004E),
    ("leftarrow", 0x0050),
    ("rightarrow", 0x004F),
    ("uparrow", 0x0052),
    ("downarrow", 0x0051),
    ("lctrl", 0x00E0),
    ("lshift", 0x00E1),
    ("lalt", 0x00E2),
    ("lgui", 0x00E3),
    ("lwin", 0x00E3),
    ("rctrl", 0x00E4),
    ("rshift", 0x00E5),
    ("ralt", 0x00E6),
    ("rgui", 0x00E7),
    ("rwin", 0x00E7),
    ("fn1", 0xF101),
    ("vol+", 0x20E9),
    ("vol-", 0x20EA),
    ("volumeup", 0x20E9),
    ("volumedown", 0x20EA),
    ("play", 0x20CD),
    ("minus", 0x002D),
    ("equal", 0x002E),
    ("equals", 0x002E),
    ("grave", 0x0035),
    ("backslash", 0x0031),
    ("semicolon", 0x0033),
    ("quote", 0x0034),
    ("comma", 0x0036),
    ("period", 0x0037),
    ("slash", 0x0038),
    ("lbracket", 0x002F),
    ("rbracket", 0x0030),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_round_trip() {
        for &(code, name) in NAMED_KEYS {
            assert_eq!(parse_keycode(name).unwrap(), code, "{name}");
        }
        assert_eq!(parse_keycode("Ctrl+.").unwrap(), 0x1137);
    }

    #[test]
    fn hex_and_human_readable_names() {
        assert_eq!(format_hex(0x0004), "0x0004");
        assert_eq!(human_name(0x0004), "A");
        assert_eq!(human_name(0x00E1), "Left Shift");
        assert_eq!(human_name(0x0028), "Enter");
        assert_eq!(human_name(0x20E2), "Mute");
        assert_eq!(human_name(0xF101), "Fn");
        assert_eq!(human_name(0x0001), "Transparent");
        assert_eq!(short_label(0x002C), "Space");
        assert_eq!(short_label(0x00E1), "Shift");
    }

    #[test]
    fn parse_hex_and_names() {
        assert_eq!(parse_keycode("0x0004").unwrap(), 0x0004);
        assert_eq!(parse_keycode("0xF101").unwrap(), 0xF101);
        assert_eq!(parse_keycode("A").unwrap(), 0x0004);
        assert_eq!(parse_keycode("Left Shift").unwrap(), 0x00E1);
        assert_eq!(parse_keycode("enter").unwrap(), 0x0028);
        assert_eq!(parse_keycode("Mute").unwrap(), 0x20E2);
        assert_eq!(parse_keycode("Fn").unwrap(), 0xF101);
        assert_eq!(parse_keycode("Ctrl+C").unwrap(), 4096 | (1 << 8) | 0x0006);
        assert!(parse_keycode("not-a-key").is_err());
    }

    #[test]
    fn combo_human_name() {
        let code = 4096 | (1 << 8) | 0x0006;
        assert_eq!(human_name(code), "Ctrl+C");
        assert_eq!(format_hex(code), "0x1106");
    }
}
