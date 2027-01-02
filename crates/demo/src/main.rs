// Players start the packaged game without a terminal.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod audio;
mod camera_controller;
mod cli;
mod collision;
mod gltf;
mod gui;
mod retry;
mod stats;
mod viewer;
mod walker;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use audio::Audio;
use camera_controller::ControlKey;
use eyre::{Report, Result, WrapErr};
use gui::Gui;
use retry::RetryState;
use stats::StatsOverlay;
use viewer::{Viewer, ViewerAssets, ViewerShaders};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{CursorGrabMode, Theme, Window};

use engine::{FrameStatus, RenderError, Renderer, ShaderInterface};

fn joined_or_none(values: &[String]) -> String {
    if values.is_empty() {
        "none".to_owned()
    } else {
        values.join(", ")
    }
}

fn control_key(event: &KeyEvent) -> Option<ControlKey> {
    let PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    match code {
        KeyCode::KeyW => Some(ControlKey::Forward),
        KeyCode::KeyS => Some(ControlKey::Backward),
        KeyCode::KeyA => Some(ControlKey::Left),
        KeyCode::KeyD => Some(ControlKey::Right),
        KeyCode::KeyE => Some(ControlKey::Up),
        KeyCode::KeyQ => Some(ControlKey::Down),
        KeyCode::Space => Some(ControlKey::Jump),
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Some(ControlKey::Speed),
        _ => None,
    }
}

/// The viewer stays usable without sound.
fn start_audio(sounds: &[gltf::MapSound], camera: &engine::Camera) -> Option<Audio> {
    if sounds.is_empty() {
        return None;
    }
    let directory = assets::directory().join("sounds");
    match Audio::new(sounds, &directory, camera) {
        Ok(audio) => Some(audio),
        Err(error) => {
            eprintln!("Continuing without sound: {error:#}");
            None
        }
    }
}

struct Application {
    renderer: Option<Renderer>,
    viewer: Option<Viewer>,
    gui: Option<Gui>,
    stats: Option<StatsOverlay>,
    audio: Option<Audio>,
    window: Option<Arc<Window>>,
    map_path: PathBuf,
    failure: Option<Report>,
    retry: RetryState,
    suspended: bool,
    last_frame: Instant,
    cursor_grabbed: bool,
    /// The last frame was not presented, so `RedrawRequested` may never come: on Wayland,
    /// the signal it waits for is only sent along with a presented frame.
    redraw_directly: bool,
}

impl Application {
    fn new(map_path: PathBuf) -> Application {
        Application {
            renderer: None,
            viewer: None,
            gui: None,
            stats: None,
            audio: None,
            window: None,
            map_path,
            failure: None,
            retry: RetryState::default(),
            suspended: false,
            last_frame: Instant::now(),
            cursor_grabbed: false,
            redraw_directly: false,
        }
    }

