macro_rules! device_handle {
    ($name:ident, $handle_type:ty, $destroy:ident) => {
        pub struct $name {
            device: Arc<Device>,
            handle: $handle_type,
        }

        impl $name {
            pub fn new(device: &Arc<Device>, handle: $handle_type) -> Arc<Self> {
                Arc::new(Self {
                    device: Arc::clone(device),
                    handle,
                })
            }

            pub fn handle(&self) -> $handle_type {
                self.handle
            }
        }

        impl Drop for $name {
            fn drop(&mut self) {
                unsafe {
                    self.device.$destroy(self.handle, None);
                }
            }
        }
    };
}

macro_rules! device_handle_list {
    ($name:ident, $handle_type:ty, $destroy:ident) => {
        pub struct $name {
            device: Arc<Device>,
            handles: Vec<$handle_type>,
        }

        impl $name {
            pub fn new(device: &Arc<Device>) -> Self {
                Self {
                    device: Arc::clone(device),
                    handles: Vec::new(),
                }
            }

            pub fn push(&mut self, handle: $handle_type) {
                self.handles.push(handle);
            }

            pub fn cleanup(&mut self) {
                while let Some(handle) = self.handles.pop() {
                    unsafe {
                        self.device.$destroy(handle, None);
                    }
                }
            }
        }

        impl Extend<$handle_type> for $name {
            fn extend<T: IntoIterator<Item = $handle_type>>(&mut self, iter: T) {
                for handle in iter {
                    self.push(handle);
                }
            }
        }

        impl Deref for $name {
            type Target = [$handle_type];

            fn deref(&self) -> &Self::Target {
                &self.handles
            }
        }

        impl Drop for $name {
            fn drop(&mut self) {
                self.cleanup();
            }
        }
    };
}
