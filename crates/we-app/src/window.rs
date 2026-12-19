//! The window: winit for the window and input, the shared [`Renderer`] for drawing. Prints the
//! average frame time every two seconds so a change can be measured on the machine it runs on.

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::camera::Camera;
use crate::gpu::{self, Renderer};
use crate::mesh::Mesh;

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    renderer: Renderer,
}

struct App {
    mesh: Mesh,
    camera: Camera,
    size: (u32, u32),
    gpu: Option<Gpu>,
    error: Option<String>,
    dragging: bool,
    last_cursor: Option<(f64, f64)>,
    frames: u32,
    frame_time: Duration,
    since: Instant,
}

impl App {
    fn start(&mut self, el: &ActiveEventLoop) -> Result<Gpu, String> {
        let attrs = Window::default_attributes()
            .with_title("world")
            .with_inner_size(winit::dpi::LogicalSize::new(self.size.0, self.size.1));
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(el.owned_display_handle()),
            ));
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| e.to_string())?;
        let (adapter, device, queue) = gpu::open(&instance, Some(&surface))?;
        eprintln!("drawing on {}", adapter.get_info().name);
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("this window cannot be drawn to")?;
        config.format = config.format.add_srgb_suffix();
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let depth = gpu::depth_view(&device, config.width, config.height);
        let renderer = Renderer::new(&device, config.format, &self.mesh);
        Ok(Gpu {
            window,
            surface,
            device,
            queue,
            config,
            depth,
            renderer,
        })
    }

    fn draw(&mut self) {
        let Some(g) = &mut self.gpu else { return };
        let t = Instant::now();
        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => f,
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                drop(f);
                g.surface.configure(&g.device, &g.config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                g.surface.configure(&g.device, &g.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = g.device.create_command_encoder(&Default::default());
        let aspect = g.config.width as f32 / g.config.height.max(1) as f32;
        g.renderer.draw(
            &g.queue,
            &mut encoder,
            &view,
            &g.depth,
            &self.camera,
            aspect,
        );
        g.queue.submit([encoder.finish()]);
        g.window.pre_present_notify();
        g.queue.present(frame);
        self.frames += 1;
        self.frame_time += t.elapsed();
        if self.since.elapsed() >= Duration::from_secs(2) {
            let ms = self.frame_time.as_secs_f64() * 1000.0 / self.frames.max(1) as f64;
            eprintln!("{} frames, {ms:.2} ms of work each", self.frames);
            self.frames = 0;
            self.frame_time = Duration::ZERO;
            self.since = Instant::now();
        }
    }

    fn redraw(&self) {
        if let Some(g) = &self.gpu {
            g.window.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        match self.start(el) {
            Ok(g) => {
                g.window.request_redraw();
                self.gpu = Some(g);
            }
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Escape) => el.exit(),
                    Key::Character("q") => self.camera.yaw += std::f32::consts::FRAC_PI_8,
                    Key::Character("e") => self.camera.yaw -= std::f32::consts::FRAC_PI_8,
                    _ => {}
                }
                self.redraw();
            }
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gpu {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.device, &g.config);
                    g.depth = gpu::depth_view(&g.device, g.config.width, g.config.height);
                }
                self.redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left | MouseButton::Right,
                ..
            } => {
                self.dragging = state == ElementState::Pressed;
                self.last_cursor = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.dragging {
                    if let (Some((x, y)), Some(g)) = (self.last_cursor, &self.gpu) {
                        // Metres per pixel: the view is 2 * half_height tall.
                        let k = 2.0 * self.camera.half_height / g.config.height.max(1) as f32;
                        let dx = (position.x - x) as f32;
                        let dy = (position.y - y) as f32;
                        self.camera.pan(-dx * k, dy * k);
                        self.redraw();
                    }
                    self.last_cursor = Some((position.x, position.y));
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.camera.half_height =
                    (self.camera.half_height * 0.9f32.powf(steps)).clamp(4.0, 2000.0);
                self.redraw();
            }
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }
}

/// Open the window and run until it is closed.
pub fn run(mesh: Mesh, camera: Camera, width: u32, height: u32) -> Result<(), String> {
    let el = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        mesh,
        camera,
        size: (width, height),
        gpu: None,
        error: None,
        dragging: false,
        last_cursor: None,
        frames: 0,
        frame_time: Duration::ZERO,
        since: Instant::now(),
    };
    el.run_app(&mut app).map_err(|e| e.to_string())?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
