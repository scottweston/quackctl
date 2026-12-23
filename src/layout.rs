use crate::protocol::commands::{KeyStyle, MATRIX_COLS};

pub const MATRIX_ROWS: u8 = 6;
pub const MIN_LAYOUT_KEYS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Key,
    Knob,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhysicalKey {
    pub row: u8,
    pub col: u8,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: KeyKind,
    pub default_code: u16,
}

impl PhysicalKey {
    pub fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug)]
pub struct KeyboardLayout {
    pub keys: Vec<PhysicalKey>,
    pub source: LayoutSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutSource {
    Device,
    Fallback,
}

impl KeyboardLayout {
    pub fn ok_he_75() -> Self {
        Self {
            keys: fallback_keys(),
            source: LayoutSource::Fallback,
        }
    }

    pub fn from_styles(styles: &[KeyStyle]) -> Option<Self> {
        let mut keys = Vec::new();
        for style in styles {
            if style.size == 0 {
                continue;
            }
            let (w, h) = size_units(style.size);
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            keys.push(PhysicalKey {
                row: style.row,
                col: style.col,
                x: style.x,
                y: style.y,
                w,
                h,
                kind: if style.size == 12 {
                    KeyKind::Knob
                } else {
                    KeyKind::Key
                },
                default_code: 0,
            });
        }
        if keys.len() < MIN_LAYOUT_KEYS {
            return None;
        }
        keys.sort_by(|a, b| {
            a.y.partial_cmp(&b.y)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });
        Some(Self {
            keys,
            source: LayoutSource::Device,
        })
    }

    pub fn find_index(&self, row: u8, col: u8) -> Option<usize> {
        self.keys
            .iter()
            .position(|key| key.row == row && key.col == col)
    }

    pub fn key(&self, index: usize) -> Option<&PhysicalKey> {
        self.keys.get(index)
    }

    pub fn width_units(&self) -> f32 {
        self.keys.iter().map(PhysicalKey::right).fold(0.0, f32::max)
    }

    pub fn height_units(&self) -> f32 {
        self.keys
            .iter()
            .map(|key| key.y + key.h)
            .fold(0.0, f32::max)
    }

    pub fn move_focus(&self, index: usize, dir: NavDir) -> usize {
        let Some(current) = self.keys.get(index) else {
            return 0;
        };
        match dir {
            NavDir::Left | NavDir::Right => self.move_horizontal(index, current, dir),
            NavDir::Up | NavDir::Down => self.move_vertical(index, current, dir),
        }
    }

    fn move_horizontal(&self, index: usize, current: &PhysicalKey, dir: NavDir) -> usize {
        let mut best: Option<(usize, f32)> = None;
        for (i, key) in self.keys.iter().enumerate() {
            if i == index || !same_row(current, key) {
                continue;
            }
            let delta = key.center_x() - current.center_x();
            let eligible = match dir {
                NavDir::Left => delta < -0.05,
                NavDir::Right => delta > 0.05,
                _ => false,
            };
            if !eligible {
                continue;
            }
            let dist = delta.abs();
            if best.map(|(_, d)| dist < d).unwrap_or(true) {
                best = Some((i, dist));
            }
        }
        best.map(|(i, _)| i).unwrap_or(index)
    }

