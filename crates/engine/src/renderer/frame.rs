use ash::vk;
use winit::dpi::PhysicalSize;

use crate::error::{RenderError, Result, VulkanError};

/// The result of a frame or resize operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameStatus {
    /// A frame was recorded, submitted, and presented.
    Presented,
    /// No frame was presented because rendering is suspended.
    Suspended,
    /// The swapchain was recreated; the next draw can use the new generation.
    Recreated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PresentAction {
    Presented,
    Recreate,
}

/// Classifies presentation without changing frame state or calling Vulkan.
pub(crate) fn present_action(
    acquire_suboptimal: bool,
    result: std::result::Result<bool, vk::Result>,
) -> std::result::Result<PresentAction, vk::Result> {
    match result {
        Ok(present_suboptimal) => {
            if acquire_suboptimal || present_suboptimal {
                Ok(PresentAction::Recreate)
            } else {
                Ok(PresentAction::Presented)
            }
        }
        Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(PresentAction::Recreate),
        Err(error) => Err(error),
    }
}

#[derive(Debug)]
enum Lifecycle {
    Running,
    Suspended,
    RetryPending(RenderError),
    Failed,
}

/// CPU-side frame state shared by renderer implementations.
#[derive(Debug)]
pub(crate) struct FrameState {
    pub current_frame: u32,
    pub in_flight_frames: u32,
    lifecycle: Lifecycle,
    // True from image acquisition until presentation; stays true if a step in between fails.
    frame_incomplete: bool,
    pub window_size: PhysicalSize<u32>,
}

impl FrameState {
    pub fn new(window_size: PhysicalSize<u32>, in_flight_frames: u32) -> Self {
        Self {
            current_frame: 0,
            in_flight_frames,
            lifecycle: Lifecycle::Running,
            frame_incomplete: false,
            window_size,
        }
    }

    #[cfg(test)]
    pub fn frame_index(&self) -> Option<usize> {
        matches!(self.lifecycle, Lifecycle::Running).then_some(self.current_frame as usize)
    }

    pub fn is_suspended(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Suspended)
    }

    #[cfg(test)]
    pub fn retry_pending(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::RetryPending(_))
    }

    pub fn retry_pending_error(&self) -> Option<RenderError> {
        match &self.lifecycle {
            Lifecycle::RetryPending(error) => {
                Some(RenderError::RecreatePending(Box::new(error.clone())))
            }
            _ => None,
        }
    }

    /// CPU-side work remains available while suspended or waiting for a retry.
    pub fn ensure_usable(&self) -> Result<()> {
        if matches!(self.lifecycle, Lifecycle::Failed) || self.frame_incomplete {
            Err(RenderError::RendererFailed)
        } else {
            Ok(())
        }
    }

    pub fn finish_operation<T>(&mut self, result: Result<T>) -> Result<T> {
        if let Err(error) = &result
            && (self.frame_incomplete || error.is_fatal_recreation())
        {
            self.fail();
        }
        result
    }

    pub fn begin_frame(&mut self) {
        self.frame_incomplete = true;
    }

    pub fn complete_frame(&mut self) {
        self.frame_incomplete = false;
    }

    pub fn complete_presented(&mut self) {
        self.complete_frame();
        self.advance();
    }

    fn advance(&mut self) {
        self.current_frame = (self.current_frame + 1) % self.in_flight_frames;
    }

    pub fn suspend(&mut self) {
        self.lifecycle = Lifecycle::Suspended;
    }

    pub fn fail(&mut self) {
        self.lifecycle = Lifecycle::Failed;
    }

    pub fn finish_recreation(&mut self, result: Result<FrameStatus>) -> Result<FrameStatus> {
        if matches!(self.lifecycle, Lifecycle::Failed) {
            return Err(RenderError::RendererFailed);
        }
        if self.frame_incomplete {
            self.fail();
            return match result {
                Ok(_) => Err(RenderError::RendererFailed),
                Err(error) => Err(error),
            };
        }

        match result {
            Ok(FrameStatus::Recreated) => {
                self.lifecycle = Lifecycle::Running;
                Ok(FrameStatus::Recreated)
            }
            Ok(FrameStatus::Suspended) => {
                self.suspend();
                Ok(FrameStatus::Suspended)
            }
            Ok(status) => Ok(status),
            Err(error) if error.is_fatal_recreation() => {
                self.fail();
                Err(error)
            }
            Err(error) => {
                self.lifecycle = Lifecycle::RetryPending(error.clone());
                Err(RenderError::RecreatePending(Box::new(error)))
            }
        }
    }
}

