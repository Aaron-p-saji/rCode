//! Typed publish/subscribe events mirroring `vs/base/common/event.ts`.

use crate::Disposable;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type Listener<T> = Arc<dyn Fn(&T) + Send + Sync>;

struct EmitterInner<T> {
    next_id: AtomicU64,
    listeners: Mutex<Vec<(u64, Listener<T>)>>,
}

/// Read-only subscription handle exposed to consumers (`Event<T>` in Code-OSS).
pub struct Event<T> {
    inner: Arc<EmitterInner<T>>,
}

impl<T> Clone for Event<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T: Send + Sync + 'static> Event<T> {
    /// Subscribes a listener and returns a [`Disposable`] that removes it when dropped or disposed.
    pub fn subscribe(&self, listener: impl Fn(&T) + Send + Sync + 'static) -> Disposable {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let listener: Listener<T> = Arc::new(listener);
        if let Ok(mut guard) = self.inner.listeners.lock() {
            guard.push((id, listener));
        }

        let weak = Arc::downgrade(&self.inner);
        Disposable::new(move || {
            if let Some(inner) = weak.upgrade() {
                if let Ok(mut guard) = inner.listeners.lock() {
                    guard.retain(|(entry_id, _)| *entry_id != id);
                }
            }
        })
    }
}

/// Event producer mirroring VS Code `Emitter<T>`.
pub struct Emitter<T> {
    inner: Arc<EmitterInner<T>>,
}

impl<T> Default for Emitter<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Emitter<T> {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(EmitterInner {
                next_id: AtomicU64::new(1),
                listeners: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Returns a cloneable [`Event<T>`] handle for external subscribers.
    pub fn event(&self) -> Event<T> {
        Event {
            inner: Arc::clone(&self.inner),
        }
    }

    /// Fires an event payload to all active subscribers without holding the internal lock during dispatch.
    pub fn fire(&self, payload: &T) {
        let snapshot: Vec<Listener<T>> = match self.inner.listeners.lock() {
            Ok(guard) => guard.iter().map(|(_, cb)| Arc::clone(cb)).collect(),
            Err(_) => return,
        };
        for listener in snapshot {
            listener(payload);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn emitter_delivers_and_unsubscribes_on_drop() {
        let emitter = Emitter::<usize>::new();
        let sum = Arc::new(AtomicUsize::new(0));
        let s = Arc::clone(&sum);

        let sub = emitter.event().subscribe(move |v| {
            s.fetch_add(*v, Ordering::SeqCst);
        });

        emitter.fire(&5);
        emitter.fire(&7);
        drop(sub);
        emitter.fire(&100);

        assert_eq!(sum.load(Ordering::SeqCst), 12);
    }
}
