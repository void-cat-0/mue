//! Metadata carried by reactive updates, including deferred and computed updates.
use std::{any::Any, cell::RefCell, rc::Rc};

crate::local! {
    static CURRENT: RefCell<UpdateContext> = RefCell::default();
}

/// A snapshot of update metadata. Values are looked up by their concrete type.
///
/// Cloning a snapshot shares it; it is copied only when metadata is added.
#[derive(Clone, Default)]
pub struct UpdateContext(Option<Rc<Vec<Rc<dyn Any>>>>);

impl UpdateContext {
    /// Capture the metadata of the current reactive update. Empty while the
    /// thread is exiting (signals set by cleanups during thread-local
    /// destruction have no update to belong to).
    pub fn current() -> Self {
        CURRENT
            .try_with(|current| current.borrow().clone())
            .unwrap_or_default()
    }

    /// Read the innermost value of type `T`.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        let values = self.0.as_deref()?;
        values.iter().rev().find_map(|value| value.downcast_ref())
    }

    /// Run a callback with this snapshot, restoring the previous context afterwards.
    pub fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        let previous = CURRENT.try_with(|current| current.replace(self.clone()));
        let value = f();
        if let Ok(previous) = previous {
            let _ = CURRENT.try_with(|current| current.replace(previous));
        }
        value
    }
}

/// Take the current context, leaving an empty one. Returns `None` if the
/// thread-local context has already been destroyed.
pub(crate) fn take() -> Option<UpdateContext> {
    CURRENT
        .try_with(|current| std::mem::take(&mut *current.borrow_mut()))
        .ok()
}

/// Restore a context taken by [`take`]. Ignored if the thread-local context has
/// already been destroyed.
pub(crate) fn restore(context: UpdateContext) {
    let _ = CURRENT.try_with(|current| *current.borrow_mut() = context);
}

/// Attach metadata to updates made by `f`. Nested values override the same type.
/// The runtime preserves this context through computed signals and batches.
pub fn with_update_context<T: 'static, R>(value: T, f: impl FnOnce() -> R) -> R {
    let mut context = UpdateContext::current();
    Rc::make_mut(context.0.get_or_insert_default()).push(Rc::new(value));
    context.run(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn metadata_survives_deferred_computed_updates() {
        let state = signal(0);
        let derived = state.map(|n| n * 2).map(|n| n + 1);
        let observed = Rc::new(RefCell::new(None));
        watch(derived, {
            let observed = observed.clone();
            move |_| *observed.borrow_mut() = UpdateContext::current().get::<u32>().copied()
        });
        batch(|| with_update_context(42u32, || state.set(1)));
        assert_eq!(*observed.borrow(), Some(42));
        state.set(2);
        assert_eq!(*observed.borrow(), None);
    }

    #[test]
    fn nested_metadata_overrides_without_changing_earlier_snapshots() {
        let outer = with_update_context(1u32, || {
            let outer = UpdateContext::current();
            with_update_context(2u32, || {
                with_update_context("inner", || {
                    let inner = UpdateContext::current();
                    assert_eq!(inner.get::<u32>(), Some(&2));
                    assert_eq!(inner.get::<&str>(), Some(&"inner"));
                });
            });
            outer
        });
        assert_eq!(outer.get::<u32>(), Some(&1));
        assert_eq!(outer.get::<&str>(), None);
        assert!(UpdateContext::current().get::<u32>().is_none());
    }

    #[test]
    fn usable_after_thread_local_destruction() {
        // A cleanup that runs while the thread exits (a UI tree held in a
        // thread-local) may set signals after this module's context is gone.
        struct LateCleanup;
        impl Drop for LateCleanup {
            fn drop(&mut self) {
                assert!(UpdateContext::current().get::<u32>().is_none());
                assert_eq!(with_update_context(1u32, || 2), 2);
            }
        }
        crate::local! {
            static LATE: RefCell<Option<LateCleanup>> = const { RefCell::new(None) };
        }
        std::thread::spawn(|| {
            // Registered before CURRENT, so destroyed after it.
            LATE.with(|late| *late.borrow_mut() = Some(LateCleanup));
            with_update_context(0u32, || {});
        })
        .join()
        .expect("no panic during thread exit");
    }
}
