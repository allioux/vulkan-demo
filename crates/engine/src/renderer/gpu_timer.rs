//! Measures the GPU duration of each frame with timestamp queries.

use std::sync::Arc;
use std::time::Duration;

use ash::vk;

use crate::backend::objects::QueryPool;
use crate::backend::{Base, FrameTimestamps};
use crate::error::{RenderError, Result, VkResultExt};

const QUERIES_PER_FRAME: u32 = 2;

pub(crate) struct GpuTimer {
    pool: Arc<QueryPool>,
    nanoseconds_per_tick: f64,
    valid_bits: u32,
    // Slots whose queries were recorded and not read yet.
    recorded: Vec<bool>,
    latest: Option<Duration>,
}

impl GpuTimer {
    /// Returns `None` when the queue does not support timestamps.
    pub(crate) fn new(base: &Base, in_flight_frames: u32) -> Result<Option<Self>> {
        let device_data = &base.device_data;
        let valid_bits = device_data.timestamp_valid_bits;
        if valid_bits == 0 {
            return Ok(None);
        }
        let properties = unsafe {
            base.instance
                .get_physical_device_properties(device_data.physical_device)
        };
        let pool_info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(in_flight_frames * QUERIES_PER_FRAME);
        let pool = unsafe { device_data.device.create_query_pool(&pool_info, None) }
            .map_vk(RenderError::CreateQueryPool)?;
        Ok(Some(Self {
            pool: QueryPool::new(&device_data.device, pool),
            nanoseconds_per_tick: f64::from(properties.limits.timestamp_period),
            valid_bits,
            recorded: vec![false; in_flight_frames as usize],
            latest: None,
        }))
    }

    pub(crate) fn latest(&self) -> Option<Duration> {
        self.latest
    }

    /// Reads a slot after its fence wait. A failed read only loses one measurement.
    pub(crate) fn collect(&mut self, base: &Base, frame_index: usize) {
        if !std::mem::take(&mut self.recorded[frame_index]) {
            return;
        }
        let mut ticks = [0_u64; QUERIES_PER_FRAME as usize];
        let result = unsafe {
            base.device_data.device.get_query_pool_results(
                self.pool.handle(),
                frame_index as u32 * QUERIES_PER_FRAME,
                &mut ticks,
                vk::QueryResultFlags::TYPE_64,
            )
        };
        if result.is_ok() {
            let elapsed = elapsed_ticks(ticks, self.valid_bits);
            self.latest = Some(Duration::from_nanos(
                (elapsed as f64 * self.nanoseconds_per_tick) as u64,
            ));
        }
    }

    /// Returns the slot's queries for a command buffer that is about to be recorded.
    pub(crate) fn record(&mut self, frame_index: usize) -> FrameTimestamps {
        self.recorded[frame_index] = true;
        let first = frame_index as u32 * QUERIES_PER_FRAME;
        FrameTimestamps {
            pool: self.pool.handle(),
            start: first,
            end: first + 1,
        }
    }
}

/// Subtracts timestamps whose counter wraps after `valid_bits` bits.
fn elapsed_ticks([start, end]: [u64; 2], valid_bits: u32) -> u64 {
    let mask = u64::MAX >> (64 - valid_bits.clamp(1, 64));
    end.wrapping_sub(start) & mask
}

#[cfg(test)]
mod tests {
    use super::elapsed_ticks;

    #[test]
    fn elapsed_ticks_handle_counter_wraparound() {
        assert_eq!(elapsed_ticks([10, 25], 64), 15);
        assert_eq!(elapsed_ticks([u64::MAX, 4], 64), 5);
        assert_eq!(elapsed_ticks([(1 << 36) - 1, 4], 36), 5);
    }
}
