use std::{ops::Deref, sync::Arc};

use ash::vk;

use super::Device;

device_handle_list!(FenceList, vk::Fence, destroy_fence);
