//! Draws every tile with one instanced call. Thumbnails live in three texture arrays,
//! one per detail level: the smallest holds the whole folder, the others what is on screen.

use bytemuck::{Pod, Zeroable};
use eframe::egui;
use egui_wgpu::wgpu::{self, util::DeviceExt};

use crate::loader::PX;
use crate::media::Rgba;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct Tile {
    pub center: [f32; 3],
    pub right: [f32; 3],
    pub down: [f32; 3],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub look: [f32; 4],
    pub tex: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct Scene {
    pub rows: [[f32; 4]; 3],
    pub proj: [f32; 4],
}

const NONE: u32 = u32::MAX;

/// A texture array cut into equal square cells, reused least-recently-seen first.
struct Pool {
    cell: u32,
    side: u32,
    max_layers: u32,
    layers: u32,
    texture: wgpu::Texture,
    /// cell -> (item, frame it was last on screen)
    cells: Vec<(u32, u64)>,
    free: Vec<u32>,
    /// item -> (cell, w, h)
    of: Vec<(u32, u32, u32)>,
}

impl Pool {
    fn new(device: &wgpu::Device, cell: u32, side: u32, layers: u32, max_layers: u32, items: usize) -> Self {
        let mut p = Pool {
            cell,
            side,
            max_layers: max_layers.max(layers),
            layers: 0,
            texture: Self::alloc(device, side, layers),
            cells: vec![],
            free: vec![],
            of: vec![(NONE, 0, 0); items],
        };
        p.add_cells(layers);
        p
    }

    fn alloc(device: &wgpu::Device, side: u32, layers: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("thumbs"),
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn per_layer(&self) -> u32 {
        (self.side / self.cell).pow(2)
    }

    fn add_cells(&mut self, layers: u32) {
        let first = self.cells.len() as u32;
        self.layers += layers;
        self.cells.resize((self.layers * self.per_layer()) as usize, (NONE, 0));
        self.free.extend((first..self.cells.len() as u32).rev());
    }

    /// Doubles the array, keeping what is in it. False when already at full size.
    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let add = self.layers.min(self.max_layers - self.layers);
        if add == 0 {
            return false;
        }
        let bigger = Self::alloc(device, self.side, self.layers + add);
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_texture_to_texture(
            self.texture.as_image_copy(),
            bigger.as_image_copy(),
            wgpu::Extent3d { width: self.side, height: self.side, depth_or_array_layers: self.layers },
        );
        queue.submit([enc.finish()]);
        self.texture = bigger;
        self.add_cells(add);
        true
    }

    fn origin(&self, cell: u32) -> [u32; 3] {
        let (per, row) = (self.per_layer(), self.side / self.cell);
        let i = cell % per;
        [i % row * self.cell, i / row * self.cell, cell / per]
    }
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    scene: wgpu::Buffer,
    tiles: wgpu::Buffer,
    sampler: wgpu::Sampler,
    bind: wgpu::BindGroup,
    pools: [Pool; 3],
    pub srgb: bool,
    pub frame: u64,
}

impl Gpu {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        let device = rs.device.clone();
        let module = device.create_shader_module(wgpu::include_wgsl!("tiles.wgsl"));
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                multisampled: false,
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tiles"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                texture(1),
                texture(2),
                texture(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tiles"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tiles"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Tile>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32x2],
                })],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: rs.target_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let scene = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene"),
            contents: bytemuck::bytes_of(&Scene::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let tiles = Self::tile_buffer(&device, 1024);
        let pools = Self::pools(&device, 0);
        let bind = Self::bind(&device, &layout, &scene, &sampler, &pools);
        Gpu {
            queue: rs.queue.clone(),
            srgb: rs.target_format.is_srgb(),
            device, pipeline, layout, scene, tiles, sampler, bind, pools,
            frame: 1,
        }
    }

    fn tile_buffer(device: &wgpu::Device, n: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tiles"),
            size: (n * size_of::<Tile>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn pools(device: &wgpu::Device, items: usize) -> [Pool; 3] {
        // 64 px for every item (16 MB per 1024), up to 1024 items at 256 px, up to 32 at 1024 px
        let base = (items as u32).div_ceil((2048 / PX[0]).pow(2)).clamp(1, device.limits().max_texture_array_layers);
        [
            Pool::new(device, PX[0], 2048, base, base, items),
            Pool::new(device, PX[1], 2048, 2, 16, items),
            Pool::new(device, PX[2], 1024, 4, 32, items),
        ]
    }

    fn bind(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, scene: &wgpu::Buffer, sampler: &wgpu::Sampler, pools: &[Pool; 3]) -> wgpu::BindGroup {
        let v = [0, 1, 2].map(|i: usize| {
            pools[i].texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tiles"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: scene.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&v[0]) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&v[1]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&v[2]) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        })
    }

    /// Same folder, new list: `old[i]` is where item `i` used to be. Keeps what is loaded.
    pub fn remap(&mut self, old: &[Option<usize>]) {
        let per = self.pools[0].per_layer();
        self.pools[0].max_layers = (old.len() as u32).div_ceil(per).clamp(1, self.device.limits().max_texture_array_layers).max(self.pools[0].layers);
        for p in &mut self.pools {
            let was = std::mem::replace(&mut p.of, vec![(NONE, 0, 0); old.len()]);
            let seen: Vec<u64> = p.cells.iter().map(|c| c.1).collect();
            p.cells.fill((NONE, 0));
            for (i, o) in old.iter().enumerate() {
                if let Some(slot) = o.map(|o| was[o]).filter(|s| s.0 != NONE) {
                    p.of[i] = slot;
                    p.cells[slot.0 as usize] = (i as u32, seen[slot.0 as usize]);
                }
            }
            p.free = (0..p.cells.len() as u32).rev().filter(|&c| p.cells[c as usize].0 == NONE).collect();
        }
    }

    /// Drops all thumbnails and makes room for another folder.
    pub fn reset(&mut self, items: usize) {
        self.pools = Self::pools(&self.device, items);
        self.bind = Self::bind(&self.device, &self.layout, &self.scene, &self.sampler, &self.pools);
    }

    pub fn has(&self, level: usize, item: usize) -> bool {
        self.pools[level].of[item].0 != NONE
    }

    /// Marks a thumbnail as on screen, which protects it from being replaced.
    pub fn touch(&mut self, level: usize, item: usize) {
        let p = &mut self.pools[level];
        let c = p.of[item].0;
        if c != NONE {
            p.cells[c as usize].1 = self.frame;
        }
    }

    pub fn upload(&mut self, level: usize, item: usize, img: &Rgba) {
        if self.has(level, item) {
            return;
        }
        let frame = self.frame;
        let p = &mut self.pools[level];
        if p.free.is_empty() && p.grow(&self.device, &self.queue) {
            self.bind = Self::bind(&self.device, &self.layout, &self.scene, &self.sampler, &self.pools);
        }
        let p = &mut self.pools[level];
        let cell = match p.free.pop() {
            Some(c) => c,
            None => {
                let Some((c, &(old, seen))) = p.cells.iter().enumerate().min_by_key(|(_, c)| c.1) else { return };
                if seen + 1 >= frame {
                    return; // everything in here is on screen right now
                }
                p.of[old as usize].0 = NONE;
                c as u32
            }
        };
        p.cells[cell as usize] = (item as u32, frame);
        p.of[item] = (cell, img.w, img.h);
        let [x, y, z] = p.origin(cell);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &p.texture, mip_level: 0, origin: wgpu::Origin3d { x, y, z }, aspect: wgpu::TextureAspect::All },
            &img.px,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * img.w), rows_per_image: Some(img.h) },
            wgpu::Extent3d { width: img.w, height: img.h, depth_or_array_layers: 1 },
        );
    }

    /// Texture rectangle and layer that fill a tile of the given shape (like CSS object-fit: cover).
    pub fn uv(&self, level: usize, item: usize, tile_aspect: f32) -> ([f32; 4], u32) {
        let p = &self.pools[level];
        let (cell, w, h) = p.of[item];
        let [x, y, layer] = p.origin(cell);
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let (mut cw, mut ch) = (w, h);
        if h / w > tile_aspect { ch = w * tile_aspect } else { cw = h / tile_aspect }
        // half a texel in, so neighbouring cells never bleed
        let (mx, my) = (((w - cw) * 0.5).max(0.5), ((h - ch) * 0.5).max(0.5));
        let s = p.side as f32;
        ([(x + mx) / s, (y + my) / s, (x + w - mx) / s, (y + h - my) / s], layer)
    }

    pub fn paint(&mut self, rect: egui::Rect, scene: &Scene, tiles: &[Tile]) -> egui::Shape {
        let bytes: &[u8] = bytemuck::cast_slice(tiles);
        if bytes.len() as u64 > self.tiles.size() {
            self.tiles = Self::tile_buffer(&self.device, tiles.len().next_power_of_two());
        }
        self.queue.write_buffer(&self.tiles, 0, bytes);
        self.queue.write_buffer(&self.scene, 0, bytemuck::bytes_of(scene));
        self.frame += 1;
        let draw = Draw { pipeline: self.pipeline.clone(), bind: self.bind.clone(), tiles: self.tiles.clone(), n: tiles.len() as u32 };
        egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, draw))
    }

    /// Video memory taken by thumbnails, in bytes.
    pub fn memory(&self) -> u64 {
        self.pools.iter().map(|p| p.side as u64 * p.side as u64 * 4 * p.layers as u64).sum()
    }
}

struct Draw {
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    tiles: wgpu::Buffer,
    n: u32,
}

impl egui_wgpu::CallbackTrait for Draw {
    fn paint(&self, _: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, _: &egui_wgpu::CallbackResources) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_vertex_buffer(0, self.tiles.slice(..));
        pass.draw(0..6, 0..self.n);
    }
}
