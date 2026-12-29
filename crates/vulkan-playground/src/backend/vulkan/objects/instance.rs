use std::{ops::Deref, sync::Arc};

pub struct Instance {
    instance: ash::Instance,
}

impl Instance {
    pub fn new(instance: ash::Instance) -> Arc<Self> {
        Arc::new(Self { instance })
    }
}

impl Deref for Instance {
    type Target = ash::Instance;

    fn deref(&self) -> &Self::Target {
        &self.instance
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            self.instance.destroy_instance(None);
        }
    }
}
