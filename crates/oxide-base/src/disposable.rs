//! Resource lifecycle management mirroring `vs/base/common/lifecycle.ts`.

/// An idempotent cleanup handle that executes its callback at most once (on `dispose` or `Drop`).
pub struct Disposable {
    on_dispose: Option<Box<dyn FnOnce() + Send + Sync>>,
}

impl Disposable {
    /// Creates a new `Disposable` from a cleanup closure.
    pub fn new(on_dispose: impl FnOnce() + Send + Sync + 'static) -> Self {
        Self {
            on_dispose: Some(Box::new(on_dispose)),
        }
    }

    /// Creates a no-op `Disposable`.
    pub fn empty() -> Self {
        Self { on_dispose: None }
    }

    /// Returns `true` if this handle has already been disposed.
    pub fn is_disposed(&self) -> bool {
        self.on_dispose.is_none()
    }

    /// Explicitly disposes the resource immediately.
    pub fn dispose(&mut self) {
        if let Some(cb) = self.on_dispose.take() {
            cb();
        }
    }
}

impl Drop for Disposable {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// Owns a group of [`Disposable`] handles and disposes them in reverse LIFO order.
#[derive(Default)]
pub struct DisposableStore {
    items: Vec<Disposable>,
    disposed: bool,
}

impl DisposableStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a handle to the store; if the store is already disposed, disposes the handle immediately.
    pub fn add(&mut self, mut disposable: Disposable) {
        if self.disposed {
            disposable.dispose();
        } else {
            self.items.push(disposable);
        }
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    pub fn clear(&mut self) {
        while let Some(mut item) = self.items.pop() {
            item.dispose();
        }
    }

    pub fn dispose(&mut self) {
        if !self.disposed {
            self.disposed = true;
            self.clear();
        }
    }
}

impl Drop for DisposableStore {
    fn drop(&mut self) {
        self.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn disposable_fires_once() {
        let count = Arc::new(AtomicUsize::new(0));
        let c = Arc::clone(&count);
        let mut d = Disposable::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        });
        d.dispose();
        d.dispose();
        drop(d);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn store_disposes_all_children() {
        let count = Arc::new(AtomicUsize::new(0));
        let mut store = DisposableStore::new();
        for _ in 0..3 {
            let c = Arc::clone(&count);
            store.add(Disposable::new(move || {
                c.fetch_add(1, Ordering::SeqCst);
            }));
        }
        store.dispose();
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }
}
