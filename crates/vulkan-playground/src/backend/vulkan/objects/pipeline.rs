use std::sync::Arc;

use ash::vk;

use super::{Device, PipelineLayout};

pub struct Pipeline {
    device: Arc<Device>,
    handle: vk::Pipeline,
    _layout: Arc<PipelineLayout>,
}

impl Pipeline {
    pub fn new(device: &Arc<Device>, handle: vk::Pipeline, layout: &Arc<PipelineLayout>) -> Self {
        Self {
            device: Arc::clone(device),
            handle,
            _layout: Arc::clone(layout),
        }
    }

    pub fn handle(&self) -> vk::Pipeline {
        self.handle
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_pipeline(self.handle, None);
        }
    }
}
