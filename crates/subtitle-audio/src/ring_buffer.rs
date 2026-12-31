//! Bounded FIFO ring buffer that drops the oldest element on overflow.

use std::collections::VecDeque;

/// A fixed-capacity ring buffer. Pushing into a full buffer evicts the oldest
/// element, which is the right behaviour for PCM pre-roll / sliding windows
/// where stale audio is strictly less useful than fresh audio.
#[derive(Debug, Clone)]
pub struct RingBuffer<T> {
    buf: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Create an empty buffer holding at most `capacity` elements.
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn is_full(&self) -> bool {
        self.capacity > 0 && self.buf.len() >= self.capacity
    }

    /// Push one element; returns the evicted oldest element if the buffer was full.
    pub fn push(&mut self, value: T) -> Option<T> {
        if self.capacity == 0 {
            return Some(value);
        }
        let evicted = if self.buf.len() == self.capacity {
            self.buf.pop_front()
        } else {
            None
        };
        self.buf.push_back(value);
        evicted
    }

    /// Push many elements, dropping the oldest as needed.
    pub fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for value in iter {
            self.push(value);
        }
    }

    /// Remove and return the oldest element.
    pub fn pop_oldest(&mut self) -> Option<T> {
        self.buf.pop_front()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    /// Iterate from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = &T> + '_ {
        self.buf.iter()
    }

    /// Element by age (`0` = oldest), if present.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.buf.get(index)
    }

    /// The two contiguous slices backing the queue (oldest -> newest).
    pub fn as_slices(&self) -> (&[T], &[T]) {
        self.buf.as_slices()
    }
}

impl<T: Clone> RingBuffer<T> {
    /// Snapshot oldest -> newest.
    pub fn to_vec(&self) -> Vec<T> {
        self.buf.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_elements_in_fifo_order() {
        let mut rb: RingBuffer<i32> = RingBuffer::new(4);
        assert!(rb.is_empty());
        assert_eq!(rb.capacity(), 4);
        rb.extend(1..=3);
        assert_eq!(rb.len(), 3);
        assert!(!rb.is_full());
        assert_eq!(rb.to_vec(), vec![1, 2, 3]);
        assert_eq!(rb.get(0), Some(&1));
        assert_eq!(rb.get(2), Some(&3));
        assert_eq!(rb.get(3), None);
        assert_eq!(rb.pop_oldest(), Some(1));
        assert_eq!(rb.to_vec(), vec![2, 3]);
    }

    #[test]
    fn drops_oldest_on_overflow() {
        let mut rb: RingBuffer<i32> = RingBuffer::new(3);
        assert_eq!(rb.push(1), None);
        assert_eq!(rb.push(2), None);
        assert_eq!(rb.push(3), None);
        assert!(rb.is_full());
        // Overflow evicts the oldest element and reports it.
        assert_eq!(rb.push(4), Some(1));
        assert_eq!(rb.push(5), Some(2));
        assert_eq!(rb.to_vec(), vec![3, 4, 5]);
        assert_eq!(rb.len(), 3);
        assert_eq!(rb.capacity(), 3);
    }

    #[test]
    fn extend_drops_oldest_like_repeated_push() {
        let mut rb: RingBuffer<i32> = RingBuffer::new(3);
        rb.extend(1..=7);
        assert_eq!(rb.to_vec(), vec![5, 6, 7]);
    }

    #[test]
    fn zero_capacity_never_stores() {
        let mut rb: RingBuffer<i32> = RingBuffer::new(0);
        assert_eq!(rb.push(1), Some(1));
        assert!(rb.is_empty());
        assert!(!rb.is_full());
        assert_eq!(rb.to_vec(), Vec::<i32>::new());
    }

    #[test]
    fn clear_and_wrap_around() {
        let mut rb: RingBuffer<i32> = RingBuffer::new(3);
        rb.extend([1, 2, 3, 4, 5]);
        assert_eq!(rb.to_vec(), vec![3, 4, 5]);
        rb.clear();
        assert!(rb.is_empty());
        rb.extend([9, 10]);
        assert_eq!(rb.to_vec(), vec![9, 10]);
        let (a, b) = rb.as_slices();
        assert_eq!(a.len() + b.len(), 2);
    }
}
