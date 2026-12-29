//! Type-safe Dependency Injection container mirroring `vs/platform/instantiation`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Thread-safe singleton service container keyed by Rust [`TypeId`].
#[derive(Default)]
pub struct ServiceRegistry {
    services: RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a service singleton (`Arc<T>`). Replaces any prior registration of `T`.
    pub fn register<T: Send + Sync + 'static>(&self, service: Arc<T>) {
        if let Ok(mut map) = self.services.write() {
            map.insert(TypeId::of::<T>(), service);
        }
    }

    /// Resolves a registered service singleton (`Arc<T>`).
    pub fn get<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        let map = self.services.read().ok()?;
        let entry = map.get(&TypeId::of::<T>())?;
        Arc::clone(entry).downcast::<T>().ok()
    }

    /// Returns `true` if a service of type `T` is registered.
    pub fn contains<T: Send + Sync + 'static>(&self) -> bool {
        self.services
            .read()
            .map(|m| m.contains_key(&TypeId::of::<T>()))
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DummyService {
        name: &'static str,
    }

    #[test]
    fn register_and_resolve_service() {
        let di = ServiceRegistry::new();
        di.register(Arc::new(DummyService { name: "oxide" }));
        let resolved = di.get::<DummyService>().expect("service exists");
        assert_eq!(resolved.name, "oxide");
    }
}