pub(crate) fn is_fatal_recreation_error(error: &RenderError) -> bool {
    error.is_fatal_recreation()
}

pub(crate) fn complete_recreation(
    result: Result<FrameStatus>,
    invalidate: impl FnOnce() -> std::result::Result<(), vk::Result>,
) -> Result<FrameStatus> {
    match result {
        Ok(value) => Ok(value),
        Err(primary_error) => {
            // Do not leave a new swapchain generation paired with old semaphores.
            // The next nonzero resize performs a complete recreation.
            match invalidate() {
                Ok(()) => Err(primary_error),
                Err(cleanup_error) => Err(RenderError::FatalRecreation {
                    primary: Box::new(primary_error),
                    cleanup: VulkanError::new(cleanup_error),
                }),
            }
        }
    }
}

pub(crate) fn create_handles<T, L: Extend<T>, E>(
    mut handles: L,
    count: usize,
    mut create: impl FnMut() -> std::result::Result<T, E>,
) -> std::result::Result<L, E> {
    for _ in 0..count {
        handles.extend([create()?]);
    }
    Ok(handles)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use ash::vk;
    use winit::dpi::PhysicalSize;

    use super::{
        FrameState, FrameStatus, PresentAction, complete_recreation, create_handles,
        is_fatal_recreation_error, present_action,
    };
    use crate::error::{RenderError, Result, VulkanError};

    fn frame() -> FrameState {
        FrameState::new(PhysicalSize::new(800, 600), 2)
    }

    fn vulkan_error(result: vk::Result) -> RenderError {
        RenderError::RecreateDeviceWaitIdle(VulkanError::new(result))
    }

    fn expect_error<T>(result: Result<T>) -> RenderError {
        match result {
            Ok(_) => panic!("operation unexpectedly succeeded"),
            Err(error) => error,
        }
    }

    fn expect_vk_error(error: &RenderError, expected: vk::Result) {
        assert_eq!(error.vulkan_result(), Some(expected));
    }

    fn expect_renderer_failed(error: &RenderError) {
        assert!(matches!(error, RenderError::RendererFailed));
    }

    fn expect_fatal_errors(
        error: &RenderError,
        expected_primary: vk::Result,
        expected_cleanup: vk::Result,
    ) {
        let RenderError::FatalRecreation { primary, cleanup } = error else {
            panic!("expected a fatal recreation error");
        };
        expect_vk_error(primary, expected_primary);
        assert_eq!(cleanup.result(), expected_cleanup);
    }

    #[derive(Debug, PartialEq, Eq)]
    enum HandleEvent {
        Create(u32),
        Destroy(u32),
    }

    struct MockHandle {
        id: u32,
        events: Rc<RefCell<Vec<HandleEvent>>>,
    }

    impl Drop for MockHandle {
        fn drop(&mut self) {
            self.events.borrow_mut().push(HandleEvent::Destroy(self.id));
        }
    }

    #[test]
    fn successful_and_suspended_recreation_skip_invalidation() {
        for expected in [FrameStatus::Recreated, FrameStatus::Suspended] {
            let mut invalidate_calls = 0;
            let result = complete_recreation(Ok(expected), || {
                invalidate_calls += 1;
                Ok(())
            });

            assert!(matches!(result, Ok(value) if value == expected));
            assert_eq!(invalidate_calls, 0);
        }
    }

    #[test]
    fn allocation_failure_is_preserved_when_invalidation_succeeds() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(
            Err(vulkan_error(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            || {
                invalidate_calls += 1;
                Ok(())
            },
        );

        let error = expect_error(result);
        expect_vk_error(&error, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert!(!is_fatal_recreation_error(&error));
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn device_loss_during_invalidation_takes_precedence() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(
            Err(vulkan_error(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            || {
                invalidate_calls += 1;
                Err(vk::Result::ERROR_DEVICE_LOST)
            },
        );

        let error = expect_error(result);
        expect_fatal_errors(
            &error,
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            vk::Result::ERROR_DEVICE_LOST,
        );
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn unknown_invalidation_error_takes_precedence() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(
            Err(vulkan_error(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)),
            || {
                invalidate_calls += 1;
                Err(vk::Result::ERROR_UNKNOWN)
            },
        );

        let error = expect_error(result);
        expect_fatal_errors(
            &error,
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY,
            vk::Result::ERROR_UNKNOWN,
        );
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn original_device_loss_is_preserved_when_invalidation_succeeds() {
        let mut invalidate_calls = 0;
        let result = complete_recreation(Err(vulkan_error(vk::Result::ERROR_DEVICE_LOST)), || {
            invalidate_calls += 1;
            Ok(())
        });

        let error = expect_error(result);
        expect_vk_error(&error, vk::Result::ERROR_DEVICE_LOST);
        assert_eq!(invalidate_calls, 1);
    }

    #[test]
    fn semaphore_creation_failure_destroys_prior_handles() {
        let events = Rc::new(RefCell::new(Vec::new()));
        let create_events = Rc::clone(&events);
        let handle_events = Rc::clone(&events);
        let mut next_id = 0_u32;

        let result = create_handles(Vec::new(), 3, move || {
            next_id += 1;
            let id = next_id;
            create_events.borrow_mut().push(HandleEvent::Create(id));
            if id == 2 {
                Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)
            } else {
                Ok(MockHandle {
                    id,
                    events: Rc::clone(&handle_events),
                })
            }
        });

        let Err(error) = result else {
            panic!("semaphore creation unexpectedly succeeded");
        };
        assert_eq!(error, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert_eq!(
            *events.borrow(),
            vec![
                HandleEvent::Create(1),
                HandleEvent::Create(2),
                HandleEvent::Destroy(1),
            ]
        );
    }

    #[test]
    fn present_action_preserves_present_recreate_and_error_policy() {
        assert_eq!(
            present_action(false, Ok(false)),
            Ok(PresentAction::Presented)
        );
        assert_eq!(present_action(true, Ok(false)), Ok(PresentAction::Recreate));
        assert_eq!(present_action(false, Ok(true)), Ok(PresentAction::Recreate));
        assert_eq!(
            present_action(false, Err(vk::Result::ERROR_OUT_OF_DATE_KHR)),
            Ok(PresentAction::Recreate)
        );
        assert_eq!(
            present_action(false, Err(vk::Result::ERROR_UNKNOWN)),
            Err(vk::Result::ERROR_UNKNOWN)
        );
    }

    #[test]
    fn completed_frame_keeps_the_renderer_usable() {
        let mut frame = frame();
        assert!(frame.ensure_usable().is_ok());

        frame.begin_frame();
        frame.complete_frame();
        assert!(frame.ensure_usable().is_ok());
    }

    #[test]
    fn presented_frame_completion_clears_poison_and_advances() {
        let mut frame = frame();
        frame.begin_frame();
        frame.complete_presented();
        assert!(frame.ensure_usable().is_ok());
        assert_eq!(frame.current_frame, 1);

        frame.begin_frame();
        frame.complete_presented();
        assert!(frame.ensure_usable().is_ok());
        assert_eq!(frame.current_frame, 0);
    }

    #[test]
    fn zero_extent_is_suspended_not_retry_pending() {
        let mut frame = frame();
        assert_eq!(
            frame
                .finish_recreation(Ok(FrameStatus::Suspended))
                .expect("suspension should succeed"),
            FrameStatus::Suspended
        );

        assert!(frame.is_suspended());
        assert!(!frame.retry_pending());
        assert!(frame.frame_index().is_none());
        assert!(frame.ensure_usable().is_ok());

        assert_eq!(
            frame
                .finish_recreation(Ok(FrameStatus::Recreated))
                .expect("recreation should succeed"),
            FrameStatus::Recreated
        );
        assert!(!frame.is_suspended());
        assert_eq!(frame.frame_index(), Some(0));
    }

    #[test]
    fn retryable_recreation_preserves_source_and_can_recover() {
        let mut frame = frame();
        let error = expect_error(
            frame.finish_recreation(Err(vulkan_error(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY))),
        );

        let RenderError::RecreatePending(pending) = &error else {
            panic!("expected a retryable recreation error");
        };
        expect_vk_error(pending, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert!(error.is_retry_pending());
        assert!(frame.retry_pending());
        assert!(frame.frame_index().is_none());
        assert!(frame.ensure_usable().is_ok());

        let early_error = frame.retry_pending_error().expect("pending error");
        expect_vk_error(&early_error, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert_eq!(
            frame
                .finish_recreation(Ok(FrameStatus::Recreated))
                .expect("recreation should succeed"),
            FrameStatus::Recreated
        );
        assert!(!frame.retry_pending());
        assert_eq!(frame.frame_index(), Some(0));
    }

    #[test]
    fn zero_resize_cancels_a_pending_retry() {
        let mut frame = frame();
        let _ = expect_error(
            frame.finish_recreation(Err(vulkan_error(vk::Result::ERROR_OUT_OF_HOST_MEMORY))),
        );
        assert!(frame.retry_pending());

        frame.suspend();
        assert!(frame.is_suspended());
        assert!(!frame.retry_pending());
        assert!(frame.retry_pending_error().is_none());
        assert_eq!(
            frame
                .finish_recreation(Ok(FrameStatus::Recreated))
                .expect("recreation should succeed"),
            FrameStatus::Recreated
        );
    }

    #[test]
    fn fatal_latch_is_terminal() {
        let mut frame = frame();
        let error =
            expect_error(frame.finish_recreation(Err(vulkan_error(vk::Result::ERROR_DEVICE_LOST))));
        expect_vk_error(&error, vk::Result::ERROR_DEVICE_LOST);

        for _ in 0..2 {
            expect_renderer_failed(&expect_error(frame.ensure_usable()));
        }
        expect_renderer_failed(&expect_error(
            frame.finish_recreation(Ok(FrameStatus::Recreated)),
        ));
        assert!(!frame.retry_pending());
    }

    #[test]
    fn incomplete_frame_cannot_be_cleared_by_recreation() {
        let mut frame = frame();
        frame.begin_frame();
        expect_renderer_failed(&expect_error(
            frame.finish_recreation(Ok(FrameStatus::Recreated)),
        ));
        expect_renderer_failed(&expect_error(frame.ensure_usable()));
    }

    #[test]
    fn post_acquire_error_latches_the_renderer() {
        let mut frame = frame();
        frame.begin_frame();
        let error = expect_error(
            frame.finish_operation::<()>(Err(vulkan_error(vk::Result::ERROR_OUT_OF_HOST_MEMORY))),
        );
        expect_vk_error(&error, vk::Result::ERROR_OUT_OF_HOST_MEMORY);
        expect_renderer_failed(&expect_error(frame.ensure_usable()));
    }

    #[test]
    fn pre_acquire_nonfatal_operation_error_does_not_poison() {
        let mut frame = frame();
        let error = expect_error(
            frame.finish_operation::<()>(Err(vulkan_error(vk::Result::ERROR_OUT_OF_HOST_MEMORY))),
        );

        expect_vk_error(&error, vk::Result::ERROR_OUT_OF_HOST_MEMORY);
        assert!(!frame.retry_pending());
        assert!(frame.ensure_usable().is_ok());
        assert_eq!(frame.frame_index(), Some(0));
    }

    #[test]
    fn fatal_operation_error_latches_outside_recreation() {
        let mut frame = frame();
        let error = expect_error(
            frame.finish_operation::<()>(Err(vulkan_error(vk::Result::ERROR_DEVICE_LOST))),
        );
        expect_vk_error(&error, vk::Result::ERROR_DEVICE_LOST);
        expect_renderer_failed(&expect_error(frame.ensure_usable()));
    }

    #[test]
    fn fatal_classification_walks_error_sources() {
        let fatal =
            RenderError::RecreatePending(Box::new(vulkan_error(vk::Result::ERROR_DEVICE_LOST)));
        let retryable = RenderError::RecreatePending(Box::new(vulkan_error(
            vk::Result::ERROR_OUT_OF_HOST_MEMORY,
        )));

        assert!(is_fatal_recreation_error(&fatal));
        assert!(!is_fatal_recreation_error(&retryable));
    }

    #[test]
    fn device_and_surface_loss_are_fatal() {
        assert!(is_fatal_recreation_error(&vulkan_error(
            vk::Result::ERROR_DEVICE_LOST
        )));
        assert!(is_fatal_recreation_error(&vulkan_error(
            vk::Result::ERROR_SURFACE_LOST_KHR
        )));
    }

    #[test]
    fn other_recreation_errors_can_be_retried() {
        assert!(!is_fatal_recreation_error(&vulkan_error(
            vk::Result::ERROR_OUT_OF_HOST_MEMORY
        )));
    }
}
