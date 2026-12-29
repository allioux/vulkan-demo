use std::{ops::Deref, sync::Arc};

use super::Instance;

pub struct Device {
    device: ash::Device,
    _instance: Arc<Instance>,
}

impl Device {
    pub fn new(device: ash::Device, instance: &Arc<Instance>) -> Arc<Self> {
        Arc::new(Self {
            device,
            _instance: Arc::clone(instance),
        })
    }
}

impl Deref for Device {
    type Target = ash::Device;

    fn deref(&self) -> &Self::Target {
        &self.device
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_device(None);
        }
    }
}
