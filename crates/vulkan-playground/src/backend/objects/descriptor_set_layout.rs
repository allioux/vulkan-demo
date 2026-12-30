use std::sync::Arc;

use ash::vk;

use super::Device;

device_handle!(
    DescriptorSetLayout,
    vk::DescriptorSetLayout,
    destroy_descriptor_set_layout
);
