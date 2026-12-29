use std::sync::Arc;

use ash::{vk, VkResult};

use super::owners::{CommandPool, Device};

pub trait CommandOps {
    type Handle: Copy;

    fn end(&mut self, handle: Self::Handle) -> VkResult<()>;
    fn submit(&mut self, handle: Self::Handle) -> VkResult<()>;
    fn wait_idle(&mut self) -> VkResult<()>;
    fn free(&mut self, handle: Self::Handle);
}

pub struct AshCommandOps {
    device: Arc<Device>,
    queue: vk::Queue,
    command_pool: Arc<CommandPool>,
}

impl CommandOps for AshCommandOps {
    type Handle = vk::CommandBuffer;

    fn end(&mut self, handle: Self::Handle) -> VkResult<()> {
        unsafe { self.device.end_command_buffer(handle) }
    }

    fn submit(&mut self, handle: Self::Handle) -> VkResult<()> {
        unsafe {
            let command_buffer_info = vk::CommandBufferSubmitInfo::default().command_buffer(handle);
            let submit_info = vk::SubmitInfo2::default()
                .command_buffer_infos(std::slice::from_ref(&command_buffer_info));
            self.device
                .queue_submit2(self.queue, &[submit_info], vk::Fence::null())
        }
    }

    fn wait_idle(&mut self) -> VkResult<()> {
        unsafe { self.device.queue_wait_idle(self.queue) }
    }

    fn free(&mut self, handle: Self::Handle) {
        unsafe {
            self.device
                .free_command_buffers(self.command_pool.handle(), std::slice::from_ref(&handle));
        }
    }
}

/// Owns a single-time command buffer until it is safe to free it.
pub struct CommandBufferGuard<O: CommandOps> {
    ops: O,
    command_buffer: O::Handle,
    submitted: bool,
}

pub type SingleTimeCommandBuffer = CommandBufferGuard<AshCommandOps>;

impl CommandBufferGuard<AshCommandOps> {
    pub fn from_vulkan(
        device: Arc<Device>,
        queue: vk::Queue,
        command_pool: Arc<CommandPool>,
        command_buffer: vk::CommandBuffer,
    ) -> Self {
        Self::new(
            AshCommandOps {
                device,
                queue,
                command_pool,
            },
            command_buffer,
        )
    }
}

impl<O: CommandOps> CommandBufferGuard<O> {
    fn new(ops: O, command_buffer: O::Handle) -> Self {
        Self {
            ops,
            command_buffer,
            submitted: false,
        }
    }

    pub fn handle(&self) -> O::Handle {
        self.command_buffer
    }

    pub fn submit_and_wait(mut self) -> VkResult<()> {
        self.ops.end(self.command_buffer)?;
        self.ops.submit(self.command_buffer)?;
        self.submitted = true;

        let wait_result = self.ops.wait_idle();
        if wait_allows_cleanup(&wait_result) {
            self.submitted = false;
        }
        wait_result
    }
}

impl<O: CommandOps> Drop for CommandBufferGuard<O> {
    fn drop(&mut self) {
        if self.submitted {
            let wait_result = self.ops.wait_idle();
            if !wait_allows_cleanup(&wait_result) {
                // Freeing a pending command buffer is invalid, but returning would
                // unwind and destroy the resources it references. Vulkan specifies
                // only success and DEVICE_LOST for this wait, so stop on any other
                // result instead of risking either kind of invalid destruction.
                std::process::abort();
            }
        }

        self.ops.free(self.command_buffer);
    }
}