    fn capture_cursor(&mut self) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let result = window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
        match result {
            Ok(()) => {
                self.cursor_grabbed = true;
                window.set_cursor_visible(false);
            }
            Err(error) => eprintln!("Failed to capture the cursor: {error}"),
        }
    }

    fn release_cursor(&mut self) {
        if self.cursor_grabbed
            && let Some(window) = self.window.as_ref()
            && let Err(error) = window.set_cursor_grab(CursorGrabMode::None)
        {
            eprintln!("Failed to release the cursor: {error}");
        }
        self.cursor_grabbed = false;
        if let Some(window) = self.window.as_ref() {
            window.set_cursor_visible(true);
        }
        if let Some(viewer) = self.viewer.as_mut() {
            viewer.controller.clear_input();
        }
    }

    fn keyboard_input(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        if event.state == ElementState::Pressed
            && !event.repeat
            && matches!(&event.logical_key, Key::Named(NamedKey::Escape))
        {
            if self.cursor_grabbed {
                self.release_cursor();
            } else {
                event_loop.exit();
            }
            return;
        }

        if event.state == ElementState::Pressed
            && !event.repeat
            && event.physical_key == PhysicalKey::Code(KeyCode::F3)
        {
            if let Some(stats) = self.stats.as_mut() {
                stats.toggle();
            }
            return;
        }

        if event.state == ElementState::Pressed
            && !event.repeat
            && event.physical_key == PhysicalKey::Code(KeyCode::KeyM)
        {
            if let Some(audio) = self.audio.as_mut() {
                let mut volume = audio.volume();
                volume.muted = !volume.muted;
                audio.set_volume(volume);
            }
            return;
        }

        if event.state == ElementState::Pressed
            && !event.repeat
            && event.physical_key == PhysicalKey::Code(KeyCode::KeyF)
        {
            if let Some(viewer) = self.viewer.as_mut() {
                viewer.controller.toggle_flying();
            }
            return;
        }

        if let Some(key) = control_key(event)
            && let Some(viewer) = self.viewer.as_mut()
        {
            viewer
                .controller
                .set_key(key, event.state == ElementState::Pressed);
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, context: &str, error: impl Into<Report>) {
        if self.failure.is_some() {
            return;
        }

        let report = error.into().wrap_err(context.to_owned());
        eprintln!("{report:?}");
        self.failure = Some(report);
        event_loop.exit();
    }

    fn handle_error(&mut self, event_loop: &ActiveEventLoop, context: &str, error: RenderError) {
        if error.is_retry_pending()
            && let Some(deadline) = self.retry.schedule(Instant::now())
        {
            eprintln!("{context}: {error}");
            event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            return;
        }
        self.fail(event_loop, context, error);
    }

    fn handle_status(&mut self, event_loop: &ActiveEventLoop, status: FrameStatus) {
        match status {
            FrameStatus::Presented | FrameStatus::Recreated => {
                self.suspended = false;
                self.retry.clear();
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            FrameStatus::Suspended => {
                self.suspended = true;
                self.retry.clear();
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        }
    }

    fn check_validation(&self) -> std::result::Result<(), RenderError> {
        match self.renderer.as_ref() {
            Some(renderer) => renderer.validation_log().check(),
            None => Ok(()),
        }
    }

    fn initialize(&mut self, event_loop: &ActiveEventLoop) {
        if self.failure.is_some() || self.renderer.is_some() {
            return;
        }

        let Some(window) = self.window.as_ref().cloned() else {
            return;
        };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }

        let assets = match ViewerAssets::load(&self.map_path) {
            Ok(assets) => assets,
            Err(error) => {
                self.fail(event_loop, "Failed to load map", error);
                return;
            }
        };
        let ViewerAssets {
            config,
            shaders:
                ViewerShaders {
                    textured,
                    lightmapped,
                },
            map,
        } = assets;
        let sounds = map.sounds.clone();
        let result: Result<(Renderer, Viewer)> = (|| {
            let mut renderer = Renderer::new(window, config)?;
            let instance_info = renderer.instance_info();
            let device_info = renderer.device_info();
            println!(
                "Using Vulkan device: {} (driver: {})",
                device_info.name,
                device_info.driver_name.as_deref().unwrap_or("unknown")
            );
            println!("  type: {}", device_info.device_type);
            println!("  API version: {}", device_info.api_version);
            println!("  driver version: {:#x}", device_info.driver_version);
            if let Some(driver_info) = &device_info.driver_info {
                println!("  driver info: {driver_info}");
            }
            println!(
                "  vendor/device IDs: {:#06x}/{:#06x}",
                device_info.vendor_id, device_info.device_id
            );
            println!(
                "  device extensions: {}",
                joined_or_none(&device_info.extensions)
            );
            println!("Vulkan instance:");
            println!("  version: {}", instance_info.instance_version);
            println!(
                "  requested API version: {}",
                instance_info.requested_api_version
            );
            println!(
                "  instance extensions: {}",
                joined_or_none(&instance_info.extensions)
            );
            println!("  layers: {}", joined_or_none(&instance_info.layers));
            let textured_program =
                renderer.create_shader_program(textured, ShaderInterface::TexturedMaterial)?;
            let lightmapped_program = renderer
                .create_shader_program(lightmapped, ShaderInterface::LightmappedMaterial)?;
            let viewer = Viewer::new(&mut renderer, textured_program, lightmapped_program, map)?;
            renderer.validation_log().check()?;
            Ok((renderer, viewer))
        })();
        match result {
            Ok((renderer, viewer)) => {
                self.stats = Some(StatsOverlay::new(renderer.device_info().name.clone()));
                self.audio = start_audio(&sounds, &viewer.controller.camera());
                self.renderer = Some(renderer);
                self.viewer = Some(viewer);
            }
            Err(error) => self.fail(event_loop, "Failed to initialize Vulkan", error),
        }
    }

    fn render_viewer(&mut self) -> std::result::Result<FrameStatus, RenderError> {
        let now = Instant::now();
        let delta = now.duration_since(self.last_frame);
        self.last_frame = now;
        let (Some(renderer), Some(viewer)) = (self.renderer.as_mut(), self.viewer.as_mut()) else {
            return Ok(FrameStatus::Suspended);
        };
        if let (Some(window), Some(gui), Some(stats)) =
            (&self.window, &mut self.gui, &mut self.stats)
        {
            if stats.add_frame(delta, renderer.gpu_frame_time()) {
                stats.refresh(&renderer.stats());
            }
            let mut volume = self.audio.as_ref().map(Audio::volume);
            gui.run(window, renderer, self.cursor_grabbed, |ui| {
                stats.show(ui, volume.as_mut());
            })?;
            if let (Some(audio), Some(volume)) = (self.audio.as_mut(), volume) {
                audio.set_volume(volume);
            }
        }
        viewer.controller.update(delta);
        if let Some(audio) = self.audio.as_mut() {
            audio.follow(&viewer.controller.camera());
        }
        renderer.sync_scene(viewer.scene())?;
        // On Wayland, this delays the next redraw until the compositor wants a new frame.
        // Other platforms ignore it.
        if let Some(window) = &self.window {
            window.pre_present_notify();
        }
        renderer.render(&viewer.controller.camera())
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        if self.failure.is_some() {
            return;
        }

        let result = self.render_viewer().and_then(|status| {
            self.check_validation()?;
            Ok(status)
        });
        self.redraw_directly = !matches!(result, Ok(FrameStatus::Presented));
        match result {
            Ok(status) => self.handle_status(event_loop, status),
            Err(error) => self.handle_error(event_loop, "Failed to draw frame", error),
        }
    }

    fn request_redraw(&self) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn resize(&mut self, event_loop: &ActiveEventLoop, size: PhysicalSize<u32>) {
        if self.failure.is_some() {
            return;
        }

        if self.renderer.is_none() {
            self.initialize(event_loop);
            if self.renderer.is_some() {
                self.retry.clear();
                self.suspended = false;
                self.request_redraw();
                return;
            }
        }

        let result = match self.renderer.as_mut() {
            Some(renderer) => renderer.resize(size),
            None => Ok(FrameStatus::Suspended),
        };
        let result = result.and_then(|status| {
            self.check_validation()?;
            Ok(status)
        });
        match result {
            Ok(status) => {
                let redraw = matches!(status, FrameStatus::Presented | FrameStatus::Recreated);
                self.handle_status(event_loop, status);
                if redraw {
                    self.request_redraw();
                }
            }
            Err(error) => self.handle_error(event_loop, "Failed to resize", error),
        }
    }
}

impl ApplicationHandler for Application {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // The renderer stays bound to its original window, so never replace it.
        if self.window.is_some() {
            return;
        }

        let window_attributes = winit::window::Window::default_attributes()
            .with_title("Dream Garden")
            .with_theme(Some(Theme::Dark))
            .with_inner_size(LogicalSize {
                width: 1024,
                height: 768,
            });

        let window = match event_loop.create_window(window_attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fail(event_loop, "Failed to create window", error);
                return;
            }
        };
        println!("Controls: WASD move, Shift for speed, Space to jump.");
        println!("F switches between walking and flying, where Q/E move down/up.");
        println!("Click to capture the mouse; Esc releases it, then Esc again exits.");
        println!("F3 shows or hides the performance window. M mutes the sound.");
        self.gui = Some(Gui::new(&window));
        self.window = Some(window);
        self.initialize(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        // The interface gets no input while the mouse is captured, only window changes.
        let is_input = matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
                | WindowEvent::CursorMoved { .. }
        );
        let used_by_gui = !(is_input && self.cursor_grabbed)
            && match (&self.window, &mut self.gui) {
                (Some(window), Some(gui)) => gui.window_event(window, &event),
                _ => false,
            };
        match event {
            // Releases always reach the controller, so that no key stays pressed.
            WindowEvent::KeyboardInput { event, .. }
                if !used_by_gui || event.state == ElementState::Released =>
            {
                self.keyboard_input(event_loop, &event);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let over_gui = self.gui.as_ref().is_some_and(Gui::wants_pointer);
                if !self.cursor_grabbed && !over_gui {
                    self.capture_cursor();
                }
            }
            WindowEvent::Focused(false) => self.release_cursor(),
            WindowEvent::CloseRequested => {
                self.release_cursor();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => self.resize(event_loop, size),
            WindowEvent::RedrawRequested => self.draw_frame(event_loop),
            _ => (),
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.cursor_grabbed
            && let Some(viewer) = self.viewer.as_mut()
        {
            viewer.controller.add_mouse_delta(delta);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.failure.is_some() {
            return;
        }

        if let Some(deadline) = self.retry.deadline() {
            let now = Instant::now();
            if now < deadline {
                event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            } else {
                let size = self.window.as_ref().map(|window| window.inner_size());
                if let Some(size) = size {
                    self.retry.clear_deadline();
                    self.resize(event_loop, size);
                } else {
                    self.retry.clear();
                }
            }
            return;
        }

        if self.suspended {
            event_loop.set_control_flow(ControlFlow::Wait);
        } else {
            if self.redraw_directly {
                event_loop.set_control_flow(ControlFlow::Poll);
                self.draw_frame(event_loop);
            } else {
                // Sleep until the redraw is due.
                event_loop.set_control_flow(ControlFlow::Wait);
                self.request_redraw();
            }
        }
    }
}

fn main() -> Result<()> {
    let result = run();
    #[cfg(all(not(debug_assertions), any(windows, target_os = "macos")))]
    if let Err(error) = &result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("The game cannot run")
            .set_description(format!("{error:#}"))
            .show();
    }
    result
}

fn run() -> Result<()> {
    let assets = assets::directory();
    let map_path = match cli::parse(std::env::args_os().skip(1), &assets)? {
        cli::Command::Help => {
            println!("{}", cli::USAGE);
            return Ok(());
        }
        cli::Command::View(path) => path,
    };
    println!("Loading map: {}", map_path.display());
    let mut app = Application::new(map_path);
    let event_loop = EventLoop::new().wrap_err("Failed to create event loop")?;
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop.run_app(&mut app).wrap_err("Event loop failed")?;

    let validation_log = app.renderer.as_ref().map(Renderer::validation_log);
    let failure = app.failure.take();
    drop(app);
    if let Some(error) = failure {
        return Err(error);
    }
    if let Some(log) = validation_log {
        log.check().wrap_err("Vulkan validation failed")?;
    }
    Ok(())
}
