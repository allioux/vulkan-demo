use std::time::{Duration, Instant};

const INITIAL_DELAY: Duration = Duration::from_millis(50);
const MAX_DELAY: Duration = Duration::from_secs(1);
const MAX_ATTEMPTS: u32 = 8;

#[derive(Debug)]
pub(crate) struct RetryState {
    attempts: u32,
    next_delay: Duration,
    deadline: Option<Instant>,
}

impl Default for RetryState {
    fn default() -> Self {
        Self {
            attempts: 0,
            next_delay: INITIAL_DELAY,
            deadline: None,
        }
    }
}

impl RetryState {
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Schedules one retry, or returns the existing deadline for a stale error.
    /// Returns `None` after the consecutive-attempt cap is reached.
    pub(crate) fn schedule(&mut self, now: Instant) -> Option<Instant> {
        if let Some(deadline) = self.deadline {
            return Some(deadline);
        }
        if self.attempts == MAX_ATTEMPTS {
            return None;
        }

        self.attempts += 1;
        let deadline = now + self.next_delay;
        self.deadline = Some(deadline);
        self.next_delay = (self.next_delay * 2).min(MAX_DELAY);
        Some(deadline)
    }

    pub(crate) fn clear_deadline(&mut self) {
        self.deadline = None;
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::RetryState;

    #[test]
    fn backoff_is_bounded_and_capped() {
        let start = Instant::now();
        let mut state = RetryState::default();
        let expected = [
            Duration::from_millis(50),
            Duration::from_millis(100),
            Duration::from_millis(200),
            Duration::from_millis(400),
            Duration::from_millis(800),
            Duration::from_secs(1),
            Duration::from_secs(1),
            Duration::from_secs(1),
        ];

        for delay in expected {
            let deadline = state.schedule(start).expect("retry should be scheduled");
            assert_eq!(deadline.duration_since(start), delay);
            state.clear_deadline();
        }
        assert!(state.schedule(start).is_none());
    }

    #[test]
    fn stale_errors_do_not_postpone_or_consume_attempts() {
        let start = Instant::now();
        let mut state = RetryState::default();
        let first = state.schedule(start).expect("first retry");

        assert_eq!(
            state.schedule(start + Duration::from_millis(10)),
            Some(first)
        );
        state.clear_deadline();
        assert_eq!(
            state.schedule(start + Duration::from_millis(20)),
            Some(start + Duration::from_millis(120))
        );
    }

    #[test]
    fn success_or_suspension_resets_backoff() {
        let start = Instant::now();
        let mut state = RetryState::default();
        let _ = state.schedule(start);
        state.clear();

        assert!(state.deadline().is_none());
        assert_eq!(
            state.schedule(start),
            Some(start + Duration::from_millis(50))
        );
    }
}