// The Vulkan specification defines DEVICE_LOST as equivalent to success when
// determining pending command-buffer state and whether resources are in use.
pub(crate) fn wait_allows_cleanup(result: &VkResult<()>) -> bool {
    matches!(result, Ok(()) | Err(vk::Result::ERROR_DEVICE_LOST))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use ash::vk;
    use ash::VkResult;

    use super::{CommandBufferGuard, CommandOps};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Event {
        End,
        Submit,
        Wait,
        Free,
        Resource,
    }

    struct MockState {
        events: Vec<Event>,
        end_result: VkResult<()>,
        submit_result: VkResult<()>,
        wait_results: VecDeque<VkResult<()>>,
    }

    impl Default for MockState {
        fn default() -> Self {
            Self {
                events: Vec::new(),
                end_result: Ok(()),
                submit_result: Ok(()),
                wait_results: VecDeque::new(),
            }
        }
    }

    struct MockOps(Rc<RefCell<MockState>>);

    impl CommandOps for MockOps {
        type Handle = u32;

        fn end(&mut self, _handle: Self::Handle) -> VkResult<()> {
            let mut state = self.0.borrow_mut();
            state.events.push(Event::End);
            state.end_result
        }

        fn submit(&mut self, _handle: Self::Handle) -> VkResult<()> {
            let mut state = self.0.borrow_mut();
            state.events.push(Event::Submit);
            state.submit_result
        }

        fn wait_idle(&mut self) -> VkResult<()> {
            let mut state = self.0.borrow_mut();
            state.events.push(Event::Wait);
            state.wait_results.pop_front().unwrap_or(Ok(()))
        }

        fn free(&mut self, _handle: Self::Handle) {
            self.0.borrow_mut().events.push(Event::Free);
        }
    }

    struct DropSpy(Rc<RefCell<MockState>>);

    impl Drop for DropSpy {
        fn drop(&mut self) {
            self.0.borrow_mut().events.push(Event::Resource);
        }
    }

    fn state() -> Rc<RefCell<MockState>> {
        Rc::new(RefCell::new(MockState::default()))
    }

    fn guard(state: &Rc<RefCell<MockState>>) -> CommandBufferGuard<MockOps> {
        CommandBufferGuard::new(MockOps(Rc::clone(state)), 7)
    }

    fn events(state: &Rc<RefCell<MockState>>) -> Vec<Event> {
        state.borrow().events.clone()
    }

    #[test]
    fn unsubmitted_guard_frees_exactly_once() {
        let state = state();
        drop(guard(&state));
        assert_eq!(events(&state), vec![Event::Free]);
    }

    #[test]
    fn end_failure_frees_before_resource_drop() {
        let state = state();
        state.borrow_mut().end_result = Err(vk::Result::ERROR_INITIALIZATION_FAILED);
        let resource = DropSpy(Rc::clone(&state));

        let result = guard(&state).submit_and_wait();
        drop(resource);

        assert_eq!(result, Err(vk::Result::ERROR_INITIALIZATION_FAILED));
        assert_eq!(
            events(&state),
            vec![Event::End, Event::Free, Event::Resource]
        );
    }

    #[test]
    fn submit_failure_frees_without_waiting() {
        let state = state();
        state.borrow_mut().submit_result = Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY);

        let result = guard(&state).submit_and_wait();

        assert_eq!(result, Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY));
        assert_eq!(events(&state), vec![Event::End, Event::Submit, Event::Free]);
    }

    #[test]
    fn success_waits_and_frees_before_resource_drop() {
        let state = state();
        let resource = DropSpy(Rc::clone(&state));

        let result = guard(&state).submit_and_wait();
        drop(resource);

        assert_eq!(result, Ok(()));
        assert_eq!(
            events(&state),
            vec![
                Event::End,
                Event::Submit,
                Event::Wait,
                Event::Free,
                Event::Resource,
            ]
        );
    }

    #[test]
    fn device_lost_wait_returns_error_but_still_frees_once() {
        let state = state();
        state.borrow_mut().wait_results = VecDeque::from([Err(vk::Result::ERROR_DEVICE_LOST)]);

        let result = guard(&state).submit_and_wait();

        assert_eq!(result, Err(vk::Result::ERROR_DEVICE_LOST));
        assert_eq!(
            events(&state),
            vec![Event::End, Event::Submit, Event::Wait, Event::Free]
        );
    }

    #[test]
    fn unresolved_wait_is_retried_before_freeing() {
        let state = state();
        state.borrow_mut().wait_results =
            VecDeque::from([Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY), Ok(())]);

        let result = guard(&state).submit_and_wait();

        assert_eq!(result, Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY));
        assert_eq!(
            events(&state),
            vec![
                Event::End,
                Event::Submit,
                Event::Wait,
                Event::Wait,
                Event::Free,
            ]
        );
    }

    #[test]
    fn persistently_unresolved_wait_aborts_before_freeing() {
        const CHILD_ENV: &str = "VULKAN_PLAYGROUND_TEST_UNRESOLVED_WAIT";
        const TEST_NAME: &str =
            "base::commands::tests::persistently_unresolved_wait_aborts_before_freeing";

        if std::env::var_os(CHILD_ENV).is_some() {
            let state = state();
            state.borrow_mut().wait_results = VecDeque::from([
                Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY),
                Err(vk::Result::ERROR_OUT_OF_HOST_MEMORY),
            ]);

            let result = guard(&state).submit_and_wait();
            panic!("unresolved wait returned without aborting: {result:?}");
        }

        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture", TEST_NAME])
            .env(CHILD_ENV, "1")
            .output()
            .unwrap();

        assert!(!output.status.success());
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;

            assert!(
                output.status.signal().is_some(),
                "child did not abort: status={:?}\nstdout={}\nstderr={}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}
