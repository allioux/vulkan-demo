use std::ffi::c_void;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::error::RenderError;

/// Owns error messages reported through Vulkan's debug-utils callback.
///
/// Clones refer to the same log. Validation warnings are printed by the backend
/// but are not treated as automation failures.
#[derive(Clone, Default)]
pub struct ValidationLog {
    inner: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    errors: Vec<String>,
}

fn lock_state(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ValidationLog {
    /// Returns all captured error messages as one rendering error.
    pub fn check(&self) -> std::result::Result<(), RenderError> {
        let state = lock_state(&self.inner);
        if state.errors.is_empty() {
            Ok(())
        } else {
            Err(RenderError::ValidationFailed(state.errors.join("\n")))
        }
    }

    pub(crate) fn callback_user_data(&self) -> *mut c_void {
        // The allocation remains stable while any clone of the log is alive.
        Arc::as_ptr(&self.inner).cast_mut().cast()
    }

    /// Records a message using the pointer supplied to the Vulkan callback.
    ///
    /// # Safety
    ///
    /// `user_data` must come from [`Self::callback_user_data`] on a live log,
    /// and the callback must not retain the pointer beyond that lifetime.
    pub(crate) unsafe fn record_error_user_data(user_data: *mut c_void, message: String) {
        if user_data.is_null() {
            return;
        }

        // SAFETY: the caller guarantees a live pointer from callback_user_data.
        let state = unsafe { &*user_data.cast::<Mutex<State>>() };
        lock_state(state).errors.push(message);
    }

    #[cfg(test)]
    fn record_error(&self, message: String) {
        lock_state(&self.inner).errors.push(message);
    }
}

#[cfg(test)]
mod tests {
    use super::ValidationLog;
    use crate::error::RenderError;

    #[test]
    fn empty_log_passes() {
        assert!(ValidationLog::default().check().is_ok());
    }

    #[test]
    fn clones_observe_the_same_owned_errors() {
        let log = ValidationLog::default();
        let clone = log.clone();
        let user_data = log.callback_user_data();

        // SAFETY: the log and its clone remain alive for this call.
        unsafe {
            ValidationLog::record_error_user_data(user_data, "first error".to_owned());
        }
        log.record_error("second error".to_owned());

        let Err(RenderError::ValidationFailed(message)) = clone.check() else {
            panic!("expected captured validation errors");
        };
        assert_eq!(message, "first error\nsecond error");
    }

    #[test]
    fn concurrent_records_are_not_lost() {
        let log = ValidationLog::default();
        std::thread::scope(|scope| {
            for index in 0..8 {
                let log = log.clone();
                scope.spawn(move || log.record_error(format!("error {index}")));
            }
        });

        let Err(RenderError::ValidationFailed(message)) = log.check() else {
            panic!("expected captured validation errors");
        };
        assert_eq!(message.lines().count(), 8);
        for index in 0..8 {
            assert!(message.contains(&format!("error {index}")));
        }
    }
}
