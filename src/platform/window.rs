use crate::platform::AppCore;
use crate::render::SpatialRenderer;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

pub fn run_window(initial_video: Option<PathBuf>, initial_folder: Option<PathBuf>, fullscreen: bool) {
    let event_loop = EventLoop::new().expect("failed to create winit event loop");
    let mut app = WindowApp {
        initial_video,
        initial_folder,
        fullscreen,
        state: None,
    };
    event_loop.run_app(&mut app).expect("winit event loop failed");
}

struct WindowApp {
    initial_video: Option<PathBuf>,
    initial_folder: Option<PathBuf>,
    fullscreen: bool,
    state: Option<GpuWindowState>,
}

struct GpuWindowState {
    // Drop order matters on Wayland/Vulkan: GPU resources & surface MUST drop before `window`.
    egui_renderer: egui_wgpu::Renderer,
    spatial: SpatialRenderer,
    surface: wgpu::Surface<'static>,
    queue: wgpu::Queue,
    device: wgpu::Device,
    config: wgpu::SurfaceConfiguration,
    egui_state: egui_winit::State,
    core: AppCore,
    window: Arc<Window>,
}

impl ApplicationHandler for WindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }

        let mut attrs = Window::default_attributes()
            .with_title("SpacialMuse")
            .with_inner_size(LogicalSize::new(1360.0, 820.0));
        if self.fullscreen {
            attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(Arc::clone(&window))
            .expect("failed to create wgpu surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("no compatible GPU adapter found");

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("spacialmuse_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .expect("failed to create wgpu device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let core = AppCore::new(self.initial_video.take(), self.initial_folder.take());
        let egui_state = egui_winit::State::new(
            core.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);
        let spatial = SpatialRenderer::new(&device, &queue, format);

        self.state = Some(GpuWindowState {
            window,
            surface,
            device,
            queue,
            config,
            spatial,
            egui_state,
            egui_renderer,
            core,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(st) = &mut self.state else {
            return;
        };

        let _ = st.egui_state.on_window_event(&st.window, &event);

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::DroppedFile(path) => {
                st.core.handle_dropped_path(path);
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    st.config.width = new_size.width;
                    st.config.height = new_size.height;
                    st.surface.configure(&st.device, &st.config);
                }
            }
            WindowEvent::RedrawRequested => {
                let frame = match st.surface.get_current_texture() {
                    Ok(f) => f,
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        st.surface.configure(&st.device, &st.config);
                        return;
                    }
                    Err(_) => return,
                };
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());

                let raw_input = st.egui_state.take_egui_input(&st.window);
                let scale = st.window.scale_factor() as f32;
                let output = st.core.render_frame(
                    &st.device,
                    &st.queue,
                    &view,
                    &mut st.spatial,
                    &mut st.egui_renderer,
                    raw_input,
                    st.config.width,
                    st.config.height,
                    scale,
                );
                st.egui_state
                    .handle_platform_output(&st.window, output.platform_output);
                frame.present();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(st) = &self.state {
            let interval = if st.core.is_resting() {
                Duration::from_millis(80)
            } else {
                Duration::from_millis(16)
            };
            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + interval));
            st.window.request_redraw();
        }
    }
}
