//! Menu overlays: main menu, pause menu, and inventory/crafting screen.
//!
//! All drawn straight into the u32 framebuffer using the HUD pixel font.

use crate::hud;

#[derive(PartialEq, Clone, Copy)]
pub enum Screen {
    Main,
    Play,
    Pause,
    Inv,
}

fn panel(fb: &mut [u32], w: usize, h: usize, x0: i64, y0: i64, x1: i64, y1: i64) {
    for y in y0..y1 {
        for x in x0..x1 {
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                let edge = x == x0 || y == y0 || x == x1 - 1 || y == y1 - 1;
                fb[y as usize * w + x as usize] =
                    if edge { 0xFF_F0F0F0 } else { 0xC0_101018 };
            }
        }
    }
}

fn center_text(fb: &mut [u32], w: usize, h: usize, y: i64, text: &str, scale: i64, c: u32) {
    let tw = (text.len() as i64) * 4 * scale - scale;
    let x = (w as i64 - tw) / 2;
    hud::text(fb, w, h, x + 1, y + 1, text, scale, 0xFF00_0000);
    hud::text(fb, w, h, x, y, text, scale, c);
}

/// Main menu: title + Play / Quit.
pub fn draw_main(fb: &mut [u32], w: usize, h: usize) {
    center_text(fb, w, h, h as i64 / 3, "RUSTCRAFT", 4, 0xFFFF_CC44);
    center_text(fb, w, h, h as i64 / 2, "PLAY", 2, 0xFFFFFFFF);
    center_text(fb, w, h, h as i64 / 2 + 20, "QUIT", 2, 0xFFB0B0B0);
    center_text(fb, w, h, h as i64 - 20, "ENTER OR CLICK PLAY", 1, 0xFF808080);
}

/// Pause menu overlay.
pub fn draw_pause(fb: &mut [u32], w: usize, h: usize) {
    panel(fb, w, h, w as i64 / 4, h as i64 / 4, (3 * w as i64) / 4, (3 * h as i64) / 4);
    center_text(fb, w, h, h as i64 / 3, "PAUSED", 3, 0xFFFFFFFF);
    center_text(fb, w, h, h as i64 / 2, "RESUME", 2, 0xFF90FF90);
    center_text(fb, w, h, h as i64 / 2 + 20, "QUIT", 2, 0xFFB0B0B0);
}

/// Inventory + crafting overlay: block grid and recipe list.
pub fn draw_inv(fb: &mut [u32], w: usize, h: usize, selected: usize) {
    panel(fb, w, h, 8, 8, w as i64 - 8, h as i64 - 8);
    center_text(fb, w, h, 14, "INVENTORY / CRAFT", 2, 0xFFFF_CC44);
    // Block grid: 16 entries in 2 columns of 8.
    for (i, &id) in hud::SLOTS.iter().enumerate() {
        let col = (i / 8) as i64;
        let row = (i % 8) as i64;
        let x = 20 + col * 180;
        let y = 40 + row * 14;
        let sel = i == selected;
        let c = if sel { 0xFFFF_FF00 } else { 0xFFE0E0E0 };
        hud::text(fb, w, h, x, y, hud::name(id), 1, c);
    }
    // Recipe list.
    let ry = h as i64 - 70;
    center_text(fb, w, h, ry - 12, "CRAFT: 3 SAND+1 DIRT>STONE", 1, 0xFF90FF90);
    center_text(fb, w, h, ry, "2 LOG>4 PLANKS  2 PLANKS>STICKS", 1, 0xFF90FF90);
    center_text(fb, w, h, ry + 12, "2 STONE>COBBLE  4 PLANKS+2 STONE>FURNACE", 1, 0xFF90FF90);
}