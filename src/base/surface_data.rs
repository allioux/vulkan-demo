use std::error::Error;

use ash::khr::surface;
use ash::{vk, Entry, Instance};
use winit::{
    raw_window_handle::{HasDisplayHandle, HasWindowHandle},
    window::Window,
};

pub struct SurfaceData {
    pub surface_extension: surface::Instance,
    pub surface: vk::SurfaceKHR,
}

impl SurfaceData {
    pub fn new(
        entry: &Entry,
        instance: &Instance,
        window: &Window,
    ) -> Result<SurfaceData, Box<dyn Error>> {
        unsafe {
            let surface_extension = surface::Instance::load(entry, instance);
            let surface_factory = ash_window::SurfaceFactory::new(
                entry,
                instance,
                window.display_handle()?.as_raw(),
            )?;
            let surface = surface_factory.create_surface(window.window_handle()?.as_raw(), None)?;

            Ok(SurfaceData {
                surface_extension,
                surface,
            })
        }
    }
}
