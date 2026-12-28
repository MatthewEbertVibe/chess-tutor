//! Draws a 3D scene into a picture of its own, and puts that picture in the window.

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use cozy_chess::Piece;
use eframe::{
    egui::PaintCallbackInfo,
    egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor},
    wgpu::{self, util::DeviceExt},
};
use glam::{Mat4, Vec4};

use super::mesh::{self, Mesh, Vertex};

/// Encoded for the screen by the shader, as `egui` mixes colours that way too.
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const SHADOW_SIZE: u32 = 2048;
/// The board and the table come after the pieces in the list of shapes.
const BOARD: usize = Piece::NUM;
const TABLE: usize = Piece::NUM + 1;

pub const KIND_PIECE: f32 = 0.0;
pub const KIND_ARROW: f32 = 3.0;

/// Matches `Globals` in `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: Mat4,
    pub light_proj: Mat4,
    pub eye: Vec4,
    pub lamp: Vec4,
    pub light_square: Vec4,
    pub dark_square: Vec4,
    pub wash: [Vec4; 64],
    pub marks: [Vec4; 64],
    pub feet: [Vec4; 64],
}

/// One shape, where it stands and what it is made of.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Instance {
    pub place: Vec4,
    pub color: Vec4,
    pub look: Vec4,
}

/// Everything in one picture.
#[derive(Clone, PartialEq)]
pub struct Scene {
    /// In pixels.
    pub size: [u32; 2],
    pub globals: Box<Globals>,
    pub pieces: Vec<(Piece, Instance)>,
    /// Each arrow's corners, three to a triangle.
    pub arrows: Vec<(Vec<Vertex>, Instance)>,
    pub frame: Vec4,
    pub table: Vec4,
}

impl CallbackTrait for Scene {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        kept: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        // Made when the 3D board is first shown, so the 2D one costs nothing.
        let target = kept.get::<Target>().map_or(wgpu::TextureFormat::Bgra8Unorm, |t| t.0);
        let studio = kept.entry::<Studio>().or_insert_with(|| Studio::new(device, target));
        studio.draw(device, queue, encoder, self);
        Vec::new()
    }

    fn paint(&self, _: PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, kept: &CallbackResources) {
        if let Some(studio) = kept.get::<Studio>()
            && let Some(picture) = &studio.picture
        {
            pass.set_pipeline(&studio.blit);
            pass.set_bind_group(0, &picture.group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// The window's pixel format, which the renderer needs before it can be made.
pub struct Target(pub wgpu::TextureFormat);

struct Picture {
    scene: Scene,
    #[cfg_attr(not(test), expect(dead_code, reason = "only read back by the tests"))]
    result: wgpu::Texture,
    smooth: wgpu::TextureView,
    deep: wgpu::TextureView,
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// The pipelines and shapes.
struct Studio {
    scene: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_group: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Each shape's first index, its number of indices and its first vertex.
    shapes: Vec<(u32, u32, i32)>,
    sampler: wgpu::Sampler,
    picture: Option<Picture>,
}

fn texture(device: &wgpu::Device, size: [u32; 2], samples: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if samples == 1 {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
        if format == COLOR {
            usage |= wgpu::TextureUsages::COPY_SRC;
        }
    }
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("board"),
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Studio {
    fn new(device: &wgpu::Device, target: wgpu::TextureFormat) -> Self {
        let scene_code = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
        let blit_code = device.create_shader_module(wgpu::include_wgsl!("blit.wgsl"));

        let (mut vertices, mut indices, mut shapes) = (Vec::new(), Vec::new(), Vec::new());
        for mesh in Piece::ALL.into_iter().map(mesh::piece).chain([mesh::board(), mesh::table()]) {
            let Mesh { vertices: v, indices: i } = mesh;
            shapes.push((indices.len() as u32, i.len() as u32, vertices.len() as i32));
            vertices.extend(v);
            indices.extend(i);
        }
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("board"), contents, usage })
        };

        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("board"), entries })
        };
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let picture_of = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let compare = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison);
        let globals_layout = layout(&[entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, uniform)]);
        let shadow_layout =
            layout(&[entry(0, fragment, picture_of(wgpu::TextureSampleType::Depth)), entry(1, fragment, compare)]);

        let attributes = [
            wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3].to_vec(),
            wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4].to_vec(),
        ];
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes[0],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attributes[1],
            }),
        ];
        let pipeline = |groups: &[Option<&wgpu::BindGroupLayout>], entry_point, samples, paints: bool| {
            let color = [Some(wgpu::ColorTargetState {
                format: COLOR,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(entry_point),
                    bind_group_layouts: groups,
                    immediate_size: 0,
                })),
                vertex: wgpu::VertexState {
                    module: &scene_code,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: paints.then(|| wgpu::FragmentState {
                    module: &scene_code,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &color,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let scene = pipeline(&[Some(&globals_layout), Some(&shadow_layout)], "vs", SAMPLES, true);
        let shadow = pipeline(&[Some(&globals_layout)], "vs_shadow", 1, false);
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &blit_code,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &blit_code,
                entry_point: Some(if target.is_srgb() { "fs_linear" } else { "fs" }),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let linear = wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        };
        let sampler = device.create_sampler(&linear);
        let compares = device
            .create_sampler(&wgpu::SamplerDescriptor { compare: Some(wgpu::CompareFunction::LessEqual), ..linear });
        let shadow_view = view(&texture(device, [SHADOW_SIZE; 2], 1, DEPTH));
        let shadow_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&compares) },
            ],
        });
        Self {
            scene,
            shadow,
            blit,
            globals,
            group,
            shadow_view,
            shadow_group,
            vertices: buffer(cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer(cast_slice(&indices), wgpu::BufferUsages::INDEX),
            shapes,
            sampler,
            picture: None,
        }
    }

    fn picture(&self, device: &wgpu::Device, scene: &Scene) -> Picture {
        let result = texture(device, scene.size, 1, COLOR);
        let shown = view(&result);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture"),
            layout: &self.blit.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shown) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        Picture {
            scene: scene.clone(),
            result,
            smooth: view(&texture(device, scene.size, SAMPLES, COLOR)),
            deep: view(&texture(device, scene.size, SAMPLES, DEPTH)),
            view: shown,
            group,
        }
    }

    /// Draws the scene, unless the picture already shows it.
    fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, scene: &Scene) {
        let picture = match self.picture.take() {
            Some(old) if old.scene == *scene => {
                self.picture = Some(old);
                return;
            }
            Some(old) if old.scene.size == scene.size => Picture { scene: scene.clone(), ..old },
            _ => self.picture(device, scene),
        };
        queue.write_buffer(&self.globals, 0, bytes_of(&*scene.globals));

        let still =
            |kind: f32, color: Vec4| Instance { place: Vec4::ZERO, color, look: Vec4::new(kind, 0.0, 1.0, 0.0) };
        let mut instances = vec![still(2.0, scene.table), still(1.0, scene.frame)];
        let mut runs = vec![(TABLE, 0..1), (BOARD, 1..2)];
        for piece in Piece::ALL {
            let first = instances.len() as u32;
            instances.extend(scene.pieces.iter().filter(|(p, _)| *p == piece).map(|(_, i)| *i));
            runs.push((piece as usize, first..instances.len() as u32));
        }
        let mut points: Vec<Vertex> = Vec::new();
        let mut arrows = Vec::new();
        for (corners, look) in &scene.arrows {
            let first = points.len() as u32;
            points.extend(corners);
            arrows.push((first..points.len() as u32, instances.len() as u32));
            instances.push(*look);
        }
        let buffer = |contents: &[u8]| {
            let usage = wgpu::BufferUsages::VERTEX;
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("scene"), contents, usage })
        };
        let instances = buffer(cast_slice(&instances));
        let shapes = |pass: &mut wgpu::RenderPass<'_>, skip: usize| {
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_vertex_buffer(1, instances.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            for (shape, run) in runs.iter().skip(skip).filter(|(_, run)| !run.is_empty()) {
                let (first, count, base) = self.shapes[*shape];
                pass.draw_indexed(first..first + count, base, run.clone());
            }
        };
        let depth = |view| {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                depth_stencil_attachment: depth(&self.shadow_view),
                ..Default::default()
            });
            pass.set_pipeline(&self.shadow);
            // The table casts none.
            shapes(&mut pass, 1);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &picture.smooth,
                    depth_slice: None,
                    resolve_target: Some(&picture.view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: depth(&picture.deep),
                ..Default::default()
            });
            pass.set_pipeline(&self.scene);
            pass.set_bind_group(1, &self.shadow_group, &[]);
            shapes(&mut pass, 0);
            if !points.is_empty() {
                let corners = buffer(cast_slice(&points));
                pass.set_vertex_buffer(0, corners.slice(..));
                for (run, look) in arrows {
                    pass.draw(run, look..look + 1);
                }
            }
        }
        self.picture = Some(picture);
    }
}

