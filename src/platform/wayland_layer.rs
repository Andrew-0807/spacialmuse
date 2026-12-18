use crate::platform::AppCore;
use crate::render::SpatialRenderer;
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::pointer::{PointerEvent, PointerEventKind, PointerHandler};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::{
    delegate_compositor, delegate_layer, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, registry_handlers,
};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_output, wl_pointer, wl_seat, wl_surface};
use wayland_client::{Connection, Proxy, QueueHandle};

/// Runs SpacialMuse as a true Wayland desktop wallpaper using `zwlr_layer_shell_v1`
/// (renders behind docks, panels, and normal desktop windows while staying interactive!).
pub fn run_wayland_wallpaper(
    initial_video: Option<PathBuf>,
    initial_folder: Option<PathBuf>,
    use_background_layer: bool,
) {
    let conn = Connection::connect_to_env().expect("failed to connect to Wayland display");
    let (globals, mut event_queue) =
        registry_queue_init(&conn).expect("failed to initialize Wayland registry");
    let qh = event_queue.handle();

    let compositor =
        CompositorState::bind(&globals, &qh).expect("wl_compositor is not available");
    let layer_shell = LayerShell::bind(&globals, &qh)
        .expect("zwlr_layer_shell_v1 not supported by this compositor — try --window mode");

    let wl_surface = compositor.create_surface(&qh);
    let layer = if use_background_layer {
        Layer::Background
    } else {
        Layer::Bottom
    };
    let layer_surface = layer_shell.create_layer_surface(
        &qh,
        wl_surface,
        layer,
        Some("spacialmuse-wallpaper"),
        None,
    );

    layer_surface.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    layer_surface.set_exclusive_zone(-1);
    layer_surface.set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
    layer_surface.commit();

    let mut state = WallpaperState {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        layer_surface,
        pointer: None,
        width: 1920,
        height: 1080,
        configured: false,
        exit: false,
        pending_events: Vec::new(),
        pointer_pos: Pos2::ZERO,
        gpu: None,
        core: AppCore::new(initial_video, initial_folder),
    };

    // Wait for initial configure so we know the real monitor resolution
    while !state.configured && !state.exit {
        event_queue
            .blocking_dispatch(&mut state)
            .expect("Wayland dispatch failed");
    }

    // Create wgpu surface directly on the Wayland layer surface
    let raw_display_handle = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(
        NonNull::new(conn.backend().display_ptr() as *mut _).unwrap(),
    ));
    let raw_window_handle = RawWindowHandle::Wayland(WaylandWindowHandle::new(
        NonNull::new(state.layer_surface.wl_surface().id().as_ptr() as *mut _).unwrap(),
    ));

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        ..Default::default()
    });
    let surface = unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle,
                raw_window_handle,
            })
            .expect("failed to create wgpu Wayland layer surface")
    };

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .expect("no compatible GPU adapter found");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("spacialmuse_wayland_device"),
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

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: state.width.max(1),
        height: state.height.max(1),
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &config);

    let spatial = SpatialRenderer::new(&device, &queue, format);
    let egui_renderer = egui_wgpu::Renderer::new(&device, format, None, 1, false);

    state.gpu = Some(WaylandGpu {
        surface,
        device,
        queue,
        config,
        spatial,
        egui_renderer,
    });

    while !state.exit {
        let frame_start = Instant::now();
        let _ = event_queue.dispatch_pending(&mut state);
        if let Some(guard) = event_queue.prepare_read() {
            let _ = guard.read();
            let _ = event_queue.dispatch_pending(&mut state);
        }

        state.render();

        let target = if state.core.is_resting() {
            Duration::from_millis(80)
        } else {
            Duration::from_millis(16)
        };
        if let Some(rem) = target.checked_sub(frame_start.elapsed()) {
            std::thread::sleep(rem);
        }
    }
}

struct WaylandGpu {
    egui_renderer: egui_wgpu::Renderer,
    spatial: SpatialRenderer,
    surface: wgpu::Surface<'static>,
    queue: wgpu::Queue,
    device: wgpu::Device,
    config: wgpu::SurfaceConfiguration,
}

struct WallpaperState {
    // Drop `gpu` (and its wgpu::Surface) before `layer_surface`.
    gpu: Option<WaylandGpu>,
    core: AppCore,
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    layer_surface: LayerSurface,
    pointer: Option<wl_pointer::WlPointer>,
    width: u32,
    height: u32,
    configured: bool,
    exit: bool,
    pending_events: Vec<Event>,
    pointer_pos: Pos2,
}

impl WallpaperState {
    fn render(&mut self) {
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        if gpu.config.width != self.width || gpu.config.height != self.height {
            gpu.config.width = self.width.max(1);
            gpu.config.height = self.height.max(1);
            gpu.surface.configure(&gpu.device, &gpu.config);
        }

        let frame = match gpu.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let raw_input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(self.width as f32, self.height as f32),
            )),
            events: std::mem::take(&mut self.pending_events),
            time: Some(self.core.started_at.elapsed().as_secs_f64()),
            ..Default::default()
        };

        let _ = self.core.render_frame(
            &gpu.device,
            &gpu.queue,
            &view,
            &mut gpu.spatial,
            &mut gpu.egui_renderer,
            raw_input,
            self.width,
            self.height,
            1.0,
        );

        frame.present();
    }
}

impl CompositorHandler for WallpaperState {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for WallpaperState {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl LayerShellHandler for WallpaperState {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if configure.new_size.0 > 0 {
            self.width = configure.new_size.0;
        }
        if configure.new_size.1 > 0 {
            self.height = configure.new_size.1;
        }
        self.configured = true;
    }
}

impl SeatHandler for WallpaperState {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            if let Ok(p) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(p);
            }
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer {
            if let Some(p) = self.pointer.take() {
                p.release();
            }
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for WallpaperState {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for ev in events {
            let pos = Pos2::new(ev.position.0 as f32, ev.position.1 as f32);
            self.pointer_pos = pos;
            match ev.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    self.pending_events.push(Event::PointerMoved(pos));
                }
                PointerEventKind::Leave { .. } => {
                    self.pending_events.push(Event::PointerGone);
                }
                PointerEventKind::Press { button, .. } => {
                    if let Some(btn) = map_wayland_button(button) {
                        self.pending_events.push(Event::PointerButton {
                            pos,
                            button: btn,
                            pressed: true,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
                PointerEventKind::Release { button, .. } => {
                    if let Some(btn) = map_wayland_button(button) {
                        self.pending_events.push(Event::PointerButton {
                            pos,
                            button: btn,
                            pressed: false,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
                PointerEventKind::Axis { vertical, horizontal, .. } => {
                    self.pending_events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(-horizontal.absolute as f32, -vertical.absolute as f32),
                        modifiers: Modifiers::NONE,
                    });
                }
            }
        }
    }
}

fn map_wayland_button(code: u32) -> Option<PointerButton> {
    match code {
        0x110 => Some(PointerButton::Primary),
        0x111 => Some(PointerButton::Secondary),
        0x112 => Some(PointerButton::Middle),
        _ => None,
    }
}

delegate_compositor!(WallpaperState);
delegate_output!(WallpaperState);
delegate_seat!(WallpaperState);
delegate_pointer!(WallpaperState);
delegate_layer!(WallpaperState);
delegate_registry!(WallpaperState);

impl ProvidesRegistryState for WallpaperState {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}
