use std::sync::Arc;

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

/// Defers values until every frame slot has released its reference.
pub(crate) struct RetirementQueue<T> {
    slots: Vec<Vec<Arc<T>>>,
}

impl<T> RetirementQueue<T> {
    pub(crate) fn new(in_flight_frames: u32) -> Self {
        Self {
            slots: (0..in_flight_frames).map(|_| Vec::new()).collect(),
        }
    }

    pub(crate) fn retire(&mut self, value: T) {
        let value = Arc::new(value);
        for slot in &mut self.slots {
            slot.push(Arc::clone(&value));
        }
    }

    /// Releases one slot's references after its fence wait and command-buffer reset.
    pub(crate) fn reclaim_slot(&mut self, frame_index: usize) {
        self.slots[frame_index].clear();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    struct DropCounter<'a>(&'a AtomicUsize);

    impl Drop for DropCounter<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn value_drops_after_every_slot_releases_it() {
        let drops = AtomicUsize::new(0);
        let mut queue = RetirementQueue::new(2);
        queue.retire(DropCounter(&drops));

        queue.reclaim_slot(0);
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        queue.reclaim_slot(0);
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        queue.reclaim_slot(1);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn values_retired_at_different_times_have_independent_lifetimes() {
        let first_drops = AtomicUsize::new(0);
        let second_drops = AtomicUsize::new(0);
        let mut queue = RetirementQueue::new(2);

        queue.retire(DropCounter(&first_drops));
        queue.reclaim_slot(0);
        queue.retire(DropCounter(&second_drops));
        queue.reclaim_slot(1);
        assert_eq!(first_drops.load(Ordering::Relaxed), 1);
        assert_eq!(second_drops.load(Ordering::Relaxed), 0);

        queue.reclaim_slot(0);
        assert_eq!(first_drops.load(Ordering::Relaxed), 1);
        assert_eq!(second_drops.load(Ordering::Relaxed), 1);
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
