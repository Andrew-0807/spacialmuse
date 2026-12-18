use crate::state::{AppSettings, AudioFeatures, BackgroundMode, Palette, VideoMotion};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct SpatialUniforms {
    pub resolution: [f32; 2],
    pub time: f32,
    pub activity: f32,

    pub primary: [f32; 4],
    pub secondary: [f32; 4],
    pub accent: [f32; 4],
    pub glow: [f32; 4],

    pub audio: [f32; 4],
    pub video_motion: [f32; 4],
    pub edge_cfg: [f32; 4],
    pub misc: [f32; 4],

    pub edge_top: [f32; 4],
    pub edge_bottom: [f32; 4],
    pub edge_left: [f32; 4],
    pub edge_right: [f32; 4],

    pub spectrum: [[f32; 4]; 16],
}

impl Default for SpatialUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable, Default)]
pub struct GlassPanelUniform {
    /// xy = center in physical pixels, zw = half_size in physical pixels
    pub rect: [f32; 4],
    /// x = radius px, y = opacity, z = tint_strength, w = elevation
    pub params: [f32; 4],
    /// rgb = palette accent (sRGB), a = specular intensity
    pub tint: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct GlassUniforms {
    resolution: [f32; 2],
    panel_count: u32,
    _pad: u32,
    panels: [GlassPanelUniform; 8],
}

impl Default for GlassUniforms {
    fn default() -> Self {
        Self::zeroed()
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable, Default)]
struct BlurUniforms {
    texel_size: [f32; 2],
    offset: f32,
    _pad: f32,
}

struct OffscreenTargets {
    width: u32,
    height: u32,
    _scene_tex: wgpu::Texture,
    scene_view: wgpu::TextureView,
    _blur_a_tex: wgpu::Texture,
    blur_a_view: wgpu::TextureView,
    _blur_b_tex: wgpu::Texture,
    blur_b_view: wgpu::TextureView,
    blur_a_bg: wgpu::BindGroup,
    blur_b_bg: wgpu::BindGroup,
    glass_bg: wgpu::BindGroup,
}

pub struct SpatialRenderer {
    format: wgpu::TextureFormat,
    spatial_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    glass_pipeline: wgpu::RenderPipeline,

    spatial_bgl: wgpu::BindGroupLayout,
    blur_bgl: wgpu::BindGroupLayout,
    glass_bgl: wgpu::BindGroupLayout,

    uniform_buf: wgpu::Buffer,
    blur_buf_a: wgpu::Buffer,
    blur_buf_b: wgpu::Buffer,
    glass_buf: wgpu::Buffer,

