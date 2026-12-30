mod demo;

use std::sync::Arc;

use demo::{Demo, DemoAssets, create_object_descs, run_destruction_cycle};
use eyre::{Report, Result, WrapErr};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{KeyEvent, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::Window;
use winit::{
    event,
    event_loop::{ControlFlow, EventLoop},
};

use vulkan_playground::{FrameStatus, RenderError, Renderer, ShaderInterface};

fn joined_or_none(values: &[String]) -> String {
    if values.is_empty() {
        "none".to_owned()
    } else {
        values.join(", ")
    }
}

fn ensure_self_test_completed(run_self_test: bool, completed: bool) -> Result<()> {
    if run_self_test && !completed {
        Err(eyre::eyre!("Vulkan self-test did not complete"))
    } else {
        Ok(())
    }
}

struct Application {
    renderer: Option<Renderer>,
    demo: Option<Demo>,
    window: Option<Arc<Window>>,
    failure: Option<Report>,
    run_self_test: bool,
    self_test_completed: bool,
}

impl Application {
    fn new(run_self_test: bool) -> Application {
        Application {
            renderer: None,
            demo: None,
            window: None,
            failure: None,
            run_self_test,
            self_test_completed: false,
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
        if matches!(&error, RenderError::RecreatePending(_)) {
            eprintln!("{context}: {error}");
            return;
        }
        self.fail(event_loop, context, error);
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

        let assets = match DemoAssets::load() {
            Ok(assets) => assets,
            Err(error) => {
                self.fail(event_loop, "Failed to load demo assets", error);
                return;
            }
        };
        let DemoAssets {
            config,
            shaders,
            mesh,
            room_texture,
            checker_texture,
        } = assets;
        let frames_in_flight = config.frames_in_flight.get();
        let run_self_test = self.run_self_test;
        let result: Result<(Renderer, Demo)> = (|| {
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
            let program =
                renderer.create_shader_program(shaders, ShaderInterface::TexturedMaterial)?;
            let objects =
                create_object_descs(&mut renderer, program, mesh, room_texture, checker_texture)?;
            let mut demo = Demo::new(&mut renderer, objects)?;
            if run_self_test {
                run_destruction_cycle(&mut renderer, &mut demo, frames_in_flight)?;
                println!("Vulkan destruction self-test passed");
            }
            Ok((renderer, demo))
        })();
        match result {
            Ok((renderer, demo)) => {
                self.renderer = Some(renderer);
                self.demo = Some(demo);
                if self.run_self_test {
                    // The destruction cycle already completed its bounded presented-frame checks.
                    self.self_test_completed = true;
                    event_loop.exit();
                }
            }
            Err(error) => self.fail(event_loop, "Failed to initialize Vulkan", error),
        }
    }

    fn render_demo(&mut self) -> std::result::Result<FrameStatus, RenderError> {
        let (Some(renderer), Some(demo)) = (self.renderer.as_mut(), self.demo.as_mut()) else {
            return Ok(FrameStatus::Suspended);
        };
        demo.update_scene();
        renderer.sync_scene(demo.scene())?;
        renderer.render(&demo.camera)
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        if self.failure.is_some() {
            return;
        }

        let result = self.render_demo();
        if let Err(error) = result {
            self.handle_error(event_loop, "Failed to draw frame", error);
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
                self.request_redraw();
                return;
            }
        }

        let result = match self.renderer.as_mut() {
            Some(renderer) => renderer.resize(size),
            None => Ok(FrameStatus::Suspended),
        };
        match result {
            Ok(FrameStatus::Recreated) => self.request_redraw(),
            Ok(_) => {}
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
            .with_title("Vulkan playground")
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
        window.set_cursor_visible(false);
        self.window = Some(window);
        self.initialize(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: event::WindowEvent,
    ) {
        match event {
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        ..
                    },
                ..
            }
            | WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self.resize(event_loop, size),
            WindowEvent::RedrawRequested => self.draw_frame(event_loop),
            _ => (),
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if self.failure.is_none() {
            self.request_redraw();
        }
    }
}

fn main() -> Result<()> {
    let run_self_test = std::env::args()
        .skip(1)
        .any(|argument| argument == "--self-test");
    let mut app = Application::new(run_self_test);
    let event_loop = EventLoop::new().wrap_err("Failed to create event loop")?;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut app).wrap_err("Event loop failed")?;

    let run_self_test = app.run_self_test;
    let self_test_completed = app.self_test_completed;
    let failure = app.failure.take();
    drop(app);
    if let Some(error) = failure {
        return Err(error);
    }
    ensure_self_test_completed(run_self_test, self_test_completed)?;
    if run_self_test {
        println!("Vulkan self-test application shutdown complete");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::ensure_self_test_completed;

    #[test]
    fn self_test_completion_is_required_only_in_self_test_mode() {
        assert!(ensure_self_test_completed(false, false).is_ok());
        assert!(ensure_self_test_completed(true, false).is_err());
        assert!(ensure_self_test_completed(true, true).is_ok());
    }
}
