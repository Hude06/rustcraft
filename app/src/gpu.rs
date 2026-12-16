//! wgpu GPU raymarch renderer for Emberfall.
//!
//! Replaces the CPU software raycaster with a fragment shader that performs
//! the same voxel DDA against a 3D terrain texture uploaded from the engine's
//! windowed column cache. Falls back to `None` (CPU path) when no GPU adapter
//! or surface is available.

use bytemuck::{Pod, Zeroable};

/// Per-frame camera + raymarch uniforms.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct Uniforms {
    pub eye: [f32; 3],
    pub _p0: f32,
    pub right: [f32; 3],
    pub _p1: f32,
    pub up: [f32; 3],
    pub _p2: f32,
    pub fwd: [f32; 3],
    pub _p3: f32,
    pub tanf: f32,
    pub aspect: f32,
    pub step: f32,
    pub maxsteps: f32,
    pub base_x: i32,
    pub base_z: i32,
    pub _p4: i32,
    pub _p5: i32,
}

const SHADER: &str = r#"
struct Uniforms {
    eye: vec3f, _p0: f32,
    right: vec3f, _p1: f32,
    up: vec3f, _p2: f32,
    fwd: vec3f, _p3: f32,
    tanf: f32, aspect: f32, step: f32, maxsteps: f32,
    base_x: i32, base_z: i32, _p4: i32, _p5: i32,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var terrain: texture_3d<f32>;

struct VOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f };

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VOut {
    // Fullscreen triangle.
    var p = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
    var o = array<vec2f, 3>(vec2f(0.0, 0.0), vec2f(2.0, 0.0), vec2f(0.0, 2.0));
    let x = p[vi];
    var out: VOut;
    out.pos = vec4f(x, 0.0, 1.0);
    out.uv = o[vi];
    return out;
}

fn solid(x: i32, y: i32, z: i32) -> f32 {
    if y < 0 || y >= 128 { return 0.0; }
    let t: f32 = textureLoad(terrain, vec3i(x, y, z), 0).x;
    return t;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4f {
    let ndc = in.uv * 2.0 - 1.0;
    let dx = u.fwd.x + u.right.x * ndc.x * u.aspect * u.tanf + u.up.x * ndc.y * u.tanf;
    let dy = u.fwd.y + u.right.y * ndc.x * u.aspect * u.tanf + u.up.y * ndc.y * u.tanf;
    let dz = u.fwd.z + u.right.z * ndc.x * u.aspect * u.tanf + u.up.z * ndc.y * u.tanf;
    var p = u.eye;
    var hit = 0.0;
    var steps = 0;
    var hx = 0; var hy = 0; var hz = 0;
    loop {
        if steps >= i32(u.maxsteps) { break; }
        let ix = i32(floor(p.x));
        let iy = i32(floor(p.y));
        let iz = i32(floor(p.z));
        if dy > 0.0 && iy > 96 { break; }
        let b = solid(ix, iy, iz);
        if b > 0.5 { hit = b; hx = ix; hy = iy; hz = iz; break; }
        p = p + vec3f(dx, dy, dz) * u.step;
        steps = steps + 1;
    }
    var col: vec3f;
    if hit > 0.5 {
        // Simple face shading by dominant axis + distance fog.
        let ax = abs(dx); let ay = abs(dy); let az = abs(dz);
        var shade = 0.85;
        if ay >= ax && ay >= az { if dy < 0.0 { shade = 1.0; } else { shade = 0.66; } }
        else if ax >= az { shade = 0.78; }
        else { shade = 0.88; }
        let base = vec3f(0.45, 0.62, 0.35);
        col = base * shade;
        let d = clamp(f32(steps) / u.maxsteps, 0.0, 1.0);
        col = mix(col, vec3f(0.66, 0.75, 0.84), d * d * (3.0 - 2.0 * d));
    } else {
        let t = clamp(dy * 0.5 + 0.5, 0.0, 1.0);
        col = mix(vec3f(0.69, 0.77, 0.74), vec3f(0.26, 0.43, 0.74), t);
    }
    return vec4f(col, 1.0);
}
"#;

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    tex: wgpu::Texture,
    tex_view: wgpu::TextureView,
    dims: (u32, u32, u32),
}

impl Gpu {
    pub fn new(window: &'static winit::window::Window) -> Option<Gpu> {
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window).ok()?;
        let adapter = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            },
        ))?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("emberfall"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
            },
            None,
        ))
        .ok()?;
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("raymarch"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rp"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs",
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs",
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // 3D terrain texture, sized to the windowed column cache.
        let s = (2 * super::WIN_R as u32 + 1, 2 * super::WIN_R as u32 + 1, 128);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain"),
            size: wgpu::Extent3d {
                width: s.0,
                height: s.1,
                depth_or_array_layers: s.2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let tex_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ub"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&tex_view),
                },
            ],
        });

        Some(Gpu {
            device,
            queue,
            surface,
            config,
            pipeline,
            uniform_buf,
            bind_group,
            tex,
            tex_view,
            dims: s,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Upload the windowed column cache (with overrides applied) to the 3D
    /// texture.
    pub fn upload_terrain(&mut self, win: &[[u16; 128]], base: (i64, i64)) {
        let s = self.dims.0 as usize;
        let mut data = vec![0f32; s * s * 128];
        for j in 0..s {
            for i in 0..s {
                let col = &win[j * s + i];
                for y in 0..128 {
                    data[y * s * s + j * s + i] = col[y] as f32;
                }
            }
        }
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&data),
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * s as u32),
                rows_per_image: Some(s as u32),
            },
            wgpu::Extent3d {
                width: s as u32,
                height: s as u32,
                depth_or_array_layers: 128,
            },
        );
        let _ = base;
    }

    pub fn render(
        &mut self,
        u: &Uniforms,
        win: &[[u16; 128]],
        base: (i64, i64),
    ) -> Result<(), String> {
        self.upload_terrain(win, base);
        self.queue.write_buffer(&self.uniform_buf, 0, bytemuck::cast_slice(&[*u]));
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(e) => return Err(format!("surface: {e:?}")),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("enc") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rp"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(std::iter::once(enc.finish()));
        frame.present();
        Ok(())
    }
}