//! Zeichnet Pläne über die Grafikkarte: einmal aufbereiten, dann bei jeder Bewegung nur noch die Kamera ändern.

pub mod compile;
pub mod font;

pub use compile::{Compiled, compile};
pub use wgpu;

use compile::{Batch, Inst, fine_arcs};
use lumen_arch_core::geom::{Box2, p2};
use lumen_arch_core::scene::{Camera, Prim, Scene};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub weights: bool,
    /// Bildpunkte pro logischem Punkt.
    pub dp: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    center: [f32; 4],
    size: [f32; 2],
    k: f32,
    dp: f32,
    dark: u32,
    weights: u32,
    fine_arcs: u32,
    pad: u32,
}

/// Bild einer PDF-Seite, RGBA.
#[derive(Clone)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Fertige Rechenwege auf der Grafikkarte; einer reicht für alle Pläne.
pub struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    shapes: wgpu::RenderPipeline,
    glyphs: wgpu::RenderPipeline,
    image: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    image_layout: wgpu::BindGroupLayout,
    samples: u32,
}

struct Underlay {
    corners: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// Ein Plan im Speicher der Grafikkarte.
pub struct PlanGpu {
    uniform: wgpu::Buffer,
    layers: wgpu::Texture,
    group: wgpu::BindGroup,
    /// Aufgeteilt, weil ein Puffer nicht beliebig gross sein darf.
    inst: Vec<wgpu::Buffer>,
    per_buffer: u32,
    glyphs: Option<[wgpu::Buffer; 3]>,
    underlay: Option<Underlay>,
    data: Compiled,
    fine: Option<wgpu::Buffer>,
}

pub struct Target {
    pub size: (u32, u32),
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    msaa: wgpu::TextureView,
}

impl Painter {
    pub fn new(adapter: &wgpu::Adapter, device: &wgpu::Device, queue: &wgpu::Queue) -> Painter {
        let flags = adapter.get_texture_format_features(FORMAT).flags;
        let eight = device.features().contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
            && flags.sample_count_supported(8)
            && adapter.get_info().device_type != wgpu::DeviceType::Cpu;
        let samples = if eight { 8 } else { 4 };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plan"),
            source: wgpu::ShaderSource::Wgsl(include_str!("plan.wgsl").into()),
        });
        let texture = |binding, visibility, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plan"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<Uniform>() as u64),
                    },
                    count: None,
                },
                texture(1, wgpu::ShaderStages::VERTEX, wgpu::TextureSampleType::Uint),
                texture(2, wgpu::ShaderStages::VERTEX_FRAGMENT, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Seitenbild"),
            entries: &[
                texture(0, wgpu::ShaderStages::FRAGMENT, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline = |name: &str, vs: &str, fs: &str, topology, buffers: &[Option<wgpu::VertexBufferLayout>], groups: &[Option<&wgpu::BindGroupLayout>]| {
            let l = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(name), bind_group_layouts: groups, immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&l),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { topology, ..Default::default() },
                depth_stencil: None,
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::VertexStepMode::{Instance, Vertex};
        let shape = wgpu::VertexBufferLayout {
            array_stride: size_of::<Inst>() as u64,
            step_mode: Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Uint32, 4 => Uint32],
        };
        let mesh = wgpu::VertexBufferLayout { array_stride: 8, step_mode: Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x2] };
        let glyph = wgpu::VertexBufferLayout {
            array_stride: size_of::<compile::GlyphInst>() as u64,
            step_mode: Instance,
            attributes: &wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x2, 3 => Float32x2, 4 => Uint32, 5 => Uint32],
        };
        let corners =
            wgpu::VertexBufferLayout { array_stride: 32, step_mode: Instance, attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4] };
        use wgpu::PrimitiveTopology::{TriangleList, TriangleStrip};
        Painter {
            shapes: pipeline("Striche", "shape_vs", "shape_fs", TriangleStrip, &[Some(shape)], &[Some(&layout)]),
            glyphs: pipeline("Buchstaben", "glyph_vs", "shape_fs", TriangleList, &[Some(mesh), Some(glyph)], &[Some(&layout)]),
            image: pipeline("Seitenbild", "image_vs", "image_fs", TriangleStrip, &[Some(corners)], &[Some(&layout), Some(&image_layout)]),
            device: device.clone(),
            queue: queue.clone(),
            layout,
            image_layout,
            samples,
        }
    }

    fn buffer(&self, name: &str, data: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(name), contents: data, usage })
    }

    /// Lädt den aufbereiteten Plan auf die Grafikkarte.
    pub fn upload(&self, s: &Scene, data: Compiled, picture: Option<&Picture>) -> PlanGpu {
        let d = &self.device;
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ansicht"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = |name, w: u32, h: u32, format| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(name),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let layers = texture("Ebenen", 256, 256, wgpu::TextureFormat::R8Uint);
        let width = compile::MAX_DASH as u32 + 2;
        let rows = (data.dashes.len() as u32).clamp(1, d.limits().max_texture_dimension_2d);
        let dashes = texture("Strichmuster", width, rows, wgpu::TextureFormat::R32Float);
        let mut table = vec![0f32; (width * rows) as usize];
        for (row, d) in table.chunks_exact_mut(width as usize).zip(&data.dashes) {
            row[..d.len()].copy_from_slice(d);
        }
        self.write(&dashes, 0, width, rows, 4, bytemuck::cast_slice(&table));
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plan"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view(&layers)) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view(&dashes)) },
            ],
        });
        let per_buffer = ((d.limits().max_buffer_size.min(256 << 20)) / size_of::<Inst>() as u64) as u32;
        let inst =
            data.inst.chunks(per_buffer as usize).map(|c| self.buffer("Striche", bytemuck::cast_slice(c), wgpu::BufferUsages::VERTEX)).collect();
        let glyphs = (!data.glyphs.is_empty() && !data.mesh_indices.is_empty()).then(|| {
            [
                self.buffer("Zeichennetze", bytemuck::cast_slice(&data.mesh_vertices), wgpu::BufferUsages::VERTEX),
                self.buffer("Netzindizes", bytemuck::cast_slice(&data.mesh_indices), wgpu::BufferUsages::INDEX),
                self.buffer("Buchstaben", bytemuck::cast_slice(&data.glyphs), wgpu::BufferUsages::VERTEX),
            ]
        });
        let underlay = picture.zip(s.image_box).map(|(p, b)| self.underlay(p, b));
        // Die Rohdaten liegen jetzt auf der Grafikkarte
        let data = Compiled { inst: Vec::new(), glyphs: Vec::new(), mesh_vertices: Vec::new(), mesh_indices: Vec::new(), ..data };
        let plan = PlanGpu { uniform, layers, group, inst, per_buffer, glyphs, underlay, data, fine: None };
        self.set_layers(&plan, s);
        plan
    }

    fn write(&self, t: &wgpu::Texture, mip: u32, w: u32, h: u32, bytes: u32, data: &[u8]) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bytes), rows_per_image: None },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    /// Bild mit verkleinerten Stufen, damit es beim Herauszoomen nicht flimmert.
    fn underlay(&self, p: &Picture, b: Box2) -> Underlay {
        let levels = 32 - p.w.max(p.h).leading_zeros();
        let t = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Seitenbild"),
            size: wgpu::Extent3d { width: p.w, height: p.h, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let (mut w, mut h) = (p.w, p.h);
        let mut px = std::borrow::Cow::Borrowed(&p.rgba[..]);
        for level in 0..levels {
            self.write(&t, level, w, h, 4, &px);
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut half = Vec::with_capacity((nw * nh * 4) as usize);
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..4 {
                        let at = |dx: u32, dy: u32| px[(((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4 + c) as usize] as u32;
                        half.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                    }
                }
            }
            (w, h, px) = (nw, nh, half.into());
        }
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Seitenbild"),
            layout: &self.image_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&t.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let c = [compile::split(p2(b.x0, b.y0)), compile::split(p2(b.x1, b.y1))];
        Underlay { corners: self.buffer("Bildecken", bytemuck::cast_slice(&c), wgpu::BufferUsages::VERTEX), group }
    }

    /// Nach dem Ein- oder Ausblenden von Ebenen aufrufen.
    pub fn set_layers(&self, plan: &PlanGpu, s: &Scene) {
        let mut t = vec![0u8; 256 * 256];
        for (t, l) in t.iter_mut().zip(&s.layers) {
            *t = l.visible as u8;
        }
        self.write(&plan.layers, 0, 256, 256, 1, &t);
    }

    pub fn target(&self, w: u32, h: u32) -> Target {
        let max = self.device.limits().max_texture_dimension_2d;
        let (w, h) = (w.clamp(1, max), h.clamp(1, max));
        let make = |samples, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Planbild"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage,
                view_formats: &[],
            })
        };
        use wgpu::TextureUsages as U;
        let texture = make(1, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC);
        let msaa = make(self.samples, U::RENDER_ATTACHMENT).create_view(&Default::default());
        Target { size: (w, h), view: texture.create_view(&Default::default()), texture, msaa }
    }

    /// Zeichnet den Ausschnitt in das Bild.
    pub fn draw(&self, plan: &mut PlanGpu, s: &Scene, v: &Camera, look: &Look, to: &Target) {
        let fine = v.k > plan.data.arc_detail;
        let mut fine_batches: Vec<Batch> = Vec::new();
        if fine {
            let mut inst = Vec::new();
            let dash = |p: &Prim| match &p.dash {
                Some(d) => {
                    let total: f64 = d.iter().map(|x| x.abs()).sum();
                    let hit = |r: &Vec<f32>| {
                        r.len() == d.len().min(compile::MAX_DASH) + 2 && r[2..].iter().zip(d.iter()).all(|(a, b)| *a == *b as f32)
                    };
                    (plan.data.dashes.iter().position(hit).map_or(0.0, |i| i as f32 + 1.0), total)
                }
                None => (0.0, 1.0),
            };
            fine_arcs(s, &plan.data, v, &dash, &mut inst, &mut fine_batches);
            plan.fine = (!inst.is_empty()).then(|| self.buffer("Bögen", bytemuck::cast_slice(&inst), wgpu::BufferUsages::VERTEX));
        }
        let u = Uniform {
            center: compile::split(p2(v.x, v.y)),
            size: [v.w as f32, v.h as f32],
            k: v.k as f32,
            dp: look.dp,
            dark: look.dark as u32,
            weights: look.weights as u32,
            fine_arcs: fine as u32,
            pad: 0,
        };
        self.queue.write_buffer(&plan.uniform, 0, bytemuck::bytes_of(&u));
        let bg = if look.dark { [11.0, 14.0, 16.0] } else { [255.0; 3] }.map(|c| c / 255.0);
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Plan"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &to.msaa,
                    depth_slice: None,
                    resolve_target: Some(&to.view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: bg[0], g: bg[1], b: bg[2], a: 1.0 }),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                ..Default::default()
            });
            let world = v.view().grow(12.0 * look.dp as f64 / v.k);
            pass.set_bind_group(0, &plan.group, &[]);
            if let Some(i) = &plan.underlay {
                pass.set_pipeline(&self.image);
                pass.set_bind_group(1, &i.group, &[]);
                pass.set_vertex_buffer(0, i.corners.slice(..));
                pass.draw(0..4, 0..1);
            }
            pass.set_pipeline(&self.shapes);
            let mut now = -1;
            // Setzt den Zuschnitt des Ansichtsfensters; false, wenn es ausserhalb liegt
            let mut window = |pass: &mut wgpu::RenderPass, clip: i16| {
                let r = if clip < 0 { Some((0, 0, to.size.0, to.size.1)) } else { scissor(v, &s.clips[clip as usize].bbox, to.size) };
                if let Some((x, y, w, h)) = r
                    && clip != now
                {
                    pass.set_scissor_rect(x, y, w, h);
                    now = clip;
                }
                r.is_some()
            };
            let mut strokes = |pass: &mut wgpu::RenderPass, batches: &[Batch], buffers: &[wgpu::Buffer], per: u32| {
                let mut bound = usize::MAX;
                let mut open: Option<(u32, u32, i16)> = None;
                let mut send = |pass: &mut wgpu::RenderPass, (mut a, e, clip): (u32, u32, i16)| {
                    if !window(pass, clip) {
                        return;
                    }
                    while a < e {
                        let n = (a / per) as usize;
                        let to = e.min((n as u32 + 1) * per);
                        if bound != n {
                            pass.set_vertex_buffer(0, buffers[n].slice(..));
                            bound = n;
                        }
                        let o = n as u32 * per;
                        pass.draw(0..4, a - o..to - o);
                        a = to;
                    }
                };
                for b in batches.iter().filter(|b| b.bbox.hits(&world)) {
                    match &mut open {
                        Some(o) if o.1 == b.range.start && o.2 == b.clip => o.1 = b.range.end,
                        _ => {
                            if let Some(o) = open.replace((b.range.start, b.range.end, b.clip)) {
                                send(pass, o);
                            }
                        }
                    }
                }
                if let Some(o) = open {
                    send(pass, o);
                }
            };
            if !plan.inst.is_empty() {
                strokes(&mut pass, &plan.data.batches, &plan.inst, plan.per_buffer);
            }
            if fine && let Some(f) = &plan.fine {
                strokes(&mut pass, &fine_batches, std::slice::from_ref(f), u32::MAX);
            }
            if let Some([vertices, indices, letters]) = &plan.glyphs {
                pass.set_pipeline(&self.glyphs);
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_vertex_buffer(1, letters.slice(..));
                for b in &plan.data.glyph_batches {
                    let px = b.height as f64 * v.k;
                    if px < 3.2 || !b.bbox.hits(&world) || !window(&mut pass, b.clip) {
                        continue;
                    }
                    pass.draw_indexed(plan.data.meshes[b.glyph as usize][(px > 24.0) as usize].clone(), 0, b.range.clone());
                }
            }
        }
        self.queue.submit([enc.finish()]);
    }

    /// Holt das fertige Bild zurück (RGBA), für Prüfbilder.
    pub fn read(&self, t: &Target) -> Vec<u8> {
        let (w, h) = t.size;
        let row = (w * 4).next_multiple_of(256);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Bild lesen"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.wait();
        let Ok(data) = buf.slice(..).get_mapped_range() else { return Vec::new() };
        data.chunks_exact(row as usize).flat_map(|r| r[..(w * 4) as usize].to_vec()).collect()
    }

    /// Ruft f auf, sobald die Grafikkarte alles bisher Geschickte gezeichnet hat.
    pub fn when_done(&self, f: impl FnOnce() + Send + 'static) {
        self.queue.on_submitted_work_done(f);
    }

    /// Fragt nach, ohne zu warten; meldet Fertiges an [`Self::when_done`].
    pub fn poll(&self) {
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// Wartet, bis die Grafikkarte fertig ist.
    pub fn wait(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

fn scissor(v: &Camera, b: &Box2, size: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (a, c) = (v.screen(p2(b.x0, b.y1)), v.screen(p2(b.x1, b.y0)));
    let lim = |x: f64, m: u32| x.round().clamp(0.0, m as f64) as u32;
    let (x0, y0, x1, y1) = (lim(a.x, size.0), lim(a.y, size.1), lim(c.x, size.0), lim(c.y, size.1));
    (x1 > x0 && y1 > y0).then(|| (x0, y0, x1 - x0, y1 - y0))
}
