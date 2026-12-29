use std::sync::Arc;

use ash::khr::surface;
use ash::{Entry, vk};
use winit::{
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::Window,
};

use super::objects::Instance;
use crate::error::{RenderError, Result, VkResultExt};

pub struct SurfaceData {
    pub surface_extension: surface::Instance,
    pub surface: vk::SurfaceKHR,
    _instance: Arc<Instance>,
    // The native window must outlive the surface, which Drop destroys before any field.
    _window: Arc<Window>,
}

impl SurfaceData {
    pub fn new(entry: &Entry, instance: &Arc<Instance>, window: Arc<Window>) -> Result<Arc<Self>> {
        let surface_extension = surface::Instance::load(entry, instance.as_ref());
        let display_handle = window
            .display_handle()
            .map_err(RenderError::GetDisplayHandle)?;
        let surface_factory =
            ash_window::SurfaceFactory::new(entry, instance.as_ref(), display_handle.as_raw())
                .map_vk(RenderError::CreateSurfaceFactory)?;
        let window_handle = window
            .window_handle()
            .map_err(RenderError::GetWindowHandle)?;
        let surface = unsafe { surface_factory.create_surface(window_handle.as_raw(), None) }
            .map_vk(RenderError::CreateSurface)?;

        Ok(Arc::new(Self {
            surface_extension,
            surface,
            _instance: Arc::clone(instance),
            _window: window,
        }))
    }
}

impl Drop for SurfaceData {
    fn drop(&mut self) {
        unsafe {
            self.surface_extension.destroy_surface(self.surface, None);
        }
    }
}
