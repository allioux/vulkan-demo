use std::sync::Arc;

use ash::vk;

use super::Device;

device_handle!(PipelineLayout, vk::PipelineLayout, destroy_pipeline_layout);
