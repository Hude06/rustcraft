//! Hotbar + block-name HUD, drawn straight into the app's u32 framebuffer.
//!
//! Nine slots covering every block id the sim defines (1..9). The selected
//! slot gets a bright border; the selected block's name is rendered above
//! the strip in a 3x5 pixel font at 2x scale.

/// Slot order: block ids 1..9 (TURF, LOAM, ROCK, CORE, BARK, LEAF, MOSS,
/// WATER, WIRE).
pub const SLOTS: [u16; 16] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];

pub fn name(id: u16) -> &'static str {
    match id {
        1 => "GRASS BLOCK",
        2 => "DIRT",
        3 => "STONE",
        4 => "COAL ORE",
        5 => "OAK LOG",
        6 => "OAK LEAVES",
        7 => "MOSS BLOCK",
        8 => "WATER",
        9 => "REDSTONE",
        10 => "GRAVEL",
        11 => "SAND",
        12 => "COBBLESTONE",
        13 => "OAK PLANKS",
        14 => "GLASS",
        15 => "LAVA",
        _ => "IRON ORE",
    }
}

fn swatch(id: u16) -> (u8, u8, u8) {
    match id {
        1 => (96, 160, 80),    // grass green
        2 => (122, 86, 60),    // dirt brown
        3 => (122, 122, 128),  // stone grey
        4 => (60, 60, 60),     // coal ore dark
        5 => (110, 80, 50),    // oak log brown
        6 => (120, 220, 120),  // oak leaves green
        7 => (90, 180, 110),   // moss teal
        8 => (60, 110, 220),   // water blue
        9 => (200, 40, 40),    // redstone red
        10 => (130, 125, 120), // gravel grey
        11 => (210, 200, 150), // sand tan
        12 => (110, 110, 115), // cobblestone grey
        13 => (170, 140, 90),  // oak planks tan
        14 => (190, 220, 235), // glass pale blue
        15 => (230, 110, 30),  // lava orange
        _ => (180, 150, 130),  // iron ore tan-grey
    }
}

// 3x5 pixel font, rows top-to-bottom, bit 2 = left column.
// Index: 'A'..='Z' then '0'..='9'.
const FONT: [u8; 180] = [
    0b010, 0b101, 0b111, 0b101, 0b101, // A
    0b110, 0b101, 0b110, 0b101, 0b110, // B
    0b011, 0b100, 0b100, 0b100, 0b011, // C
    0b110, 0b101, 0b101, 0b101, 0b110, // D
    0b111, 0b100, 0b110, 0b100, 0b111, // E
    0b111, 0b100, 0b110, 0b100, 0b100, // F
    0b011, 0b100, 0b101, 0b101, 0b011, // G
    0b101, 0b101, 0b111, 0b101, 0b101, // H
    0b111, 0b010, 0b010, 0b010, 0b111, // I
    0b001, 0b001, 0b001, 0b101, 0b010, // J
    0b101, 0b101, 0b110, 0b101, 0b101, // K
    0b100, 0b100, 0b100, 0b100, 0b111, // L
    0b101, 0b111, 0b111, 0b101, 0b101, // M
    0b101, 0b111, 0b111, 0b111, 0b101, // N
    0b010, 0b101, 0b101, 0b101, 0b010, // O
    0b110, 0b101, 0b110, 0b100, 0b100, // P
    0b010, 0b101, 0b101, 0b110, 0b011, // Q
    0b110, 0b101, 0b110, 0b101, 0b101, // R
    0b011, 0b100, 0b010, 0b001, 0b110, // S
    0b111, 0b010, 0b010, 0b010, 0b010, // T
    0b101, 0b101, 0b101, 0b101, 0b011, // U
    0b101, 0b101, 0b101, 0b101, 0b010, // V
    0b101, 0b101, 0b111, 0b111, 0b101, // W
    0b101, 0b101, 0b010, 0b101, 0b101, // X
    0b101, 0b101, 0b010, 0b010, 0b010, // Y
    0b111, 0b001, 0b010, 0b100, 0b111, // Z
    0b111, 0b101, 0b101, 0b101, 0b111, // 0
    0b010, 0b110, 0b010, 0b010, 0b111, // 1
    0b111, 0b001, 0b111, 0b100, 0b111, // 2
    0b111, 0b001, 0b111, 0b001, 0b111, // 3
    0b101, 0b101, 0b111, 0b001, 0b001, // 4
    0b111, 0b100, 0b111, 0b001, 0b111, // 5
    0b111, 0b100, 0b111, 0b101, 0b111, // 6
    0b111, 0b001, 0b010, 0b010, 0b010, // 7
    0b111, 0b101, 0b111, 0b101, 0b111, // 8
    0b111, 0b101, 0b111, 0b001, 0b111, // 9
];