    fn move_vertical(&self, index: usize, current: &PhysicalKey, dir: NavDir) -> usize {
        let mut best: Option<(usize, f32, f32)> = None;
        for (i, key) in self.keys.iter().enumerate() {
            if i == index {
                continue;
            }
            let dy = key.y - current.y;
            let eligible = match dir {
                NavDir::Up => dy < -0.2,
                NavDir::Down => dy > 0.2,
                _ => false,
            };
            if !eligible {
                continue;
            }
            let overlap = overlap_width(current, key);
            let dist_y = dy.abs();
            let dist_x = (key.center_x() - current.center_x()).abs();
            let score_overlap = if overlap > 0.05 { 0.0 } else { 1.0 };
            let dx = dist_x + score_overlap * 10.0;
            let better = match best {
                None => true,
                Some((_, best_dy, best_dx)) => {
                    if (dist_y - best_dy).abs() > 0.35 {
                        dist_y < best_dy
                    } else {
                        dx < best_dx
                    }
                }
            };
            if better {
                best = Some((i, dist_y, dx));
            }
        }
        best.map(|(i, _, _)| i).unwrap_or(index)
    }
}

fn same_row(a: &PhysicalKey, b: &PhysicalKey) -> bool {
    (a.y - b.y).abs() < 0.4
}

fn overlap_width(a: &PhysicalKey, b: &PhysicalKey) -> f32 {
    (a.right().min(b.right()) - a.x.max(b.x)).max(0.0)
}

/// Official configurator size codes from the OK-HE JS `ratioMap`.
pub fn size_units(size: u8) -> (f32, f32) {
    match size {
        0 => (0.0, 0.0),
        1 | 12 => (1.0, 1.0),
        2 => (1.25, 1.0),
        3 => (1.5, 1.0),
        4 | 14 => (1.75, 1.0),
        5 | 13 => (2.0, 1.0),
        6 => (2.25, 1.0),
        7 => (2.5, 1.0),
        8 => (2.75, 1.0),
        9 => (6.25, 1.0),
        10 => (1.0, 2.0),
        11 => (1.5, 1.0),
        15 => (2.0, 1.75),
        _ => (1.0, 1.0),
    }
}

pub fn size_code_for_width(width: f32, kind: KeyKind) -> u8 {
    if kind == KeyKind::Knob {
        return 12;
    }
    const CANDIDATES: &[(u8, f32)] = &[
        (1, 1.0),
        (2, 1.25),
        (3, 1.5),
        (4, 1.75),
        (5, 2.0),
        (6, 2.25),
        (7, 2.5),
        (8, 2.75),
        (9, 6.25),
    ];
    CANDIDATES
        .iter()
        .min_by(|a, b| {
            (a.1 - width)
                .abs()
                .partial_cmp(&(b.1 - width).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(code, _)| *code)
        .unwrap_or(1)
}

/// Pack a key style the way the firmware reports `03 05`: quarter-units.
pub fn pack_style(x: f32, y: f32, size: u8) -> u16 {
    let x_q = (x * 4.0).round().clamp(0.0, 127.0) as u16;
    let y_q = (y * 4.0).round().clamp(0.0, 31.0) as u16;
    (y_q << 11) | (x_q << 4) | u16::from(size & 0x0F)
}

pub fn default_keymap() -> Vec<Vec<u16>> {
    let mut map = vec![vec![0u16; MATRIX_COLS]; MATRIX_ROWS as usize];
    for key in fallback_keys() {
        if let Some(slot) = map
            .get_mut(key.row as usize)
            .and_then(|row| row.get_mut(key.col as usize))
        {
            *slot = key.default_code;
        }
    }
    map
}

fn k(row: u8, col: u8, x: f32, y: f32, w: f32, code: u16) -> PhysicalKey {
    PhysicalKey {
        row,
        col,
        x,
        y,
        w,
        h: 1.0,
        kind: KeyKind::Key,
        default_code: code,
    }
}

fn knob(row: u8, col: u8, x: f32, y: f32, code: u16) -> PhysicalKey {
    PhysicalKey {
        row,
        col,
        x,
        y,
        w: 1.0,
        h: 1.0,
        kind: KeyKind::Knob,
        default_code: code,
    }
}

/// Built-in OK-HE-75 ANSI layout reconstructed from product photos and the
/// official configurator geometry format. Matrix rows follow the six physical
/// rows; columns run left to right. Live `03 05` geometry replaces this when
/// the keyboard reports a complete map.
fn fallback_keys() -> Vec<PhysicalKey> {
    let mut keys = Vec::new();

    // Function row: Esc, F1–F12, Del, knob.
    keys.push(k(0, 0, 0.0, 0.0, 1.0, 0x0029));
    for (i, code) in (0x003A..=0x0045).enumerate() {
        let cluster = i / 4;
        let x = 1.5 + i as f32 + cluster as f32 * 0.25;
        keys.push(k(0, (i + 1) as u8, x, 0.0, 1.0, code));
    }
    keys.push(k(0, 13, 14.25, 0.0, 1.0, 0x004C));
    keys.push(knob(0, 14, 15.5, 0.0, 0x20E2));

    // Number row.
    let num_codes = [
        0x0035, 0x001E, 0x001F, 0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027,
        0x002D, 0x002E,
    ];
    for (i, code) in num_codes.iter().enumerate() {
        keys.push(k(1, i as u8, i as f32, 1.25, 1.0, *code));
    }
    keys.push(k(1, 13, 13.0, 1.25, 2.0, 0x002A));
    keys.push(k(1, 14, 15.5, 1.25, 1.0, 0x0049));

    // Tab row.
    keys.push(k(2, 0, 0.0, 2.25, 1.5, 0x002B));
    let tab_codes = [
        0x0014, 0x001A, 0x0008, 0x0015, 0x0017, 0x001C, 0x0018, 0x000C, 0x0012, 0x0013, 0x002F,
        0x0030,
    ];
    for (i, code) in tab_codes.iter().enumerate() {
        keys.push(k(2, (i + 1) as u8, 1.5 + i as f32, 2.25, 1.0, *code));
    }
    keys.push(k(2, 13, 13.5, 2.25, 1.5, 0x0031));
    keys.push(k(2, 14, 15.5, 2.25, 1.0, 0x004D));

    // Home row.
    keys.push(k(3, 0, 0.0, 3.25, 1.75, 0x0039));
    let home_codes = [
        0x0004, 0x0016, 0x0007, 0x0009, 0x000A, 0x000B, 0x000D, 0x000E, 0x000F, 0x0033, 0x0034,
    ];
    for (i, code) in home_codes.iter().enumerate() {
        keys.push(k(3, (i + 1) as u8, 1.75 + i as f32, 3.25, 1.0, *code));
    }
    keys.push(k(3, 12, 12.75, 3.25, 2.25, 0x0028));
    keys.push(k(3, 13, 15.5, 3.25, 1.0, 0x004B));

    // Shift row.
    keys.push(k(4, 0, 0.0, 4.25, 2.25, 0x00E1));
    let shift_codes = [
        0x001D, 0x001B, 0x0006, 0x0019, 0x0005, 0x0011, 0x0010, 0x0036, 0x0037, 0x0038,
    ];
    for (i, code) in shift_codes.iter().enumerate() {
        keys.push(k(4, (i + 1) as u8, 2.25 + i as f32, 4.25, 1.0, *code));
    }
    keys.push(k(4, 11, 12.25, 4.25, 1.75, 0x00E5));
    keys.push(k(4, 12, 14.25, 4.25, 1.0, 0x0052));
    keys.push(k(4, 13, 15.5, 4.25, 1.0, 0x004E));

    // Bottom row.
    keys.push(k(5, 0, 0.0, 5.25, 1.25, 0x00E0));
    keys.push(k(5, 1, 1.25, 5.25, 1.25, 0x00E3));
    keys.push(k(5, 2, 2.5, 5.25, 1.25, 0x00E2));
    keys.push(k(5, 3, 3.75, 5.25, 6.25, 0x002C));
    keys.push(k(5, 4, 10.0, 5.25, 1.0, 0x00E6));
    keys.push(k(5, 5, 11.0, 5.25, 1.0, 0xF101));
    keys.push(k(5, 6, 12.0, 5.25, 1.0, 0x00E4));
    keys.push(k(5, 7, 13.5, 5.25, 1.0, 0x0050));
    keys.push(k(5, 8, 14.5, 5.25, 1.0, 0x0051));
    keys.push(k(5, 9, 15.5, 5.25, 1.0, 0x004F));

    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::commands::decode_layout_style;
    use crate::protocol::Packet;

    fn idx(layout: &KeyboardLayout, row: u8, col: u8) -> usize {
        layout.find_index(row, col).expect("key")
    }

    #[test]
    fn fallback_layout_matches_ok_he_75_shape() {
        let layout = KeyboardLayout::ok_he_75();
        assert_eq!(layout.keys.len(), 83);
        let space = layout.key(idx(&layout, 5, 3)).unwrap();
        assert!((space.w - 6.25).abs() < f32::EPSILON);
        let enter = layout.key(idx(&layout, 3, 12)).unwrap();
        assert!((enter.w - 2.25).abs() < f32::EPSILON);
        let lshift = layout.key(idx(&layout, 4, 0)).unwrap();
        assert!((lshift.w - 2.25).abs() < f32::EPSILON);
        let rshift = layout.key(idx(&layout, 4, 11)).unwrap();
        assert!((rshift.w - 1.75).abs() < f32::EPSILON);
        let knob = layout.key(idx(&layout, 0, 14)).unwrap();
        assert_eq!(knob.kind, KeyKind::Knob);
        assert_eq!(layout.key(idx(&layout, 0, 0)).unwrap().default_code, 0x0029);
        assert_eq!(layout.key(idx(&layout, 5, 5)).unwrap().default_code, 0xF101);
    }

    #[test]
    fn horizontal_navigation_stays_on_row_and_stops_at_edges() {
        let layout = KeyboardLayout::ok_he_75();
        let a = idx(&layout, 3, 1);
        let s = layout.move_focus(a, NavDir::Right);
        assert_eq!(layout.key(s).unwrap().default_code, 0x0016);
        let caps = idx(&layout, 3, 0);
        assert_eq!(layout.move_focus(caps, NavDir::Left), caps);
        let pgup = idx(&layout, 3, 13);
        assert_eq!(layout.move_focus(pgup, NavDir::Right), pgup);
    }

    #[test]
    fn vertical_navigation_crosses_wide_keys() {
        let layout = KeyboardLayout::ok_he_75();
        let space_i = idx(&layout, 5, 3);
        let space = layout.key(space_i).unwrap();
        let up = layout.move_focus(space_i, NavDir::Up);
        let up_key = layout.key(up).unwrap();
        assert_eq!(up_key.row, 4, "Space should move up onto the shift row");
        assert!(
            up_key.x < space.right() && up_key.right() > space.x,
            "destination should overlap the spacebar"
        );

        let enter_i = idx(&layout, 3, 12);
        let enter = layout.key(enter_i).unwrap();
        let down = layout.move_focus(enter_i, NavDir::Down);
        let down_key = layout.key(down).unwrap();
        assert_eq!(down_key.row, 4);
        assert!(down_key.x < enter.right() && down_key.right() > enter.x);

        let b = idx(&layout, 4, 5);
        let down_from_b = layout.move_focus(b, NavDir::Down);
        assert_eq!(layout.key(down_from_b).unwrap().col, 3, "B sits over Space");

        let esc = idx(&layout, 0, 0);
        assert_eq!(layout.move_focus(esc, NavDir::Up), esc);
        let right = idx(&layout, 5, 9);
        assert_eq!(layout.move_focus(right, NavDir::Down), right);
    }

    #[test]
    fn device_geometry_round_trips_through_style_packets() {
        let layout = KeyboardLayout::ok_he_75();
        let mut styles = Vec::new();
        for row in 0..MATRIX_ROWS {
            let mut packet = Packet::new();
            packet.data[0] = 3;
            packet.data[1] = 5;
            for key in layout.keys.iter().filter(|key| key.row == row) {
                let size = size_code_for_width(key.w, key.kind);
                let packed = pack_style(key.x, key.y, size);
                let off = 3 + key.col as usize * 2;
                packet.data[off..off + 2].copy_from_slice(&packed.to_le_bytes());
            }
            styles.extend(decode_layout_style(&packet, row).unwrap());
        }
        let rebuilt = KeyboardLayout::from_styles(&styles).expect("device layout");
        assert_eq!(rebuilt.source, LayoutSource::Device);
        assert_eq!(rebuilt.keys.len(), layout.keys.len());
        let space = rebuilt
            .keys
            .iter()
            .find(|key| key.row == 5 && key.col == 3)
            .unwrap();
        assert!((space.w - 6.25).abs() < 0.01);
        assert!((space.x - 3.75).abs() < 0.01);
    }
}
