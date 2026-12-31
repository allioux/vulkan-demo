use std::ffi::c_void;
use std::io::Write;
use std::sync::Arc;

use ash::{Entry, ext::debug_utils, vk};

use crate::backend::objects::Instance;
use crate::error::{RenderError, Result, VkResultExt};
use crate::validation::ValidationLog;

pub(crate) struct DebugUtilsMessenger {
    extension: debug_utils::Instance,
    handle: vk::DebugUtilsMessengerEXT,
    // The instance owns the callback log through instance destruction.
    _instance: Arc<Instance>,
}

impl DebugUtilsMessenger {
    pub(crate) fn new(entry: &Entry, instance: &Arc<Instance>) -> Result<Self> {
        let extension = debug_utils::Instance::load(entry, instance);
        let log = instance.validation_log();
        let handle = unsafe {
            extension
                .create_debug_utils_messenger(&create_info(&log), None)
                .map_vk(RenderError::CreateDebugUtilsMessenger)?
        };

        Ok(Self {
            extension,
            handle,
            _instance: Arc::clone(instance),
        })
    }
}

impl Drop for DebugUtilsMessenger {
    fn drop(&mut self) {
        unsafe {
            self.extension
                .destroy_debug_utils_messenger(self.handle, None);
        }
    }
}

pub(crate) fn create_info(log: &ValidationLog) -> vk::DebugUtilsMessengerCreateInfoEXT<'static> {
    vk::DebugUtilsMessengerCreateInfoEXT::default()
        .message_severity(
            vk::DebugUtilsMessageSeverityFlagsEXT::WARNING
                | vk::DebugUtilsMessageSeverityFlagsEXT::ERROR,
        )
        .message_type(
            vk::DebugUtilsMessageTypeFlagsEXT::GENERAL
                | vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION
                | vk::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE,
        )
        .pfn_user_callback(Some(validation_callback))
        .user_data(log.callback_user_data())
}

unsafe extern "system" fn validation_callback(
    message_severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    message_types: vk::DebugUtilsMessageTypeFlagsEXT,
    callback_data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    user_data: *mut c_void,
) -> vk::Bool32 {
    let message = if callback_data.is_null() {
        "Vulkan debug callback received null callback data".to_owned()
    } else {
        // SAFETY: Vulkan supplies valid callback data for the duration of the call.
        let callback_data = unsafe { &*callback_data };
        // SAFETY: the message pointer is valid for the duration of the callback.
        unsafe { callback_data.message_as_c_str() }.map_or_else(
            || "Vulkan debug callback contained no message".to_owned(),
            |message| message.to_string_lossy().into_owned(),
        )
    };

    let is_error = message_severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR);
    // The loader reports problems with the host's Vulkan setup, such as a stale
    // layer registration, as GENERAL errors. They are not API misuse.
    let is_general_only = message_types == vk::DebugUtilsMessageTypeFlagsEXT::GENERAL;
    if is_error && !is_general_only {
        // SAFETY: create_info supplies a live log pointer for every callback.
        unsafe { ValidationLog::record_error_user_data(user_data, message.clone()) };
    }

    if is_error || message_severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::WARNING) {
        let severity = if is_error { "error" } else { "warning" };
        let source = if is_general_only {
            "general"
        } else {
            "validation"
        };
        // Do not panic across the FFI boundary if stderr is unavailable.
        let _ = writeln!(
            std::io::stderr().lock(),
            "Vulkan {source} {severity}: {message}"
        );
    }

    vk::FALSE
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;

    use ash::vk;

    use super::validation_callback;
    use crate::error::RenderError;
    use crate::validation::ValidationLog;

    #[test]
    fn warning_is_not_an_automation_failure() {
        let log = ValidationLog::default();
        let message = CString::new("warning message").expect("no null byte");
        let data = vk::DebugUtilsMessengerCallbackDataEXT::default().message(&message);

        let result = unsafe {
            validation_callback(
                vk::DebugUtilsMessageSeverityFlagsEXT::WARNING,
                vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION,
                &data,
                log.callback_user_data(),
            )
        };

        assert_eq!(result, vk::FALSE);
        assert!(log.check().is_ok());
    }

    #[test]
    fn general_error_is_not_an_automation_failure() {
        let log = ValidationLog::default();
        let message = CString::new("loader message").expect("no null byte");
        let data = vk::DebugUtilsMessengerCallbackDataEXT::default().message(&message);

        let result = unsafe {
            validation_callback(
                vk::DebugUtilsMessageSeverityFlagsEXT::ERROR,
                vk::DebugUtilsMessageTypeFlagsEXT::GENERAL,
                &data,
                log.callback_user_data(),
            )
        };

        assert_eq!(result, vk::FALSE);
        assert!(log.check().is_ok());
    }

    #[test]
    fn error_copies_the_message_before_callback_data_expires() {
        let log = ValidationLog::default();
        let message = CString::new("error message").expect("no null byte");
        let result = {
            let data = vk::DebugUtilsMessengerCallbackDataEXT::default().message(&message);
            unsafe {
                validation_callback(
                    vk::DebugUtilsMessageSeverityFlagsEXT::ERROR,
                    vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION,
                    &data,
                    log.callback_user_data(),
                )
            }
        };
        drop(message);

        assert_eq!(result, vk::FALSE);
        let Err(RenderError::ValidationFailed(message)) = log.check() else {
            panic!("expected a captured validation error");
        };
        assert_eq!(message, "error message");
    }
}
