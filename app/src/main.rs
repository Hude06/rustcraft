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
const FB_W: usize = 400;
const FB_H: usize = 225;
const FOV: f64 = 1.1;
const EYE: f64 = 1.62;
/// Max block-reach for destroy/place.
const REACH: f64 = 5.0;
/// Player half-width / height, mirrors the engine's collision box.
const HALF: f64 = 0.3;
const PHEIGHT: f64 = 1.8;

struct App {
    engine: Engine,
    cols: HashMap<(i64, i64), [u16; 128]>,
    tick: u64,
    yaw: f64,
    pitch: f64,
    keys: HashSet<String>,
    jump: bool,
    fb: Vec<u32>,
    last: Instant,
    acc: f64,
    last_mouse: Option<(f64, f64)>,
    /// Hotbar slot selected (0..9).
    selected: usize,
    /// True while the cursor is grabbed (mouse-look active).
    grabbed: bool,
    /// Engine ops queued by clicks, drained on the next sim step.
    pending: Vec<(String, (i64, i64, i64))>,
    // softbuffer resources, created once and reused across frames. The Surface
    // owns the Window, so nothing borrows `self`.
    ctx: Option<softbuffer::Context<OwnedDisplayHandle>>,
    surface: Option<softbuffer::Surface<OwnedDisplayHandle, Window>>,
    surf_w: u32,
    surf_h: u32,
}

impl App {
    fn new() -> App {
        App {
            engine: Engine::new(seed()),
            cols: HashMap::new(),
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
            grabbed: false,
            pending: Vec::new(),
            ctx: None,
            surface: None,
            surf_w: 0,
            surf_h: 0,
        }
    }

    fn window(&self) -> Option<&Window> {
        self.surface.as_ref().map(|s| s.window())
    }

    fn column(&mut self, x: i64, z: i64) -> [u16; 128] {
        *self
            .cols
            .entry((x, z))
            .or_insert_with(|| terrain_column(seed(), x, z))
    }

    fn block(&mut self, x: i64, y: i64, z: i64) -> u16 {
        if y < 0 || y >= 128 {
            return AIR;
        }
        self.column(x, z)[y as usize]
    }

    /// Write a block into the render mirror (the engine gets the same change
    /// via its op vocabulary on the next step).
    fn set_block(&mut self, x: i64, y: i64, z: i64, id: u16) {
        if y < 0 || y >= 128 {
            return;
        }
        let mut c = self.column(x, z);
        c[y as usize] = id;
        self.cols.insert((x, z), c);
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
    fn target(&mut self) -> Option<interact::Hit> {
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

        for py in 0..FB_H {
            let v = (1.0 - 2.0 * py as f64 / FB_H as f64) * tanf;
            for px in 0..FB_W {
                let u = (2.0 * px as f64 / FB_W as f64 - 1.0) * tanf * aspect;
                let dx = fx + rx * u + ux * v;
                let dy = fy + uy * v;
                let dz = fz + rz * u + uz * v;
                let (mut x, mut y, mut z) = (ex, ey, ez);
                let mut hit = AIR;
                let mut steps = 0;
                let mut hx = 0i64;
                let mut hy = 0i64;
                let mut hz = 0i64;
                while steps < 160 {
                    let ix = x.floor() as i64;
                    let iy = y.floor() as i64;
                    let iz = z.floor() as i64;
                    let b = self.block(ix, iy, iz);
                    if b != AIR {
                        hit = b;
                        hx = ix;
                        hy = iy;
                        hz = iz;
                        break;
                    }
                    x += dx * 0.25;
                    y += dy * 0.25;
                    z += dz * 0.25;
                    steps += 1;
                }
                let c = if hit != AIR {
                    // Local coords within the hit block, in 0..1.
                    let lx = x - hx as f64;
                    let ly = y - hy as f64;
                    let lz = z - hz as f64;
                    // Pick the face from the dominant ray axis.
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
                    let (r, g, b) =
                        textures::texel(hit, face, (tu * 16.0) as u32, (tv * 16.0) as u32);
                    let dist01 = (steps as f64 / 160.0).clamp(0.0, 1.0);
                    let (mut r, mut g, mut b) = sky::apply_fog((r, g, b), dist01);
                    // Brighten the targeted block so it reads as selected.
                    if let Some(t) = target {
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
                    // Sky with a soft warm halo around the sun disc.
                    let (mut sr, mut sg, mut sb) = sky::sky_color(dy);
                    if let Some(g) = sky::sun_glow((dx, dy, dz), 0.93) {
                        let k = g * 0.55;
                        sr = (sr as f64 + (255.0 - sr as f64) * k) as u8;
                        sg = (sg as f64 + (244.0 - sg as f64) * k) as u8;
                        sb = (sb as f64 + (214.0 - sb as f64) * k) as u8;
                    }
                    (sr, sg, sb)
                };
                self.fb[py * FB_W + px] =
                    0xFF00_0000 | ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | (c.2 as u32);
            }
        }
        let cx = FB_W / 2;
        let cyy = FB_H / 2;
        for d in 0..9usize {
            let off = d as isize - 4;
            self.fb[cyy * FB_W + (cx as isize + off) as usize] = u32::MAX;
            self.fb[(cyy as isize + off) as usize * FB_W + cx] = u32::MAX;
        }
        hud::draw(&mut self.fb, FB_W, FB_H, self.selected);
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
                    .with_title("Emberfall")
                    .with_inner_size(LogicalSize::new(800, 450)),
            )
            .expect("create window");
        // Build the softbuffer resources immediately, transferring the window
        // into the Surface so it is owned and never borrows `self`.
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
                            } else if let Some(d) = l.chars().next().filter(|ch| ch.is_ascii_digit())
                            {
                                if d != '0' {
                                    self.selected = (d as usize - 1).min(8);
                                }
                            }
                        }
                        Key::Named(NamedKey::Space) => self.jump = true,
                        Key::Named(NamedKey::Escape) => self.set_grabbed(false),
                        _ => {}
                    }
                }
                ElementState::Released => {
                    if let Key::Character(c) = &event.logical_key {
                        self.keys.remove(&c.to_lowercase());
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
                self.render();
                self.present();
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