fn glyph(c: u8) -> Option<[u8; 5]> {
    let i = match c {
        b'A'..=b'Z' => (c - b'A') as usize,
        b'0'..=b'9' => 26 + (c - b'0') as usize,
        _ => return None,
    };
    Some([FONT[i * 5], FONT[i * 5 + 1], FONT[i * 5 + 2], FONT[i * 5 + 3], FONT[i * 5 + 4]])
}

fn put(fb: &mut [u32], w: usize, h: usize, x: i64, y: i64, c: u32) {
    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
        fb[y as usize * w + x as usize] = c;
    }
}

/// Draw `text` at (x, y) with the given pixel scale and colour.
pub fn text(fb: &mut [u32], w: usize, h: usize, x: i64, y: i64, text: &str, scale: i64, c: u32) {
    let mut cx = x;
    for &ch in text.as_bytes() {
        if let Some(rows) = glyph(ch) {
            for (ry, &row) in rows.iter().enumerate() {
                for rx in 0..3 {
                    if row & (1 << (2 - rx)) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                put(fb, w, h, cx + rx * scale + dx, y + ry as i64 * scale + dy, c);
                            }
                        }
                    }
                }
            }
        }
        cx += 4 * scale;
    }
}

fn text_w(text: &str, scale: i64) -> i64 {
    (text.len() as i64) * 4 * scale - scale
}

const SLOT: i64 = 16;
const GAP: i64 = 1;

/// Draw the hotbar strip and the selected block's name.
pub fn draw(fb: &mut [u32], w: usize, h: usize, selected: usize) {
    let n = SLOTS.len();
    let total = n as i64 * SLOT + (n as i64 - 1) * GAP;
    let x0 = (w as i64 - total) / 2;
    let y0 = h as i64 - SLOT - 6;

    // Name of the selected block, centred above the strip.
    let name = name(SLOTS[selected]);
    let nx = (w as i64 - text_w(name, 2)) / 2;
    // Drop shadow then white text for readability.
    text(fb, w, h, nx + 1, y0 - 14, name, 2, 0xFF00_0000u32);
    text(fb, w, h, nx, y0 - 15, name, 2, 0xFFFF_FF00u32);

    for (i, &id) in SLOTS.iter().enumerate() {
        let x = x0 + i as i64 * (SLOT + GAP);
        let sel = i == selected;
        let border = if sel { 0xFFFF_FF00u32 } else { 0xFF_B0B0B0u32 };
        let bg = 0xFF_181818u32;
        for dy in 0..SLOT {
            for dx in 0..SLOT {
                let edge = dx == 0 || dy == 0 || dx == SLOT - 1 || dy == SLOT - 1;
                put(fb, w, h, x + dx, y0 + dy, if edge { border } else { bg });
            }
        }
        let (r, g, b) = swatch(id);
        let sw = swatch_color(r, g, b);
        for dy in 3..SLOT - 3 {
            for dx in 3..SLOT - 3 {
                put(fb, w, h, x + dx, y0 + dy, sw);
            }
        }
        text(fb, w, h, x + 1, y0 + SLOT - 6, &(i + 1).to_string(), 1, 0xFF_E0E0E0u32);
    }
}

fn swatch_color(r: u8, g: u8, b: u8) -> u32 {
    0xFF_0000u32 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}
