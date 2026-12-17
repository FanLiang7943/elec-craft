//! GPU renderer for `ec-render` meshes (Vulkan / DX12 / Metal / OpenGL via wgpu).
//!
//! The mesh is uploaded once in world coordinates; each frame only the camera
//! transform (32 bytes) is written, so pan and zoom cost no CPU tessellation.

use ec_render::{Camera, Color, Image, Mesh};
use wgpu::util::DeviceExt;

const VERTEX_SIZE: u64 = 12;
const UNIFORM_SIZE: u64 = 32;

fn vertex_bytes(mesh: &Mesh) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(mesh.vertices.len() * VERTEX_SIZE as usize);
    for v in &mesh.vertices {
        bytes.extend_from_slice(&v.pos[0].to_le_bytes());
        bytes.extend_from_slice(&v.pos[1].to_le_bytes());
        bytes.extend_from_slice(&v.color);
    }
    bytes
}

fn index_bytes(mesh: &Mesh) -> Vec<u8> {
    mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect()
}

fn uniform_bytes(camera: &Camera, srgb_target: bool) -> Vec<u8> {
    let flag = if srgb_target { 1.0f32 } else { 0.0 };
    camera
        .clip_transform()
        .into_iter()
        .chain([flag, 0.0, 0.0, 0.0])
        .flat_map(f32::to_le_bytes)
        .collect()
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
}

/// Draws one static schematic mesh with a per-frame camera.
pub struct SchematicRenderer {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    mesh: Option<GpuMesh>,
    srgb_target: bool,
}

impl SchematicRenderer {
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("schematic"),
            source: wgpu::ShaderSource::Wgsl(include_str!("schematic.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("schematic"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_SIZE),
                },
                count: None,
            }],
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("schematic uniforms"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("schematic"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("schematic"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("schematic"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_SIZE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: sample_count.max(1),
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            uniforms,
            bind_group,
            mesh: None,
            srgb_target: target_format.is_srgb(),
        }
    }

    /// Replaces the mesh on the GPU.
    pub fn upload(&mut self, device: &wgpu::Device, mesh: &Mesh) {
        self.mesh = (!mesh.indices.is_empty()).then(|| GpuMesh {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("schematic vertices"),
                contents: &vertex_bytes(mesh),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("schematic indices"),
                contents: &index_bytes(mesh),
                usage: wgpu::BufferUsages::INDEX,
            }),
            index_count: mesh.indices.len() as u32,
        });
    }

    /// Writes the camera transform; call before [`Self::paint`] each frame.
    pub fn prepare(&self, queue: &wgpu::Queue, camera: &Camera) {
        queue.write_buffer(&self.uniforms, 0, &uniform_bytes(camera, self.srgb_target));
    }

    pub fn paint(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(mesh) = &self.mesh else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.index_count, 0, 0..1);
    }
}

/// Renders `mesh` off screen into an image of the given size, for comparison
/// with the CPU reference renderer. Returns `None` if no GPU adapter exists.
pub fn render_offscreen(
    mesh: &Mesh,
    camera: &Camera,
    width: u32,
    height: u32,
    background: Color,
) -> Option<Image> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let mut renderer = SchematicRenderer::new(&device, format, 1);
    renderer.upload(&device, mesh);
    let camera = Camera {
        viewport: [width as f32, height as f32],
        ..*camera
    };
    renderer.prepare(&queue, &camera);

    let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(bytes_per_row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let to_unit = |c: u8| f64::from(c) / 255.0;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("offscreen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: to_unit(background.r),
                        g: to_unit(background.g),
                        b: to_unit(background.b),
                        a: to_unit(background.a),
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        renderer.paint(&mut pass);
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    readback.map_async(wgpu::MapMode::Read, .., |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
    let data = readback.slice(..).get_mapped_range().ok()?;
    let mut image = Image::new(width, height, background);
    for y in 0..height {
        for x in 0..width {
            let at = (y * bytes_per_row + x * 4) as usize;
            image.pixels[(y * width + x) as usize] =
                [data[at], data[at + 1], data[at + 2], data[at + 3]];
        }
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_render::Point;

    /// A dense mix of all symbol kinds, strokes and fills at several scales.
    fn test_scene() -> Mesh {
        let symbols = ec_symbol::builtin();
        let mut mesh = Mesh::default();
        let colors = [
            Color::BLACK,
            Color::rgb(200, 30, 30),
            Color::rgb(20, 90, 200),
            Color {
                r: 0,
                g: 150,
                b: 0,
                a: 140,
            },
        ];
        for row in 0..6 {
            for col in 0..8 {
                let i = row * 8 + col;
                let origin = Point::new(10.0 + col as f32 * 14.0, 12.0 + row as f32 * 20.0);
                mesh.symbol(
                    &symbols[i % symbols.len()],
                    origin,
                    0.35 + (i % 3) as f32 * 0.25,
                    colors[i % colors.len()],
                );
            }
        }
        mesh.filled_rect(Point::new(40.0, 40.0), Point::new(70.0, 60.0), colors[3]);
        mesh
    }

    #[test]
    fn gpu_output_matches_cpu_reference() {
        let mesh = test_scene();
        let camera = Camera {
            center: Point::new(60.0, 65.0),
            zoom: 3.0,
            viewport: [0.0, 0.0],
        };
        let (w, h) = (384, 400);
        let Some(gpu) = render_offscreen(&mesh, &camera, w, h, Color::WHITE) else {
            eprintln!("skipped: no GPU adapter available");
            return;
        };
        let cpu = ec_render_cpu::render(&mesh, &camera, w, h, Color::WHITE);
        let drawn = cpu.mismatch_ratio(&Image::new(w, h, Color::WHITE), 0);
        assert!(
            drawn > 0.05,
            "the scene must cover a meaningful area ({drawn})"
        );
        let mismatch = gpu.mismatch_ratio(&cpu, 2);
        eprintln!(
            "GPU vs CPU: {:.4}% of pixels differ; {:.1}% of the image is drawn",
            mismatch * 100.0,
            drawn * 100.0
        );
        assert!(
            mismatch < 0.002,
            "GPU and CPU differ in {:.3}% of pixels",
            mismatch * 100.0
        );
    }
}
