//! emberfall-app — a playable windowed front-end for the Emberfall engine.
//!
//! Drives `rustcraft::sim::Engine` at a fixed 20 ticks/second and renders the
//! voxel world with a small software raycaster into a softbuffer surface.
//! Controls: WASD move, Space jump, mouse-look (click to grab the cursor).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use rustcraft::sim::{terrain_column, Engine, Input, AIR};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, OwnedDisplayHandle};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};

mod hud;
mod interact;
mod menu;
mod gpu;
mod sky;
mod textures;

/// World seed. Override with the EMBERFALL_SEED env var (decimal).
fn seed() -> u64 {
    std::env::var("EMBERFALL_SEED")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(1234)
}
const TPS: f64 = 20.0;
const FB_W: usize = 160;
const FB_H: usize = 90;
/// Half-width of the windowed terrain cache (columns each side of player).
const WIN_R: i64 = 40;
/// Raymarch step size and max steps (tuned for speed; larger step = fewer
/// iterations, reach = STEP*MAX_STEPS).
const STEP: f64 = 0.8;
const MAX_STEPS: usize = 56;

/// Immutable per-frame camera + world view, shared by render threads.
struct Cam<'a> {
    ex: f64,
    ey: f64,
    ez: f64,
    fx: f64,
    fy: f64,
    fz: f64,
    rx: f64,
    rz: f64,
    ux: f64,
    uy: f64,
    uz: f64,
    tanf: f64,
    aspect: f64,
    target: Option<interact::Hit>,
    ov: &'a HashMap<(i64, i64, i64), u16>,
    win: &'a Vec<[u16; 128]>,
    base: (i64, i64),
}

impl<'a> Cam<'a> {
    #[inline]
    fn block(&self, x: i64, y: i64, z: i64) -> u16 {
        if y < 0 || y >= 128 {
            return AIR;
        }
        if !self.ov.is_empty() {
            if let Some(&id) = self.ov.get(&(x, y, z)) {
                return id;
            }
        }
        let dx = x - self.base.0;
        let dz = z - self.base.1;
        if dx.abs() <= WIN_R && dz.abs() <= WIN_R {
            let s = (2 * WIN_R + 1) as usize;
            self.win[(dz + WIN_R) as usize * s + (dx + WIN_R) as usize][y as usize]
        } else {
            terrain_column(seed(), x, z)[y as usize]
        }
    }

    /// Trace one ray and write its colour into `out`.
    #[inline]
    fn trace_row(&self, py: usize, row: &mut [u32]) {
        for px in 0..FB_W {
            self.trace(px, py, row);
        }
    }

    /// Trace one ray and write its colour into `out`.
    #[inline]
    fn trace(&self, px: usize, py: usize, out: &mut [u32]) {
        let v = (1.0 - 2.0 * py as f64 / FB_H as f64) * self.tanf;
        let u = (2.0 * px as f64 / FB_W as f64 - 1.0) * self.tanf * self.aspect;
        let dx = self.fx + self.rx * u + self.ux * v;
        let dy = self.fy + self.uy * v;
        let dz = self.fz + self.rz * u + self.uz * v;
        let (mut x, mut y, mut z) = (self.ex, self.ey, self.ez);
        let mut hit = AIR;
        let mut steps = 0usize;
        let mut hx = 0i64;
        let mut hy = 0i64;
        let mut hz = 0i64;
        while steps < MAX_STEPS {
            let ix = x.floor() as i64;
            let iy = y.floor() as i64;
            let iz = z.floor() as i64;
            if dy > 0.0 && iy > 96 {
                break;
            }
            let b = self.block(ix, iy, iz);
            if b != AIR {
                hit = b;
                hx = ix;
                hy = iy;
                hz = iz;
                break;
            }
            x += dx * STEP;
            y += dy * STEP;
            z += dz * STEP;
            steps += 1;
        }
        let c = if hit != AIR {
            let lx = x - hx as f64;
            let ly = y - hy as f64;
            let lz = z - hz as f64;
            let (ax, ay, az) = (dx.abs(), dy.abs(), dz.abs());
            let (face, tu, tv) = if ay >= ax && ay >= az {
                if dy < 0.0 {
                    (0u8, lx, lz)
                } else {
                    (1u8, lx, lz)
                }
            } else if ax >= az {
                if dx < 0.0 {
                    (2u8, lz, ly)
                } else {
                    (3u8, lz, ly)
                }
            } else if dz < 0.0 {
                (4u8, lx, ly)
            } else {
                (5u8, lx, ly)
            };
            let (mut r, mut g, mut b) = if steps > 40 {
                textures::texel(hit, face, 8, 8)
            } else {
                textures::texel(hit, face, (tu * 16.0) as u32, (tv * 16.0) as u32)
            };
            let dist01 = (steps as f64 / MAX_STEPS as f64).clamp(0.0, 1.0);
            let (mut r, mut g, mut b) = sky::apply_fog((r, g, b), dist01);
            if let Some(t) = self.target {
                if t.x == hx && t.y == hy && t.z == hz {
                    r = ((r as f32 * 1.4 + 40.0) as u32).min(255) as u8;
                    g = ((g as f32 * 1.4 + 40.0) as u32).min(255) as u8;
                    b = ((b as f32 * 1.4 + 40.0) as u32).min(255) as u8;
                }
            }
            (r, g, b)
        } else if let Some((sr, sg, sb)) = sky::sun((dx, dy, dz), 0.9992) {
            (sr, sg, sb)
        } else {
            let (mut sr, mut sg, mut sb) = sky::sky_color(dy);
            if let Some(g) = sky::sun_glow((dx, dy, dz), 0.93) {
                let k = g * 0.55;
                sr = (sr as f64 + (255.0 - sr as f64) * k) as u8;
                sg = (sg as f64 + (244.0 - sg as f64) * k) as u8;
                sb = (sb as f64 + (214.0 - sb as f64) * k) as u8;
            }
            (sr, sg, sb)
        };
        out[px] = 0xFF00_0000 | ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | (c.2 as u32);
    }
}

