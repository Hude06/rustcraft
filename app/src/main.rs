//! emberfall-app — a playable windowed front-end for the Emberfall engine.
//!
//! Drives `rustcraft::sim::Engine` at a fixed 20 ticks/second and renders the
//! voxel world with a small software raycaster into a softbuffer surface.
//! Controls: WASD move, Space jump, mouse-look (click to grab the cursor).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use rustcraft::sim::{
    terrain_column, Engine, Input, AIR, BARK, CORE, LEAF, LOAM, MOSS, ROCK, TURF, WATER, WIRE,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};

const SEED: u64 = 1234;
const TPS: f64 = 20.0;
const FB_W: usize = 400;
const FB_H: usize = 225;
const FOV: f64 = 1.1;
const EYE: f64 = 1.62;

fn block_color(id: u16) -> (u8, u8, u8) {
    match id {
        TURF => (96, 140, 70),
        LOAM => (110, 84, 58),
        ROCK => (110, 110, 116),
        CORE => (230, 150, 60),
        BARK => (92, 66, 44),
        LEAF => (70, 160, 90),
        MOSS => (120, 200, 120),
        WATER => (50, 110, 200),
        WIRE => (200, 60, 60),
        _ => (200, 60, 200),
    }
}

struct App {
    window: Option<Window>,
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
}

impl App {
    fn new() -> App {
        App {
            window: None,
            engine: Engine::new(SEED),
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
        }
    }

    fn column(&mut self, x: i64, z: i64) -> [u16; 128] {
        *self
            .cols
            .entry((x, z))
            .or_insert_with(|| terrain_column(SEED, x, z))
    }

    fn block(&mut self, x: i64, y: i64, z: i64) -> u16 {
        if y < 0 || y >= 128 {
            return AIR;
        }
        self.column(x, z)[y as usize]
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
                while steps < 160 {
                    let ix = x.floor() as i64;
                    let iy = y.floor() as i64;
                    let iz = z.floor() as i64;
                    let b = self.block(ix, iy, iz);
                    if b != AIR {
                        hit = b;
                        break;
                    }
                    x += dx * 0.25;
                    y += dy * 0.25;
                    z += dz * 0.25;
                    steps += 1;
                }
                let c = if hit != AIR {
                    let (r, g, bl) = block_color(hit);
                    let shade = (1.0 - steps as f64 / 160.0).max(0.25);
                    (
                        (r as f64 * shade) as u32,
                        (g as f64 * shade) as u32,
                        (bl as f64 * shade) as u32,
                    )
                } else {
                    let t = (dy * 0.5 + 0.5).clamp(0.0, 1.0);
                    (
                        (40.0 + 60.0 * t) as u32,
                        (70.0 + 80.0 * t) as u32,
                        (120.0 + 100.0 * t) as u32,
                    )
                };
                self.fb[py * FB_W + px] = 0xFF00_0000 | (c.0 << 16) | (c.1 << 8) | c.2;
            }
        }
        let cx = FB_W / 2;
        let cyy = FB_H / 2;
        for d in 0..9usize {
            let off = d as isize - 4;
            self.fb[cyy * FB_W + (cx as isize + off) as usize] = u32::MAX;
            self.fb[(cyy as isize + off) as usize * FB_W + cx] = u32::MAX;
        }
    }

    fn present(&mut self) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let Ok(ctx) = softbuffer::Context::new(window) else {
            return;
        };
        let Ok(mut surface) = softbuffer::Surface::new(&ctx, window) else {
            return;
        };
        let size = window.inner_size();
        let sw = std::num::NonZeroU32::new(size.width.max(1) as u32).unwrap();
        let sh = std::num::NonZeroU32::new(size.height.max(1) as u32).unwrap();
        if surface.resize(sw, sh).is_err() {
            return;
        }
        let Ok(mut buf) = surface.buffer_mut() else {
            return;
        };
        let bw = buf.width().get() as usize;
        let bh = buf.height().get() as usize;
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
        if self.window.is_some() {
            return;
        }
        let window = event_loop
            .create_window(
                WindowAttributes::default()
                    .with_title("Emberfall")
                    .with_inner_size(LogicalSize::new(800, 450)),
            )
            .expect("create window");
        self.window = Some(window);
        if let Some(w) = self.window.as_ref() {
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
                            }
                        }
                        Key::Named(NamedKey::Space) => self.jump = true,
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
                if let Some((lx, ly)) = self.last_mouse {
                    self.yaw += (mx - lx) * 0.02;
                    self.pitch = (self.pitch - (my - ly) * 0.02).clamp(-1.4, 1.4);
                }
                self.last_mouse = Some((mx, my));
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(w) = self.window.as_ref() {
                    let _ = w.set_cursor_grab(if state == ElementState::Pressed {
                        CursorGrabMode::Confined
                    } else {
                        CursorGrabMode::None
                    });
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
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run");
    let _ = Duration::from_secs(0);
}
