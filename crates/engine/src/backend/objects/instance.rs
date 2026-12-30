use std::{ops::Deref, sync::Arc};

use crate::validation::ValidationLog;

pub struct Instance {
    instance: ash::Instance,
    validation_log: ValidationLog,
}

impl Instance {
    pub fn new(instance: ash::Instance, validation_log: ValidationLog) -> Arc<Self> {
        Arc::new(Self {
            instance,
            validation_log,
        })
    }

    pub(crate) fn validation_log(&self) -> ValidationLog {
        self.validation_log.clone()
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
