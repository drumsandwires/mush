use crossbeam::queue::ArrayQueue;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Marker trait for types that are safe to use across the RT boundary.
///
/// # Safety
/// Implementors must guarantee:
/// - No heap allocation on the hot path
/// - No blocking operations (no mutex, no `await`)
/// - All operations complete in bounded time
///
/// Only implement this for types that have been explicitly reviewed
/// for RT safety. Do not implement for `Vec`, `String`, `Box`, or
/// any type containing a blocking synchronisation primitive.
pub unsafe trait RtSafe: Send + 'static {}

/// A lock-free queue that is safe to push/pop across the RT boundary.
///
/// Wraps `Arc<ArrayQueue<T>>` and exposes only `push` and `pop` —
/// no way to obtain an allocating handle from this type.
///
/// Clone is cheap — it clones the `Arc`, not the queue.
#[derive(Clone)]
pub struct RtQueue<T: Send + 'static>(Arc<ArrayQueue<T>>);

impl<T: Send + 'static> RtQueue<T> {
    pub fn new(capacity: usize) -> Self {
        Self(Arc::new(ArrayQueue::new(capacity)))
    }

    /// Push a value onto the queue.
    /// Returns `Err(value)` if the queue is full — never allocates, never blocks.
    #[inline]
    pub fn push(&self, value: T) -> Result<(), T> {
        self.0.push(value)
    }

    /// Push a value, dropping the oldest entry if the queue is full.
    /// Never allocates, never blocks — safe to call from the RT thread.
    /// Use for monitoring queues where dropping stale data is preferable to blocking.
    #[inline]
    pub fn force_push(&self, value: T) -> Option<T> {
        self.0.force_push(value)
    }

    /// Pop a value from the queue.
    /// Returns `None` if the queue is empty — never allocates, never blocks.
    #[inline]
    pub fn pop(&self) -> Option<T> {
        self.0.pop()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

unsafe impl<T: Send + 'static> RtSafe for RtQueue<T> {}

/// A channel sender that is safe to use from the RT thread.
///
/// Wraps `tokio::sync::mpsc::Sender<T>` and exposes only `try_send` —
/// the non-blocking, non-allocating variant. The async `.send().await`
/// is intentionally not exposed: calling it from an RT thread would
/// block the audio callback.
#[derive(Clone)]
pub struct RtSender<T: Send + 'static>(mpsc::Sender<T>);

impl<T: Send + 'static> RtSender<T> {
    pub fn new(inner: mpsc::Sender<T>) -> Self {
        Self(inner)
    }

    /// Send a value without blocking or allocating.
    /// Returns `Err` if the channel is full or closed — never awaits.
    #[inline]
    pub fn try_send(&self, value: T) -> Result<(), mpsc::error::TrySendError<T>> {
        self.0.try_send(value)
    }
}

unsafe impl<T: Send + 'static> RtSafe for RtSender<T> {}