    spatial_bg: wgpu::BindGroup,
    linear_sampler: wgpu::Sampler,
    video_texture: wgpu::Texture,
    video_size: (u32, u32),
    targets: Option<OffscreenTargets>,
}

impl SpatialRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let spatial_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spatial_bg_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/spatial_bg.wgsl").into()),
        });
        let blur_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kawase_blur_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/blur.wgsl").into()),
        });
        let glass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("liquid_glass_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/liquid_glass.wgsl").into()),
        });

        let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("spatial_uniforms"),
            contents: bytemuck::bytes_of(&SpatialUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let blur_buf_a = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("blur_uniforms_a"),
            contents: bytemuck::bytes_of(&BlurUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let blur_buf_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("blur_uniforms_b"),
            contents: bytemuck::bytes_of(&BlurUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let glass_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("glass_uniforms"),
            contents: bytemuck::bytes_of(&GlassUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let (video_texture, video_view) = create_video_texture(device, queue, 2, 2, &[0u8; 16]);

        let spatial_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spatial_bgl"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                sampler_entry(2),
            ],
        });
        let blur_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur_bgl"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                sampler_entry(2),
            ],
        });
        let glass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass_bgl"),
            entries: &[
                uniform_entry(0),
                texture_entry(1),
                texture_entry(2),
                sampler_entry(3),
            ],
        });

        let spatial_bg = make_tex_bg(device, &spatial_bgl, &uniform_buf, &video_view, &linear_sampler);

        let spatial_pipeline = create_fs_pipeline(device, "spatial_pipeline", &spatial_bgl, &spatial_shader, format);
        let blur_pipeline = create_fs_pipeline(device, "blur_pipeline", &blur_bgl, &blur_shader, format);
        let glass_pipeline = create_fs_pipeline(device, "glass_pipeline", &glass_bgl, &glass_shader, format);

        Self {
            format,
            spatial_pipeline,
            blur_pipeline,
            glass_pipeline,
            spatial_bgl,
            blur_bgl,
            glass_bgl,
            uniform_buf,
            blur_buf_a,
            blur_buf_b,
            glass_buf,
            spatial_bg,
            linear_sampler,
            video_texture,
            video_size: (2, 2),
            targets: None,
        }
    }

    pub fn upload_video_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
            return;
        }
        if self.video_size != (width, height) {
            let (tex, view) = create_video_texture(device, queue, width, height, rgba);
            self.video_texture = tex;
            self.video_size = (width, height);
            self.spatial_bg = make_tex_bg(
                device,
                &self.spatial_bgl,
                &self.uniform_buf,
                &view,
                &self.linear_sampler,
            );
        } else {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &self.video_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * width),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32) {
        let w = width.max(2);
        let h = height.max(2);
        if let Some(ref t) = self.targets {
            if t.width == w && t.height == h {
                return;
            }
        }

        let bw = (w / 4).max(2);
        let bh = (h / 4).max(2);

        let (scene_tex, scene_view) = create_rt(device, "scene_rt", w, h, self.format);
        let (blur_a_tex, blur_a_view) = create_rt(device, "blur_a_rt", bw, bh, self.format);
        let (blur_b_tex, blur_b_view) = create_rt(device, "blur_b_rt", bw, bh, self.format);

        queue.write_buffer(
            &self.blur_buf_a,
            0,
            bytemuck::bytes_of(&BlurUniforms {
                texel_size: [1.0 / w as f32, 1.0 / h as f32],
                offset: 2.8,
                _pad: 0.0,
            }),
        );
        queue.write_buffer(
            &self.blur_buf_b,
            0,
            bytemuck::bytes_of(&BlurUniforms {
                texel_size: [1.0 / bw as f32, 1.0 / bh as f32],
                offset: 2.2,
                _pad: 0.0,
            }),
        );

        let blur_a_bg = make_tex_bg(device, &self.blur_bgl, &self.blur_buf_a, &scene_view, &self.linear_sampler);
        let blur_b_bg = make_tex_bg(device, &self.blur_bgl, &self.blur_buf_b, &blur_a_view, &self.linear_sampler);
        let glass_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("liquid_glass_bg"),
            layout: &self.glass_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.glass_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&scene_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&blur_b_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });

        self.targets = Some(OffscreenTargets {
            width: w,
            height: h,
            _scene_tex: scene_tex,
            scene_view,
            _blur_a_tex: blur_a_tex,
            blur_a_view,
            _blur_b_tex: blur_b_tex,
            blur_b_view,
            blur_a_bg,
            blur_b_bg,
            glass_bg,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_uniforms(
        &self,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        time: f32,
        activity: f32,
        palette: Palette,
        audio: &AudioFeatures,
        video: &VideoMotion,
        settings: &AppSettings,
        glass_panels: &[GlassPanelUniform],
    ) {
        let mut spectrum = [[0.0f32; 4]; 16];
        for i in 0..16 {
            spectrum[i] = [
                audio.bands[i * 4],
                audio.bands[i * 4 + 1],
                audio.bands[i * 4 + 2],
                audio.bands[i * 4 + 3],
            ];
        }

        let show_video = match settings.background_mode {
            BackgroundMode::SpatialShader => 0.0,
            BackgroundMode::VideoWallpaper | BackgroundMode::Auto => {
                if video.has_video {
                    1.0
                } else {
                    0.0
                }
            }
        };

        let vid_aspect = self.video_size.0 as f32 / self.video_size.1.max(1) as f32;

        let u = SpatialUniforms {
            resolution: [width.max(1) as f32, height.max(1) as f32],
            time,
            activity,
            primary: [palette.primary[0], palette.primary[1], palette.primary[2], 1.0],
            secondary: [
                palette.secondary[0],
                palette.secondary[1],
                palette.secondary[2],
                1.0,
            ],
            accent: [palette.accent[0], palette.accent[1], palette.accent[2], 1.0],
            glow: [palette.glow[0], palette.glow[1], palette.glow[2], 1.0],
            audio: [audio.bass, audio.mid, audio.treble, audio.beat_impulse],
            video_motion: [video.flow_x, video.flow_y, video.motion_energy, show_video],
            edge_cfg: [
                if settings.edge_light_enabled { 1.0 } else { 0.0 },
                settings.edge_thickness,
                settings.edge_intensity,
                if settings.side_visualizer { 1.0 } else { 0.0 },
            ],
            misc: [
                vid_aspect,
                show_video,
                if settings.clear_desk { 1.0 } else { 0.0 },
                0.0,
            ],
            edge_top: [video.edge_top[0], video.edge_top[1], video.edge_top[2], 1.0],
            edge_bottom: [
                video.edge_bottom[0],
                video.edge_bottom[1],
                video.edge_bottom[2],
                1.0,
            ],
            edge_left: [
                video.edge_left[0],
                video.edge_left[1],
                video.edge_left[2],
                1.0,
            ],
            edge_right: [
                video.edge_right[0],
                video.edge_right[1],
                video.edge_right[2],
                1.0,
            ],
            spectrum,
        };
        queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&u));

        let mut g_uni = GlassUniforms {
            resolution: [width.max(1) as f32, height.max(1) as f32],
            panel_count: glass_panels.len().min(8) as u32,
            _pad: 0,
            panels: [GlassPanelUniform::default(); 8],
        };
        for (i, p) in glass_panels.iter().take(8).enumerate() {
            g_uni.panels[i] = *p;
        }
        queue.write_buffer(&self.glass_buf, 0, bytemuck::bytes_of(&g_uni));
    }

    /// Executes: Spatial+Video+EdgeLight -> 2-pass Kawase Blur -> Liquid Glass Composite onto `surface_view`.
    pub fn render_with_glass(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        self.ensure_targets(device, queue, width, height);
        let t = self.targets.as_ref().unwrap();

        // 1. Render spatial background + video + edge lighting into `scene_view`
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spatial_scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.scene_view,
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
            rpass.set_pipeline(&self.spatial_pipeline);
            rpass.set_bind_group(0, &self.spatial_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // 2. Kawase Blur Pass A (scene -> 1/4 res blur_a)
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kawase_blur_a"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.blur_a_view,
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
            rpass.set_pipeline(&self.blur_pipeline);
            rpass.set_bind_group(0, &t.blur_a_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // 3. Kawase Blur Pass B (blur_a -> 1/4 res blur_b)
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kawase_blur_b"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.blur_b_view,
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
            rpass.set_pipeline(&self.blur_pipeline);
            rpass.set_bind_group(0, &t.blur_b_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // 4. Composite Scene + Frosted Liquid-Glass Panels onto final `surface_view`
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("liquid_glass_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: surface_view,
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
            rpass.set_pipeline(&self.glass_pipeline);
            rpass.set_bind_group(0, &t.glass_bg, &[]);
            rpass.draw(0..3, 0..1);
        }
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn create_fs_pipeline(
    device: &wgpu::Device,
    label: &str,
    bgl: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[bgl],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn create_rt(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_video_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("video_wallpaper_tex"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn make_tex_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("tex_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
