use std::{ops::Deref, sync::Arc};

use ash::vk;

use super::{CommandPool, Device};

pub struct CommandBufferList {
    device: Arc<Device>,
    command_pool: Arc<CommandPool>,
    handles: Vec<vk::CommandBuffer>,
}

impl CommandBufferList {
    pub fn new(
        device: &Arc<Device>,
        command_pool: &Arc<CommandPool>,
        handles: Vec<vk::CommandBuffer>,
    ) -> Self {
        Self {
            device: Arc::clone(device),
            command_pool: Arc::clone(command_pool),
            handles,
        }
    }

    pub fn cleanup(&mut self) {
        if self.handles.is_empty() {
            return;
        }

        unsafe {
            self.device
                .free_command_buffers(self.command_pool.handle(), &self.handles);
        }
        self.handles.clear();
    }
}

impl Deref for CommandBufferList {
    type Target = [vk::CommandBuffer];

    fn deref(&self) -> &Self::Target {
        &self.handles
    }
}

impl Drop for CommandBufferList {
    fn drop(&mut self) {
        self.cleanup();
    }
}
