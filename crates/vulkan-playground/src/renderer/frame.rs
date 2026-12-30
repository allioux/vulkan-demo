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
        Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => {
            Ok(PresentAction::Recreate)
        }
        Err(error) => Err(error),
    }
}

/// CPU-side frame state shared by renderer implementations.
#[derive(Debug)]
pub(crate) struct FrameState {
    pub current_frame: u32,
    pub in_flight_frames: u32,
    pub is_suspended: bool,
    // True from image acquisition until presentation; stays true if a step in between fails.
    frame_incomplete: bool,
    pub window_size: PhysicalSize<u32>,
}

impl FrameState {
    pub fn new(window_size: PhysicalSize<u32>, in_flight_frames: u32) -> Self {
        Self {
            current_frame: 0,
            in_flight_frames,
            is_suspended: false,
            frame_incomplete: false,
            window_size,
        }
    }

    pub fn frame_index(&self) -> Option<usize> {
        (!self.is_suspended).then_some(self.current_frame as usize)
    }

    /// Rejects further use after a frame failed between acquisition and presentation.
    ///
    /// Such a frame can leave its semaphore signaled and its image acquired, so neither
    /// drawing again nor recreating the swapchain is safe.
    pub fn ensure_usable(&self) -> Result<()> {
        if self.frame_incomplete {
            Err(RenderError::RendererFailed)
        } else {
            Ok(())
        }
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

    pub fn advance(&mut self) {
        self.current_frame = (self.current_frame + 1) % self.in_flight_frames;
    }

    pub fn finish_recreation(&mut self, result: &Result<FrameStatus>) {
        // Every result other than a successful recreation leaves rendering suspended.
        // This includes retryable and fatal errors, matching the previous state machine.
        self.is_suspended = !matches!(result, Ok(FrameStatus::Recreated));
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

pub(crate) fn recreation_outcome(result: Result<FrameStatus>) -> Result<FrameStatus> {
    match result {
        Ok(status) => Ok(status),
        Err(error) if is_fatal_recreation_error(&error) => Err(error),
        Err(error) => Err(RenderError::RecreatePending(Box::new(error))),
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use ash::vk;

    use super::{
        FrameState, FrameStatus, PresentAction, complete_recreation, create_handles,
        is_fatal_recreation_error, present_action, recreation_outcome,
    };
    use crate::error::{RenderError, Result, VulkanError};
    use winit::dpi::PhysicalSize;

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
    fn recreation_outcome_maps_success_and_suspension() {
        for (input, expected_suspended) in [
            (FrameStatus::Recreated, false),
            (FrameStatus::Suspended, true),
        ] {
            let result = recreation_outcome(Ok(input));
            assert!(matches!(&result, Ok(status) if *status == input));

            let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
            frame.finish_recreation(&result);
            assert_eq!(frame.is_suspended, expected_suspended);
        }
    }

    #[test]
    fn completed_frame_keeps_the_renderer_usable() {
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
        assert!(frame.ensure_usable().is_ok());

        frame.begin_frame();
        frame.complete_frame();
        assert!(frame.ensure_usable().is_ok());
    }

    #[test]
    fn presented_frame_completion_clears_poison_and_advances() {
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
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
            present_action(false, Err(vk::Result::SUBOPTIMAL_KHR)),
            Ok(PresentAction::Recreate)
        );
        assert_eq!(
            present_action(false, Err(vk::Result::ERROR_UNKNOWN)),
            Err(vk::Result::ERROR_UNKNOWN)
        );
    }

    #[test]
    fn pre_acquisition_recreation_failure_does_not_poison() {
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
        let result = Err(vulkan_error(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY));
        frame.finish_recreation(&result);

        assert!(frame.is_suspended);
        assert!(frame.ensure_usable().is_ok());
        assert_eq!(frame.current_frame, 0);
    }

    #[test]
    fn successful_recreation_completes_without_advancing() {
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
        frame.begin_frame();
        frame.complete_frame();
        frame.finish_recreation(&Ok(FrameStatus::Recreated));

        assert!(!frame.is_suspended);
        assert!(frame.ensure_usable().is_ok());
        assert_eq!(frame.current_frame, 0);
    }

    #[test]
    fn failed_frame_stays_failed_after_recreation() {
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
        frame.begin_frame();
        frame.finish_recreation(&Ok(FrameStatus::Recreated));

        assert!(!frame.is_suspended);
        assert!(matches!(
            frame.ensure_usable(),
            Err(RenderError::RendererFailed)
        ));
    }

    #[test]
    fn recreation_outcome_wraps_retryable_errors() {
        let result = recreation_outcome(Err(vulkan_error(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY)));
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
        frame.finish_recreation(&result);
        assert!(frame.is_suspended);

        let error = expect_error(result);
        let RenderError::RecreatePending(pending) = &error else {
            panic!("expected a retryable recreation error");
        };
        expect_vk_error(pending, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
    }

    #[test]
    fn recreation_outcome_preserves_fatal_errors() {
        let result = recreation_outcome(Err(vulkan_error(vk::Result::ERROR_DEVICE_LOST)));
        let mut frame = FrameState::new(PhysicalSize::new(800, 600), 2);
        frame.finish_recreation(&result);
        assert!(frame.is_suspended);

        let error = expect_error(result);
        assert!(!matches!(&error, RenderError::RecreatePending(_)));
        expect_vk_error(&error, vk::Result::ERROR_DEVICE_LOST);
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
