//! Where a buffer is and how much it holds, to check that an audio callback
//! neither grows nor replaces the ones it touches.

use rtrb::RingBuffer;

/// Identity of a buffer: two sights of it are equal as long as it was neither
/// replaced nor grown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Buffer {
    address: usize,
    capacity: usize,
}

impl Buffer {
    /// A queue: its slots are allocated with it, once and for all, so that its
    /// own address is enough.
    pub(crate) fn of_ring<T>(ring: &RingBuffer<T>) -> Self {
        Self {
            address: std::ptr::from_ref(ring).addr(),
            capacity: ring.capacity(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A callback that breaks the rule: it keeps all it receives.
    struct Hoarder(Vec<f32>);

    impl Hoarder {
        fn write(&mut self, data: &[f32]) {
            self.0.extend_from_slice(data);
        }

        fn buffer(&self) -> Buffer {
            Buffer {
                address: self.0.as_ptr().addr(),
                capacity: self.0.capacity(),
            }
        }
    }

    #[test]
    fn a_buffer_that_grows_in_a_callback_is_seen() {
        let mut hoarder = Hoarder(Vec::with_capacity(4));
        let room = hoarder.0.capacity();
        let start = hoarder.buffer();
        hoarder.write(&vec![0.5; room]);
        assert_eq!(hoarder.buffer(), start, "full, not grown");
        hoarder.write(&[0.5]);
        assert_ne!(hoarder.buffer(), start);
    }

    #[test]
    fn a_queue_used_is_the_same_and_a_queue_replaced_is_not() {
        let (mut producer, mut consumer) = RingBuffer::new(4);
        let start = Buffer::of_ring(producer.buffer());
        for sample in 0..10 {
            producer.push(sample).unwrap();
            assert_eq!(consumer.pop(), Ok(sample));
        }
        assert_eq!(Buffer::of_ring(producer.buffer()), start);
        assert_eq!(Buffer::of_ring(consumer.buffer()), start);
        let (other, _) = RingBuffer::<i32>::new(4);
        assert_ne!(Buffer::of_ring(other.buffer()), start);
    }
}