const FOV: f64 = 1.1;
const EYE: f64 = 1.62;
/// Max block-reach for destroy/place.
const REACH: f64 = 5.0;
/// Player half-width / height, mirrors the engine's collision box.
const HALF: f64 = 0.3;
const PHEIGHT: f64 = 1.8;

struct App {
    engine: Engine,
    /// Player edits that override terrain (x,y,z -> block id).
    overrides: HashMap<(i64, i64, i64), u16>,
    /// Windowed terrain cache: (2*WIN_R+1)^2 columns centred on the player's
    /// column, refilled only when the player crosses a column boundary. This
    /// removes a HashMap lookup from the per-step raymarch hot path.
    win: Vec<[u16; 128]>,
    win_base: (i64, i64),
    tick: u64,
    yaw: f64,
    pitch: f64,
    keys: HashSet<String>,
    jump: bool,
    fb: Vec<u32>,
    last: Instant,
    acc: f64,
    last_mouse: Option<(f64, f64)>,
    /// Hotbar slot selected (0..16).
    selected: usize,
    /// Current menu screen.
    screen: menu::Screen,
    /// True while the cursor is grabbed (mouse-look active).
    grabbed: bool,
    /// Engine ops queued by clicks, drained on the next sim step.
    pending: Vec<(String, (i64, i64, i64))>,
    // softbuffer resources, created once and reused across frames. The Surface
    // owns the Window, so nothing borrows `self`.
    ctx: Option<softbuffer::Context<OwnedDisplayHandle>>,
    surface: Option<softbuffer::Surface<OwnedDisplayHandle, Window>>,
    gpu: Option<gpu::Gpu>,
    /// Leaked window reference used when the GPU path owns rendering.
    win_ref: Option<&'static Window>,
    surf_w: u32,
    surf_h: u32,
    /// FPS measurement (frame count and time of last sample).
    fps_frames: u32,
    fps_t: Instant,
}

impl App {
    fn new() -> App {
        App {
            engine: Engine::new(seed()),
            overrides: HashMap::new(),
            win: vec![[0u16; 128]; ((2 * WIN_R + 1) * (2 * WIN_R + 1)) as usize],
            win_base: (i64::MIN, i64::MIN),
            tick: 0,
            yaw: 0.0,
            pitch: 0.0,
            keys: HashSet::new(),
            jump: false,
            fb: vec![0u32; FB_W * FB_H],
            last: Instant::now(),
            acc: 0.0,
            last_mouse: None,
            selected: 0,
            screen: menu::Screen::Main,
            grabbed: false,
            pending: Vec::new(),
            ctx: None,
            surface: None,
            gpu: None,
            win_ref: None,
            surf_w: 0,
            surf_h: 0,
            fps_frames: 0,
            fps_t: Instant::now(),
        }
    }

