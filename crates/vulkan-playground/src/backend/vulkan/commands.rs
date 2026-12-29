use std::sync::Arc;

use ash::{VkResult, vk};

use super::objects::{CommandPool, Device};

pub trait CommandOps {
    type Handle: Copy;

    fn allocate(&mut self) -> VkResult<Self::Handle>;
    fn begin(&mut self, handle: Self::Handle) -> VkResult<()>;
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

    fn allocate(&mut self) -> VkResult<Self::Handle> {
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_pool(self.command_pool.handle())
            .command_buffer_count(1);

        unsafe {
            self.device
                .allocate_command_buffers(&alloc_info)?
                .into_iter()
                .next()
                .ok_or(vk::Result::ERROR_INITIALIZATION_FAILED)
        }
    }

    fn begin(&mut self, handle: Self::Handle) -> VkResult<()> {
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { self.device.begin_command_buffer(handle, &begin_info) }
    }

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
    pub fn allocate_and_begin(
        device: Arc<Device>,
        queue: vk::Queue,
        command_pool: Arc<CommandPool>,
    ) -> VkResult<Self> {
        Self::from_ops(AshCommandOps {
            device,
            queue,
            command_pool,
        })
    }
}

impl<O: CommandOps> CommandBufferGuard<O> {
    fn from_ops(mut ops: O) -> VkResult<Self> {
        let command_buffer = ops.allocate()?;
        let mut guard = Self::new(ops, command_buffer);
        guard.ops.begin(command_buffer)?;
        Ok(guard)
    }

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
                // unwind and destroy the resources it references. Other wait results
                // do not establish that the queue is idle, so fail fast rather than
                // risk invalid destruction.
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

    use ash::VkResult;
    use ash::vk;

    use super::{CommandBufferGuard, CommandOps};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Event {
        Allocate,
        Begin,
        End,
        Submit,
        Wait,
        Free,
        Resource,
    }

    struct MockState {
        events: Vec<Event>,
        allocate_result: VkResult<u32>,
        begin_result: VkResult<()>,
        end_result: VkResult<()>,
        submit_result: VkResult<()>,
        wait_results: VecDeque<VkResult<()>>,
    }

    impl Default for MockState {
        fn default() -> Self {
            Self {
                events: Vec::new(),
                allocate_result: Ok(7),
                begin_result: Ok(()),
                end_result: Ok(()),
                submit_result: Ok(()),
                wait_results: VecDeque::new(),
            }
        }
    }

    struct MockOps(Rc<RefCell<MockState>>);

    impl CommandOps for MockOps {
        type Handle = u32;

        fn allocate(&mut self) -> VkResult<Self::Handle> {
            let mut state = self.0.borrow_mut();
            state.events.push(Event::Allocate);
            state.allocate_result
        }

        fn begin(&mut self, _handle: Self::Handle) -> VkResult<()> {
            let mut state = self.0.borrow_mut();
            state.events.push(Event::Begin);
            state.begin_result
        }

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

    fn allocate_and_begin(state: &Rc<RefCell<MockState>>) -> VkResult<CommandBufferGuard<MockOps>> {
        CommandBufferGuard::from_ops(MockOps(Rc::clone(state)))
    }

    fn assert_error<T>(result: VkResult<T>, expected: vk::Result) {
        match result {
            Ok(_) => panic!("operation unexpectedly succeeded"),
            Err(error) => assert_eq!(error, expected),
        }
    }

    fn events(state: &Rc<RefCell<MockState>>) -> Vec<Event> {
        state.borrow().events.clone()
    }

    #[test]
    fn allocation_failure_returns_without_freeing_a_handle() {
        let state = state();
        state.borrow_mut().allocate_result = Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);

        let result = allocate_and_begin(&state);

        assert_error(result, vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        assert_eq!(events(&state), vec![Event::Allocate]);
    }

    #[test]
    fn begin_failure_frees_before_resource_drop() {
        let state = state();
        state.borrow_mut().begin_result = Err(vk::Result::ERROR_INITIALIZATION_FAILED);
        let resource = DropSpy(Rc::clone(&state));

        let result = allocate_and_begin(&state);
        drop(resource);

        assert_error(result, vk::Result::ERROR_INITIALIZATION_FAILED);
        assert_eq!(
            events(&state),
            vec![Event::Allocate, Event::Begin, Event::Free, Event::Resource]
        );
    }

    #[test]
    fn successful_allocation_and_begin_free_exactly_once() {
        let state = state();

        let guard = allocate_and_begin(&state).unwrap();
        assert_eq!(guard.handle(), 7);
        drop(guard);

        assert_eq!(
            events(&state),
            vec![Event::Allocate, Event::Begin, Event::Free]
        );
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
        state.borrow_mut().wait_results = VecDeque::from([Err(vk::Result::ERROR_UNKNOWN), Ok(())]);

        let result = guard(&state).submit_and_wait();

        assert_eq!(result, Err(vk::Result::ERROR_UNKNOWN));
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
            "backend::vulkan::commands::tests::persistently_unresolved_wait_aborts_before_freeing";

        if std::env::var_os(CHILD_ENV).is_some() {
            let state = state();
            state.borrow_mut().wait_results = VecDeque::from([
                Err(vk::Result::ERROR_UNKNOWN),
                Err(vk::Result::ERROR_UNKNOWN),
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
