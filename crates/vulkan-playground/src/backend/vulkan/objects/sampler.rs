use std::sync::Arc;

use ash::vk;

use super::Device;

device_handle!(Sampler, vk::Sampler, destroy_sampler);