/// Draws without a window, for the tests. Pictures are rows of RGBA.
#[cfg(test)]
pub struct Darkroom {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

#[cfg(test)]
impl Darkroom {
    /// `None` where there is no graphics adapter.
    pub fn open() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
        Some(Self { device, queue })
    }

    pub fn scene(&self, scene: &Scene) -> Vec<u8> {
        let mut studio = Studio::new(&self.device, wgpu::TextureFormat::Bgra8Unorm);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        studio.draw(&self.device, &self.queue, &mut encoder, scene);
        self.develop(encoder, &studio.picture.unwrap().result)
    }

    /// A whole window, from everything `egui` said while it ran.
    pub fn window(
        &self,
        ctx: &eframe::egui::Context,
        textures: &eframe::egui::TexturesDelta,
        shapes: Vec<eframe::egui::epaint::ClippedShape>,
        size: [u32; 2],
        scale: f32,
    ) -> Vec<u8> {
        let (device, queue) = (&self.device, &self.queue);
        let mut renderer = eframe::egui_wgpu::Renderer::new(device, COLOR, Default::default());
        renderer.callback_resources.insert(Target(COLOR));
        for (id, deltas) in &textures.set {
            for delta in deltas {
                renderer.update_texture(device, queue, *id, delta);
            }
        }
        let jobs = ctx.tessellate(shapes, scale);
        let screen = ScreenDescriptor { size_in_pixels: size, pixels_per_point: scale };
        let mut encoder = device.create_command_encoder(&Default::default());
        renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        let result = texture(device, size, 1, COLOR);
        {
            let shown = view(&result);
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &shown,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }
        self.develop(encoder, &result)
    }

    fn develop(&self, mut encoder: wgpu::CommandEncoder, result: &wgpu::Texture) -> Vec<u8> {
        let (width, height) = (result.width(), result.height());
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            result.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            result.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |done| done.unwrap());
        self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        data.chunks(row as usize).flat_map(|r| r[..width as usize * 4].to_vec()).collect()
    }
}
