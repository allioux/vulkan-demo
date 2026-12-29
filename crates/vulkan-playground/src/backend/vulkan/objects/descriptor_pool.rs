use std::sync::Arc;

use ash::vk;

use super::Device;

device_handle!(DescriptorPool, vk::DescriptorPool, destroy_descriptor_pool);
