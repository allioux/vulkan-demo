use std::error::Error;
use std::sync::Arc;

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

mod base;

mod vulkan_example;
use vulkan_example::VulkanExample;

struct Application {
    vulkan_example: Option<VulkanExample>,
    window: Option<Arc<Window>>,
    failed: bool,
}

impl Application {
    fn new() -> Application {
        Application {
            vulkan_example: None,
            window: None,
            failed: false,
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, context: &str, error: impl std::fmt::Display) {
        eprintln!("{context}: {error}");
        self.failed = true;
        event_loop.exit();
    }

    fn draw_frame(&mut self, event_loop: &ActiveEventLoop) {
        let result = match self.vulkan_example.as_mut() {
            Some(vulkan_example) => vulkan_example.draw_frame(),
            None => Ok(()),
        };
        if let Err(error) = result {
            self.fail(event_loop, "Failed to draw frame", error);
        }
    }

    fn resize(&mut self, event_loop: &ActiveEventLoop, size: PhysicalSize<u32>) {
        let result = match self.vulkan_example.as_mut() {
            Some(vulkan_example) => vulkan_example
                .resize(size)
                .and_then(|()| vulkan_example.draw_frame()),
            None => Ok(()),
        };
        if let Err(error) = result {
            self.fail(event_loop, "Failed to resize or draw", error);
        }
    }
}

impl ApplicationHandler for Application {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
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

        match VulkanExample::new(Arc::clone(&window)) {
            Ok(vulkan_example) => {
                self.vulkan_example = Some(vulkan_example);
                self.window = Some(window);
            }
            Err(error) => self.fail(event_loop, "Failed to initialize Vulkan", error),
        }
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
            _ => (),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.draw_frame(event_loop);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut app = Application::new();
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut app)?;

    if app.failed {
        return Err("Application failed".into());
    }
    Ok(())
}
