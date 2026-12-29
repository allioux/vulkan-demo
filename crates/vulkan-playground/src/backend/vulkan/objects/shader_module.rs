use std::sync::Arc;

use ash::vk;

use super::Device;

device_handle!(ShaderModule, vk::ShaderModule, destroy_shader_module);
