use std::sync::Arc;

use ash::vk;

use super::Device;

device_handle!(CommandPool, vk::CommandPool, destroy_command_pool);
