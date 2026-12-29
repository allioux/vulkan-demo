use std::error::Error;
use std::sync::Arc;

use ash::khr::surface;
use ash::{vk, Entry};
use winit::{
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::Window,
};

use super::owners::Instance;

pub struct SurfaceData {
    pub surface_extension: surface::Instance,
    pub surface: vk::SurfaceKHR,
    _instance: Arc<Instance>,
}

impl SurfaceData {
    pub fn new(
        entry: &Entry,
        instance: &Arc<Instance>,
        window: &Window,
    ) -> Result<Arc<Self>, Box<dyn Error>> {
        let surface_extension = surface::Instance::load(entry, instance.as_ref());
        let surface_factory = ash_window::SurfaceFactory::new(
            entry,
            instance.as_ref(),
            window.display_handle()?.as_raw(),
        )?;
        let surface =
            unsafe { surface_factory.create_surface(window.window_handle()?.as_raw(), None)? };

        Ok(Arc::new(Self {
            surface_extension,
            surface,
            _instance: Arc::clone(instance),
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