    fn window(&self) -> Option<&Window> {
        if let Some(s) = self.surface.as_ref() {
            return Some(s.window());
        }
        self.win_ref
    }

    /// Refill the windowed terrain cache centred on (cx,cz) if needed.
    fn ensure_window(&mut self, cx: i64, cz: i64) {
        if self.win_base == (cx, cz) {
            return;
        }
        let s = (2 * WIN_R + 1) as usize;
        for j in 0..s {
            for i in 0..s {
                let x = cx - WIN_R + i as i64;
                let z = cz - WIN_R + j as i64;
                self.win[j * s + i] = terrain_column(seed(), x, z);
            }
        }
        self.win_base = (cx, cz);
    }

    /// Read a block: overrides first, then the window cache, then terrain.
    fn block(&self, x: i64, y: i64, z: i64) -> u16 {
        if y < 0 || y >= 128 {
            return AIR;
        }
        if !self.overrides.is_empty() {
            if let Some(&id) = self.overrides.get(&(x, y, z)) {
                return id;
            }
        }
        let cx = self.win_base.0;
        let cz = self.win_base.1;
        let dx = x - cx;
        let dz = z - cz;
        if dx.abs() <= WIN_R && dz.abs() <= WIN_R {
            let s = (2 * WIN_R + 1) as usize;
            self.win[(dz + WIN_R) as usize * s + (dx + WIN_R) as usize][y as usize]
        } else {
            terrain_column(seed(), x, z)[y as usize]
        }
    }

    /// Write a block into the render mirror (the engine gets the same change
    /// via its op vocabulary on the next step).
    fn set_block(&mut self, x: i64, y: i64, z: i64, id: u16) {
        if y < 0 || y >= 128 {
            return;
        }
        self.overrides.insert((x, y, z), id);
    }

    /// View direction (unit) from yaw/pitch.
    fn view_dir(&self) -> (f64, f64, f64) {
        let cp = self.pitch.cos();
        (
            self.yaw.sin() * cp,
            self.pitch.sin(),
            self.yaw.cos() * cp,
        )
    }

    /// DDA raycast from the eye for block targeting.
    fn target(&self) -> Option<interact::Hit> {
        let (dx, dy, dz) = self.view_dir();
        let ex = self.engine.x();
        let ey = self.engine.y() + EYE;
        let ez = self.engine.z();
        interact::raycast(
            |x, y, z| self.block(x, y, z),
            ex, ey, ez, dx, dy, dz, REACH,
        )
    }

    /// True if the voxel cell (bx,by,bz) intersects the player AABB.
    fn hits_player(&self, bx: i64, by: i64, bz: i64) -> bool {
        let px = self.engine.x();
        let py = self.engine.y();
        let pz = self.engine.z();
        (bx as f64) < px + HALF
            && (bx + 1) as f64 > px - HALF
            && (by as f64) < py + PHEIGHT
            && (by + 1) as f64 > py
            && (bz as f64) < pz + HALF
            && (bz + 1) as f64 > pz - HALF
    }

