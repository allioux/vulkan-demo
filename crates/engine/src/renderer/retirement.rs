use std::{any::Any, rc::Rc};

/// Reclaims completed slots without releasing values when any status or reset fails.
///
/// Command-buffer resets can already have happened when a later reset fails, but all
/// retirement queues remain untouched until every required reset has succeeded.
pub(crate) fn reclaim_completed_slots<E>(
    slot_count: usize,
    mut fence_status: impl FnMut(usize) -> Result<bool, E>,
    mut reset_command_buffer: impl FnMut(usize) -> Result<(), E>,
    mut reclaim_slot: impl FnMut(usize),
) -> Result<(), E> {
    let mut completed = Vec::new();
    for frame_index in 0..slot_count {
        if fence_status(frame_index)? {
            completed.push(frame_index);
        }
    }
    for &frame_index in &completed {
        reset_command_buffer(frame_index)?;
    }
    for frame_index in completed {
        reclaim_slot(frame_index);
    }
    Ok(())
}

/// Defers dropping values until every frame slot has released its reference.
///
/// Each slot releases values in retirement order. A resource can only be destroyed once
/// nothing references it, so dependents are always retired, and dropped, before their
/// dependencies, even when slots are reclaimed at different times.
pub(crate) struct RetirementQueue {
    slots: Vec<Vec<Rc<dyn Any>>>,
}

impl RetirementQueue {
    pub(crate) fn new(in_flight_frames: u32) -> Self {
        Self {
            slots: (0..in_flight_frames).map(|_| Vec::new()).collect(),
        }
    }

    pub(crate) fn retire(&mut self, value: impl Any) {
        let value: Rc<dyn Any> = Rc::new(value);
        for slot in &mut self.slots {
            slot.push(Rc::clone(&value));
        }
    }

    /// Releases one slot's references after its fence wait and command-buffer reset.
    pub(crate) fn reclaim_slot(&mut self, frame_index: usize) {
        self.slots[frame_index].clear();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    type Events = Rc<RefCell<Vec<&'static str>>>;

    struct DropEvent(&'static str, Events);

    impl Drop for DropEvent {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }

    fn retire(queue: &mut RetirementQueue, names: &[&'static str], events: &Events) {
        for name in names {
            queue.retire(DropEvent(name, Rc::clone(events)));
        }
    }

    #[test]
    fn value_drops_after_every_slot_releases_it() {
        let events = Events::default();
        let mut queue = RetirementQueue::new(2);
        retire(&mut queue, &["value"], &events);

        queue.reclaim_slot(0);
        queue.reclaim_slot(0);
        assert!(events.borrow().is_empty());
        queue.reclaim_slot(1);
        assert_eq!(*events.borrow(), ["value"]);
    }

    #[test]
    fn values_retired_at_different_times_have_independent_lifetimes() {
        let events = Events::default();
        let mut queue = RetirementQueue::new(2);
        retire(&mut queue, &["first"], &events);
        queue.reclaim_slot(0);
        retire(&mut queue, &["second"], &events);

        queue.reclaim_slot(1);
        assert_eq!(*events.borrow(), ["first"]);
        queue.reclaim_slot(0);
        assert_eq!(*events.borrow(), ["first", "second"]);
    }

    #[test]
    fn back_to_back_retirement_drops_dependents_first() {
        let events = Events::default();
        let mut queue = RetirementQueue::new(2);
        retire(&mut queue, &["material", "program", "texture"], &events);

        queue.reclaim_slot(1);
        assert!(events.borrow().is_empty());
        queue.reclaim_slot(0);
        assert_eq!(*events.borrow(), ["material", "program", "texture"]);
    }

    #[test]
    fn all_slot_reclamation_preserves_dependency_lifetimes() {
        let events = Events::default();
        let mut queue = RetirementQueue::new(2);
        retire(&mut queue, &["material"], &events);
        queue.reclaim_slot(0);
        retire(&mut queue, &["program", "texture"], &events);

        let result: Result<(), ()> = reclaim_completed_slots(
            2,
            |_| Ok(true),
            |_| Ok(()),
            |frame_index| queue.reclaim_slot(frame_index),
        );
        assert_eq!(result, Ok(()));
        assert_eq!(*events.borrow(), ["material", "program", "texture"]);
    }

    #[test]
    fn dropping_the_queue_drops_dependents_first() {
        let events = Events::default();
        let mut queue = RetirementQueue::new(2);
        retire(&mut queue, &["material"], &events);
        queue.reclaim_slot(0);
        retire(&mut queue, &["program", "texture"], &events);

        drop(queue);
        assert_eq!(*events.borrow(), ["material", "program", "texture"]);
    }

    #[test]
    fn completed_slots_are_reclaimed_only_after_all_resets_succeed() {
        let mut resets = Vec::new();
        let mut reclaimed = Vec::new();
        let result: Result<(), ()> = reclaim_completed_slots(
            3,
            |frame_index| Ok(frame_index != 1),
            |frame_index| {
                resets.push(frame_index);
                Ok(())
            },
            |frame_index| reclaimed.push(frame_index),
        );

        assert_eq!(result, Ok(()));
        assert_eq!(resets, [0, 2]);
        assert_eq!(reclaimed, [0, 2]);
    }

    #[test]
    fn fence_status_failure_leaves_every_retirement_queue_untouched() {
        let mut resets = Vec::new();
        let mut reclaimed = Vec::new();
        let result = reclaim_completed_slots(
            3,
            |frame_index| {
                if frame_index == 1 {
                    Err("status failed")
                } else {
                    Ok(true)
                }
            },
            |frame_index| {
                resets.push(frame_index);
                Ok(())
            },
            |frame_index| reclaimed.push(frame_index),
        );

        assert_eq!(result, Err("status failed"));
        assert!(resets.is_empty());
        assert!(reclaimed.is_empty());
    }

    #[test]
    fn reset_failure_leaves_every_retirement_queue_untouched() {
        let mut resets = Vec::new();
        let mut reclaimed = Vec::new();
        let result = reclaim_completed_slots(
            3,
            |_| Ok(true),
            |frame_index| {
                resets.push(frame_index);
                if frame_index == 1 {
                    Err("reset failed")
                } else {
                    Ok(())
                }
            },
            |frame_index| reclaimed.push(frame_index),
        );

        assert_eq!(result, Err("reset failed"));
        assert_eq!(resets, [0, 1]);
        assert!(reclaimed.is_empty());
    }
}
