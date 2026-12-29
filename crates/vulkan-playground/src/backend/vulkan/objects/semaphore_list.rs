use std::{ops::Deref, sync::Arc};

use ash::vk;

use super::Device;

device_handle_list!(SemaphoreList, vk::Semaphore, destroy_semaphore);