    /// Engine op that places a given block id. The engine's placement
    /// vocabulary is limited (use→MOSS, water→WATER, spark→CORE); for the
    /// other ids we send "use" so the engine still gains a solid block at
    /// the spot — the render mirror keeps the selected id, so solidity and
    /// position stay consistent even if the engine-side id differs.
    fn place_op(id: u16) -> &'static str {
        match id {
            8 => "water",
            4 => "spark",
            _ => "use",
        }
    }

    fn destroy(&mut self) {
        if let Some(h) = self.target() {
            self.set_block(h.x, h.y, h.z, AIR);
            self.pending.push(("attack".into(), (h.x, h.y, h.z)));
        }
    }

    fn place(&mut self) {
        let Some(h) = self.target() else { return };
        let id = hud::SLOTS[self.selected];
        // Only into empty cells, and never inside the player.
        if self.block(h.px, h.py, h.pz) != AIR {
            return;
        }
        if self.hits_player(h.px, h.py, h.pz) {
            return;
        }
        self.set_block(h.px, h.py, h.pz, id);
        self.pending
            .push((Self::place_op(id).into(), (h.px, h.py, h.pz)));
    }

    fn set_grabbed(&mut self, grabbed: bool) {
        self.grabbed = grabbed;
        if let Some(w) = self.window() {
            let _ = w.set_cursor_grab(if grabbed {
                CursorGrabMode::Confined
            } else {
                CursorGrabMode::None
            });
        }
    }

    fn sim_step(&mut self) {
        let f = (self.keys.contains("w") as i32 as f64) - (self.keys.contains("s") as i32 as f64);
        let s = (self.keys.contains("d") as i32 as f64) - (self.keys.contains("a") as i32 as f64);
        let fx = self.yaw.sin();
        let fz = self.yaw.cos();
        let rx = self.yaw.cos();
        let rz = -self.yaw.sin();
        let dx = fx * f + rx * s;
        let dz = fz * f + rz * s;
        let mut inputs = vec![Input {
            tick: self.tick,
            op: "move".into(),
            dx,
            dz,
            target: None,
            recipe: None,
        }];
        if self.jump {
            inputs.push(Input {
                tick: self.tick,
                op: "jump".into(),
                dx: 0.0,
                dz: 0.0,
                target: None,
                recipe: None,
            });
            self.jump = false;
        }
        if self.keys.contains("ctrl") {
            inputs.push(Input {
                tick: self.tick,
                op: "sprint".into(),
                dx: 0.0,
                dz: 0.0,
                target: None,
                recipe: None,
            });
        }
        if self.keys.contains("shift") {
            inputs.push(Input {
                tick: self.tick,
                op: "sneak".into(),
                dx: 0.0,
                dz: 0.0,
                target: None,
                recipe: None,
            });
        }
        for (op, (x, y, z)) in self.pending.drain(..) {
            inputs.push(Input {
                tick: self.tick,
                op,
                dx: 0.0,
                dz: 0.0,
                target: Some((x, y, z)),
                recipe: None,
            });
        }
        self.engine.step(&inputs);
        self.tick += 1;
    }

    fn render(&mut self) {
        let ex = self.engine.x();
        let ey = self.engine.y() + EYE;
        let ez = self.engine.z();
        let cy = self.yaw.cos();
        let sy = self.yaw.sin();
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let fx = sy * cp;
        let fy = sp;
        let fz = cy * cp;
        let rx = cy;
        let rz = -sy;
        let ux = sy * sp;
        let uy = cp;
        let uz = cy * sp;
        let aspect = FB_W as f64 / FB_H as f64;
        let tanf = (FOV * 0.5).tan();
        // Targeted block for the highlight (computed once per frame).
        let target = self.target();
        // Keep the terrain window centred on the player this frame.
        self.ensure_window(ex.floor() as i64, ez.floor() as i64);

        let cam = Cam {
            ex, ey, ez, fx, fy, fz, rx, rz, ux, uy, uz, tanf, aspect, target,
            ov: &self.overrides,
            win: &self.win,
            base: self.win_base,
        };
        // Parallel render: split rows across cores.
        let n = std::thread::available_parallelism()
            .map(|v| v.get())
            .unwrap_or(4)
            .min(8);
        let chunk = FB_H.div_ceil(n);
        let mut rows: Vec<&mut [u32]> = self.fb.chunks_mut(FB_W).collect();
        let camref = &cam;
        std::thread::scope(|s| {
            for (i, group) in rows.chunks_mut(chunk).enumerate() {
                let py0 = i * chunk;
                s.spawn(move || {
                    for (k, row) in group.iter_mut().enumerate() {
                        camref.trace_row(py0 + k, row);
                    }
                });
            }
        });
        let cx = FB_W / 2;
        let cyy = FB_H / 2;
        for d in 0..9usize {
            let off = d as isize - 4;
            self.fb[cyy * FB_W + (cx as isize + off) as usize] = u32::MAX;
            self.fb[(cyy as isize + off) as usize * FB_W + cx] = u32::MAX;
        }
        hud::draw(&mut self.fb, FB_W, FB_H, self.selected);
        match self.screen {
            menu::Screen::Main => menu::draw_main(&mut self.fb, FB_W, FB_H),
            menu::Screen::Pause => menu::draw_pause(&mut self.fb, FB_W, FB_H),
            menu::Screen::Inv => menu::draw_inv(&mut self.fb, FB_W, FB_H, self.selected),
            menu::Screen::Play => {}
        }
        // Debug: dump the framebuffer to a PGM when EMBERFALL_DUMP is set.
        if std::env::var_os("EMBERFALL_DUMP").is_some() {
            let mut out = Vec::with_capacity(FB_W * FB_H * 3 + 32);
            let header = format!("P5\n{} {}\n255\n", FB_W, FB_H);
            out.extend_from_slice(header.as_bytes());
            for &px in self.fb.iter() {
                out.push((px >> 16) as u8);
                out.push((px >> 8) as u8);
                out.push(px as u8);
            }
            let _ = std::fs::write("/tmp/emberfall.pgm", out);
        }
    }

    fn present(&mut self) {
        // The context and surface are created once in `resumed` and reused.
        if self.surface.is_none() {
            return;
        }
        let Some(window) = self.window() else {
            return;
        };
        let size = window.inner_size();
        let sw = size.width.max(1) as u32;
        let sh = size.height.max(1) as u32;
        if sw == 0 || sh == 0 {
            return;
        }
        if sw != self.surf_w || sh != self.surf_h {
            let surface = self.surface.as_mut().unwrap();
            if surface
                .resize(
                    std::num::NonZeroU32::new(sw).unwrap(),
                    std::num::NonZeroU32::new(sh).unwrap(),
                )
                .is_err()
            {
                return;
            }
            self.surf_w = sw;
            self.surf_h = sh;
        }
        let surface = self.surface.as_mut().unwrap();
        let Ok(mut buf) = surface.buffer_mut() else {
            return;
        };
        let bw = buf.width().get() as usize;
        let bh = buf.height().get() as usize;
        if bw == 0 || bh == 0 || bw > FB_W * 4 || bh > FB_H * 4 {
            return;
        }
        for y in 0..bh {
            let sy = y * FB_H / bh;
            for x in 0..bw {
                let sx = x * FB_W / bw;
                buf[y * bw + x] = self.fb[sy * FB_W + sx];
            }
        }
        let _ = buf.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.surface.is_some() {
            return;
        }
        let window = event_loop
            .create_window(
                WindowAttributes::default()
                    .with_title("Rustcraft")
                    .with_inner_size(LogicalSize::new(800, 450)),
            )
            .expect("create window");
        // Build the softbuffer resources immediately, transferring the window
        // into the Surface so it is owned and never borrows `self`.
        // Try the GPU path first (while we still hold the window reference).
        let use_gpu = std::env::var("EMBERFALL_GPU").unwrap_or_else(|_| "1".into()) != "0";
        if use_gpu {
            // Leak the window so the wgpu surface can be 'static; the GPU path
            // owns rendering and does not use softbuffer.
            let w: &'static Window = Box::leak(Box::new(window));
            self.win_ref = Some(w);
            self.gpu = gpu::Gpu::new(w);
            if let Some(w) = self.window() {
                w.request_redraw();
            }
            return;
        }
        let display = event_loop.owned_display_handle();
        let ctx = softbuffer::Context::new(display).expect("softbuffer context");
        let surface = softbuffer::Surface::new(&ctx, window).expect("softbuffer surface");
        self.ctx = Some(ctx);
        self.surface = Some(surface);
        if let Some(w) = self.window() {
            w.request_redraw();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. } => match event.state {
                ElementState::Pressed => {
                    match &event.logical_key {
                        Key::Character(c) => {
                            let l = c.to_lowercase();
                            if l == "w" || l == "a" || l == "s" || l == "d" {
                                self.keys.insert(l);
                            } else if l == "e" {
                                if self.screen == menu::Screen::Play {
                                    self.screen = menu::Screen::Inv;
                                } else if self.screen == menu::Screen::Inv {
                                    self.screen = menu::Screen::Play;
                                }
                            } else if let Some(d) = l.chars().next().filter(|ch| ch.is_ascii_digit())
                            {
                                if d != '0' {
                                    self.selected = (d as usize - 1).min(15);
                                }
                            }
                        }
                        Key::Named(NamedKey::Space) => self.jump = true,
                        Key::Named(NamedKey::Control) => {
                            self.keys.insert("ctrl".into());
                        }
                        Key::Named(NamedKey::Shift) => {
                            self.keys.insert("shift".into());
                        }
                        Key::Named(NamedKey::Enter) => {
                            if self.screen == menu::Screen::Main {
                                self.screen = menu::Screen::Play;
                            }
                        }
                        Key::Named(NamedKey::Escape) => match self.screen {
                            menu::Screen::Play => self.screen = menu::Screen::Pause,
                            menu::Screen::Pause => self.screen = menu::Screen::Play,
                            menu::Screen::Inv => self.screen = menu::Screen::Play,
                            menu::Screen::Main => {}
                        },
                        Key::Character(c) if c.to_lowercase() == "e" => {}
                        _ => {}
                    }
                }
                ElementState::Released => {
                    if let Key::Character(c) = &event.logical_key {
                        self.keys.remove(&c.to_lowercase());
                    }
                    match &event.logical_key {
                        Key::Named(NamedKey::Control) => {
                            self.keys.remove("ctrl");
                        }
                        Key::Named(NamedKey::Shift) => {
                            self.keys.remove("shift");
                        }
                        _ => {}
                    }
                }
            },
            WindowEvent::CursorMoved { position, .. } => {
                let (mx, my) = (position.x, position.y);
                if self.grabbed {
                    if let Some((lx, ly)) = self.last_mouse {
                        self.yaw += (mx - lx) * 0.02;
                        self.pitch = (self.pitch - (my - ly) * 0.02).clamp(-1.4, 1.4);
                    }
                }
                self.last_mouse = Some((mx, my));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if state != ElementState::Pressed {
                    return;
                }
                if self.screen != menu::Screen::Play {
                    if button == MouseButton::Left {
                        if self.screen == menu::Screen::Main
                            || self.screen == menu::Screen::Pause
                        {
                            self.screen = menu::Screen::Play;
                        }
                    }
                    return;
                }
                match button {
                    MouseButton::Left => {
                        if self.grabbed {
                            self.destroy();
                        } else {
                            self.set_grabbed(true);
                        }
                    }
                    MouseButton::Right => {
                        if self.grabbed {
                            self.place();
                        } else {
                            self.set_grabbed(true);
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(self.last).as_secs_f64();
                self.last = now;
                self.acc += dt;
                let step_dt = 1.0 / TPS;
                let mut guard = 0;
                while self.acc >= step_dt && guard < 8 {
                    self.sim_step();
                    self.acc -= step_dt;
                    guard += 1;
                }
                let t0 = Instant::now();
                let mut gpu_ok = false;
                self.ensure_window(self.engine.x().floor() as i64, self.engine.z().floor() as i64);
                if let Some(g) = self.gpu.as_mut() {
                    let cy = self.yaw.cos();
                    let sy = self.yaw.sin();
                    let cp = self.pitch.cos();
                    let sp = self.pitch.sin();
                    let u = gpu::Uniforms {
                        eye: [self.engine.x() as f32, (self.engine.y() + EYE) as f32, self.engine.z() as f32],
                        _p0: 0.0,
                        right: [cy as f32, 0.0, (-sy) as f32],
                        _p1: 0.0,
                        up: [(sy * sp) as f32, cp as f32, (cy * sp) as f32],
                        _p2: 0.0,
                        fwd: [(sy * cp) as f32, sp as f32, (cy * cp) as f32],
                        _p3: 0.0,
                        tanf: (FOV * 0.5).tan() as f32,
                        aspect: (FB_W as f64 / FB_H as f64) as f32,
                        step: STEP as f32,
                        maxsteps: MAX_STEPS as f32,
                        base_x: self.win_base.0 as i32,
                        base_z: self.win_base.1 as i32,
                        _p4: 0,
                        _p5: 0,
                    };
                    gpu_ok = g
                        .render(&u, &self.win, self.win_base)
                        .map(|()| true)
                        .unwrap_or(false);
                }
                let t1 = Instant::now();
                if !gpu_ok {
                    self.render();
                }
                let t1b = Instant::now();
                if !gpu_ok {
                    self.present();
                }
                let t2 = t1b;
                // FPS readout when EMBERFALL_FPS is set.
                self.fps_frames += 1;
                if std::env::var_os("EMBERFALL_FPS").is_some() {
                    let el = self.fps_t.elapsed().as_secs_f64();
                    if el >= 1.0 {
                        eprintln!(
                            "fps: {:.1} render: {:.2}ms present: {:.2}ms",
                            self.fps_frames as f64 / el,
                            (t1 - t0).as_secs_f64() * 1e3,
                            (t2 - t1).as_secs_f64() * 1e3
                        );
                        self.fps_frames = 0;
                        self.fps_t = Instant::now();
                    }
                }
                if let Some(w) = self.window() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    // Leave a trace on stderr if the app panics.
    std::panic::set_hook(Box::new(|info| {
        eprintln!("emberfall-app panicked: {info}");
        if let Some(loc) = info.location() {
            eprintln!("  at {}:{}:{}", loc.file(), loc.line(), loc.column());
        }
    }));
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run");
    let _ = Duration::from_secs(0);
}