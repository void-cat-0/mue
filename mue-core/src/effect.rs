//! Reactive effects, derived signals, and cleanup callbacks.
//!
//! Effects and derived signals belong to the scope active when they are
//! created. Rerunning a callback uses the ambient scope at the time of the
//! rerun. Use [`on_cleanup`] to release resources on a rerun or on disposal.

use std::{marker::PhantomData, ops::Deref, rc::Rc, slice};

use slotmap::{Key, new_key_type};
use smallvec::SmallVec;

use crate::{
    Disposable,
    prop::Prop,
    runtime::Runtime,
    scope::current_scope,
    signal::{ReadSignal, SignalId, SignalInner, Value},
};

new_key_type! {
    /// Unique identifier for an effect in the reactive system.
    /// Can be used to dispose effects created by `watch` or `watch_effect`.
    pub(crate) struct EffectId;
}

pub(crate) type EffectCallback = Box<dyn FnMut(&mut Option<Value>) -> bool>;
pub(crate) type CleanupCallback = Box<dyn FnOnce()>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum EffectState {
    Clean,
    Check,
    Dirty,
}

pub(crate) type DependencyList = SmallVec<[SignalId; 2]>;

pub(crate) enum Dependencies {
    Dynamic(DependencyList),
    Static(SignalId),
}

impl Default for Dependencies {
    fn default() -> Self {
        Self::Dynamic(SmallVec::new())
    }
}

impl Deref for Dependencies {
    type Target = [SignalId];

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Dynamic(signal_ids) => signal_ids,
            Self::Static(signal_id) => slice::from_ref(signal_id),
        }
    }
}

pub(crate) struct EffectInner {
    pub update_context: crate::update_context::UpdateContext,
    pub callback: Option<EffectCallback>,
    pub cleanups: Vec<CleanupCallback>,
    pub signal: SignalId,
    pub dependencies: Dependencies,
    pub dependency_revision: u64,
    pub state: EffectState,
    #[cfg(debug_assertions)]
    #[allow(dead_code)]
    pub location: &'static std::panic::Location<'static>,
}

impl EffectInner {
    #[track_caller]
    pub fn new(
        callback: EffectCallback,
        signal: SignalId,
        dependencies: Dependencies,
        state: EffectState,
        #[cfg(debug_assertions)] location: &'static std::panic::Location<'static>,
    ) -> Self {
        Self {
            update_context: Default::default(),
            callback: Some(callback),
            cleanups: Vec::new(),
            signal,
            dependencies,
            dependency_revision: 0,
            state,
            #[cfg(debug_assertions)]
            location,
        }
    }

    pub fn cleanup(&mut self) {
        for cleanup in self.cleanups.drain(..) {
            cleanup();
        }
    }

    /// Insert a computed producer. It is owned through its output signal.
    pub fn register(self, rt: &Runtime) -> EffectId {
        rt.assert_resource_creation_allowed();
        rt.effects.borrow_mut().insert(self)
    }

    /// Insert an effect owned by the current scope and subscribe it to its
    /// static source. What can fail is checked before anything is inserted.
    fn register_owned(self, rt: &Runtime) -> Effect {
        let scope = current_scope();
        scope.assert_not_disposing();
        let source = match self.dependencies {
            Dependencies::Static(id) => Some(id),
            Dependencies::Dynamic(_) => None,
        };
        let mut signals = rt.signals.borrow_mut();
        let source = source.map(|id| {
            signals
                .get_mut(id)
                .expect("watched signal has been disposed")
        });
        let id = rt.effects.borrow_mut().insert(self);
        if let Some(source) = source {
            source.subscribers.insert(id);
        }
        drop(signals);
        scope.own_effect(rt, id);
        Effect {
            id,
            _thread_affinity: PhantomData,
        }
    }
}

/// A disposable handle to a reactive effect, confined to its runtime thread.
///
/// ```compile_fail,E0277
/// fn assert_send<T: Send>() {}
/// assert_send::<mue_core::effect::Effect>();
/// ```
///
/// ```compile_fail,E0277
/// fn assert_sync<T: Sync>() {}
/// assert_sync::<mue_core::effect::Effect>();
/// ```
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Effect {
    pub(crate) id: EffectId,
    _thread_affinity: PhantomData<Rc<()>>,
}

impl Effect {
    pub fn null() -> Self {
        Self {
            id: EffectId::null(),
            _thread_affinity: PhantomData,
        }
    }

    pub fn is_null(&self) -> bool {
        self.id.is_null()
    }

    pub fn force_trigger(&self) {
        Runtime::with(|rt| rt.update(self.id));
    }
}

impl Disposable for Effect {
    fn dispose(&self) {
        let _ = Runtime::try_with(|rt| rt.dispose_effect(self.id));
    }
}

#[track_caller]
/// Watch changes to one signal. The callback does not run on registration.
pub fn watch<T: 'static>(
    signal: ReadSignal<T>,
    mut f: impl FnMut(ReadSignal<T>) + 'static,
) -> Effect {
    #[cfg(debug_assertions)]
    let location = std::panic::Location::caller();
    Runtime::with(|rt| {
        EffectInner::new(
            Box::new(move |_value| {
                f(signal);
                false
            }),
            rt.null_signal,
            Dependencies::Static(signal.id),
            EffectState::Clean,
            #[cfg(debug_assertions)]
            location,
        )
        .register_owned(rt)
    })
}

#[track_caller]
/// Watch one signal and run the callback once immediately with its current value.
pub fn watch_immediate<T: 'static>(
    signal: ReadSignal<T>,
    mut f: impl FnMut(Prop<T>) + 'static,
) -> Effect {
    #[cfg(debug_assertions)]
    let location = std::panic::Location::caller();
    Runtime::with(|rt| {
        let effect = EffectInner::new(
            Box::new(move |_value| {
                f(Prop::Dynamic(signal));
                false
            }),
            rt.null_signal,
            Dependencies::Static(signal.id),
            EffectState::Dirty,
            #[cfg(debug_assertions)]
            location,
        )
        .register_owned(rt);
        effect.force_trigger();
        effect
    })
}

#[track_caller]
/// Run an effect immediately and rerun it when any tracked read changes.
pub fn watch_effect(mut f: impl FnMut() + 'static) -> Effect {
    #[cfg(debug_assertions)]
    let location = std::panic::Location::caller();
    Runtime::with(|rt| {
        let effect = EffectInner::new(
            Box::new(move |_value| {
                f();
                false
            }),
            rt.null_signal,
            Dependencies::default(),
            EffectState::Dirty,
            #[cfg(debug_assertions)]
            location,
        )
        .register_owned(rt);
        rt.update(effect.id);
        effect
    })
}

/// Run without subscribing the surrounding effect to reactive reads.
///
/// The current scope and resource ownership are unchanged. Effects and computed
/// values created inside the callback still track their own dependencies. There
/// is no current effect for direct calls to `on_cleanup` inside the callback.
pub fn untracked<R>(f: impl FnOnce() -> R) -> R {
    // Destructors run while the thread drops its runtime may still call this.
    let mut f = Some(f);
    Runtime::try_with(|rt| rt.without_effect(|| f.take().unwrap()()))
        .unwrap_or_else(|_| f.take().unwrap()())
}

/// Register a cleanup function to be called when the current effect is re-run or disposed.
/// Call it only within an effect or computed callback.
///
/// Disposing a scope first stops every effect and computed value it owns, then
/// runs their cleanups once, then removes its signals. A cleanup may read those
/// signals; a computed value of the disposed scope returns its last value
/// without recomputing. It must not create reactive resources.
///
/// # Example
/// ```
/// use mue_core::prelude::*;
///
/// let count = signal(0);
/// watch_effect(move || {
///     let id = 42; // Some resource ID
///     on_cleanup(move || {
///         println!("Cleaning up resource {}", id);
///     });
///     count.get();
/// });
/// ```
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    Runtime::with(|rt| {
        if let Some(effect_id) = *rt.current_effect.borrow()
            && let Some(effect) = rt.effects.borrow_mut().get_mut(effect_id)
        {
            effect.cleanups.push(Box::new(f));
        }
    });
}

#[track_caller]
fn create_computed<T: 'static>(callback: EffectCallback) -> ReadSignal<T> {
    #[cfg(debug_assertions)]
    let location = std::panic::Location::caller();
    Runtime::with(|rt| {
        let signal_id = SignalInner::new(
            None,
            None,
            #[cfg(debug_assertions)]
            location,
        )
        .register(rt);
        let effect_id = EffectInner::new(
            callback,
            signal_id,
            Dependencies::default(),
            EffectState::Dirty,
            #[cfg(debug_assertions)]
            location,
        )
        .register(rt);
        rt.signal_mut(signal_id).effect = Some(effect_id);
        let signal = ReadSignal::new(signal_id);
        rt.update(effect_id);
        signal
    })
}

#[track_caller]
/// Derive a cached value from tracked reads, notifying dependents on unequal results.
/// The callback receives the previous result, or `None` on its first run.
pub fn computed<T: PartialEq + 'static>(
    mut f: impl FnMut(Option<&T>) -> T + 'static,
) -> ReadSignal<T> {
    create_computed(Box::new(move |value| {
        let new_value = f(value.as_mut().and_then(|v| v.downcast_ref::<T>()));
        match value.as_mut().and_then(|v| v.downcast_mut::<T>()) {
            Some(old) if *old == new_value => false,
            // Write into the existing box: recomputing does not allocate.
            Some(old) => {
                *old = new_value;
                true
            }
            None => {
                *value = Some(Box::new(new_value));
                true
            }
        }
    }))
}

#[track_caller]
/// Derive a cached value and notify dependents after every recomputation.
pub fn computed_always<T: 'static>(mut f: impl FnMut(Option<&T>) -> T + 'static) -> ReadSignal<T> {
    create_computed(Box::new(move |value| {
        let new_value = f(value.as_mut().and_then(|v| v.downcast_ref::<T>()));
        match value.as_mut().and_then(|v| v.downcast_mut::<T>()) {
            Some(old) => *old = new_value,
            None => *value = Some(Box::new(new_value)),
        }
        true
    }))
}

/// A copyable reaction handle confined to its runtime thread.
///
/// ```compile_fail,E0277
/// fn assert_send<T: Send>() {}
/// assert_send::<mue_core::effect::Reaction>();
/// ```
///
/// ```compile_fail,E0277
/// fn assert_sync<T: Sync>() {}
/// assert_sync::<mue_core::effect::Reaction>();
/// ```
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Reaction {
    pub(crate) effect_id: EffectId,
    _thread_affinity: PhantomData<Rc<()>>,
}

impl Reaction {
    fn new(effect_id: EffectId) -> Self {
        Self {
            effect_id,
            _thread_affinity: PhantomData,
        }
    }

    pub fn track<R>(&self, f: impl FnOnce() -> R) -> R {
        Runtime::with(|rt| rt.update_with(self.effect_id, f))
    }
}

#[track_caller]
pub fn create_reaction(mut f: impl FnMut() + 'static) -> Reaction {
    #[cfg(debug_assertions)]
    let location = std::panic::Location::caller();
    Runtime::with(|rt| {
        let effect = EffectInner::new(
            Box::new(move |_value| {
                f();
                false
            }),
            rt.null_signal,
            Dependencies::default(),
            EffectState::Dirty,
            #[cfg(debug_assertions)]
            location,
        )
        .register_owned(rt);
        // Reactions are effects too: retain their cleanup in the creating scope.
        Reaction::new(effect.id)
    })
}

#[cfg(test)]
mod test {
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };

    use crate::prelude::*;

    #[test]
    fn test_computed_basic() {
        let count = signal(2);
        let doubled = computed(move |_| count.get() * 2);

        assert_eq!(doubled.get(), 4);

        count.set(5);
        assert_eq!(doubled.get(), 10);
    }

    /// Reading a computed chain inside `batch` updates dirty computed values
    /// recursively; that must not reenter `Runtime::signal_mut` while borrowed.
    #[test]
    fn test_computed_chain_in_batch() {
        let a = signal(1);
        let b = computed(move |_| a.get() + 1);
        let c = computed(move |_| b.get() + 1);

        assert_eq!(c.get(), 3);

        batch(|| {
            a.set(2);
            assert_eq!(c.get(), 4);
        });
    }

    #[test]
    fn test_effect_tracking() {
        let count = signal(0);
        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch_effect(move || {
            count.get();
            *effect_runs_clone.borrow_mut() += 1;
        });

        assert_eq!(*effect_runs.borrow(), 1);

        count.set(1);
        assert_eq!(*effect_runs.borrow(), 2);

        count.set(2);
        assert_eq!(*effect_runs.borrow(), 3);
    }

    #[test]
    fn test_watch() {
        let a = signal(1);
        let b = signal(10);

        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch(*a, move |_a| {
            b.get();
            *effect_runs_clone.borrow_mut() += 1;
        });

        assert_eq!(*effect_runs.borrow(), 0);
        a.set(2);
        assert_eq!(*effect_runs.borrow(), 1);
        b.set(20);
        assert_eq!(*effect_runs.borrow(), 1);
    }

    #[test]
    fn test_watch_prop() {
        let a = signal(1);
        let b = signal(10);

        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch_immediate(*a, move |_a| {
            b.get();
            *effect_runs_clone.borrow_mut() += 1;
        });

        assert_eq!(*effect_runs.borrow(), 1);
        a.set(2);
        assert_eq!(*effect_runs.borrow(), 2);
        b.set(20);
        assert_eq!(*effect_runs.borrow(), 2);

        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();
        let effect = watch_immediate(*signal(1), move |_a| {
            *effect_runs_clone.borrow_mut() += 1;
        });

        assert_eq!(*effect_runs.borrow(), 1);
        effect.dispose();
    }

    #[test]
    fn test_watch_computed() {
        let a = signal(1);
        let b = computed(move |_| a.get() * 2);

        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch(b, move |_b| {
            *effect_runs_clone.borrow_mut() += 1;
        });

        a.set(2);
        assert_eq!(*effect_runs.borrow(), 1);
    }

    #[test]
    fn test_computed_dependency_chain() {
        let a = signal(1);
        let b = signal(2);

        let sum = computed(move |_| a.get() + b.get());
        let product = computed(move |_| sum.get() * 2);

        assert_eq!(sum.get(), 3);
        assert_eq!(product.get(), 6);

        a.set(5);
        assert_eq!(sum.get(), 7);
        assert_eq!(product.get(), 14);

        b.set(3);
        assert_eq!(sum.get(), 8);
        assert_eq!(product.get(), 16);
    }

    #[test]
    fn test_batch_defers_effects() {
        let a = signal(1);
        let b = signal(2);
        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch_effect(move || {
            a.get();
            b.get();
            *effect_runs_clone.borrow_mut() += 1;
        });

        // Initial run
        assert_eq!(*effect_runs.borrow(), 1);

        // Multiple updates in batch should only trigger effect once
        batch(|| {
            a.set(10);
            b.set(20);
        });
        assert_eq!(*effect_runs.borrow(), 2);
    }

    #[test]
    fn test_batch_nested() {
        let a = signal(1);
        let b = signal(2);
        let c = signal(3);
        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch_effect(move || {
            a.get();
            b.get();
            c.get();
            *effect_runs_clone.borrow_mut() += 1;
        });

        // Initial run
        assert_eq!(*effect_runs.borrow(), 1);

        // Nested batches should still only trigger effect once at the end
        batch(|| {
            a.set(10);
            batch(|| {
                b.set(20);
                c.set(30);
            });
        });
        assert_eq!(*effect_runs.borrow(), 2);
    }

    #[test]
    fn test_batch_with_memo() {
        let a = signal(1);
        let b = signal(2);

        let sum = computed(move |_| a.get() + b.get());

        // Initial value
        assert_eq!(sum.get(), 3);

        // Update in batch
        batch(|| {
            a.set(10);
            b.set(20);
            // Memo should not be recalculated yet during batch
        });

        // After batch, memo should reflect new values
        assert_eq!(sum.get(), 30);
    }

    #[test]
    fn test_nested_watch_immediate() {
        let a = signal(0);
        let b = computed(move |_| a.get() + 1);

        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        watch_immediate(b, move |_| {
            b.get();
            *effect_runs_clone.borrow_mut() += 1;
        });
    }

    #[test]
    fn test_force_trigger() {
        let count = signal(0);
        let effect_runs = Rc::new(RefCell::new(0));
        let effect_runs_clone = effect_runs.clone();

        let effect = watch_effect(move || {
            count.get();
            *effect_runs_clone.borrow_mut() += 1;
        });

        // Initial run
        assert_eq!(*effect_runs.borrow(), 1);

        // Force trigger should run effect even if dependencies haven't changed
        effect.force_trigger();
        assert_eq!(*effect_runs.borrow(), 2);

        // Update should also trigger effect
        count.set(1);
        assert_eq!(*effect_runs.borrow(), 3);
    }

    #[test]
    fn test_cleanup_on_rerun() {
        let count = signal(0);
        let cleanup_runs = Rc::new(RefCell::new(0));
        let cleanup_runs_clone = cleanup_runs.clone();

        watch_effect(move || {
            count.get();
            let cleanup_clone = cleanup_runs_clone.clone();
            on_cleanup(move || {
                *cleanup_clone.borrow_mut() += 1;
            });
        });

        // Initial run - cleanup not called yet
        assert_eq!(*cleanup_runs.borrow(), 0);

        // Trigger re-run - cleanup should be called
        count.set(1);
        assert_eq!(*cleanup_runs.borrow(), 1);

        // Another re-run
        count.set(2);
        assert_eq!(*cleanup_runs.borrow(), 2);
    }

    #[test]
    fn test_cleanup_on_dispose() {
        let count = signal(0);
        let cleanup_runs = Rc::new(RefCell::new(0));
        let cleanup_runs_clone = cleanup_runs.clone();

        let effect = watch_effect(move || {
            count.get();
            let cleanup_runs_clone = cleanup_runs_clone.clone();
            on_cleanup(move || {
                *cleanup_runs_clone.borrow_mut() += 1;
            });
        });

        // Initial run - cleanup not called yet
        assert_eq!(*cleanup_runs.borrow(), 0);

        // Dispose effect - cleanup should be called
        effect.dispose();
        assert_eq!(*cleanup_runs.borrow(), 1);

        // Update signal - cleanup should not be called again
        count.set(1);
        assert_eq!(*cleanup_runs.borrow(), 1);
    }

    #[test]
    fn test_cleanup_with_computed() {
        let count = signal(1);
        let doubled = computed(move |_| count.get() * 2);
        let cleanup_runs = Rc::new(RefCell::new(0));
        let cleanup_runs_clone = cleanup_runs.clone();

        watch_effect(move || {
            doubled.get();
            let cleanup_runs_clone = cleanup_runs_clone.clone();
            on_cleanup(move || {
                *cleanup_runs_clone.borrow_mut() += 1;
            });
        });

        // Initial run
        assert_eq!(*cleanup_runs.borrow(), 0);

        // Update signal - cleanup should run before re-run
        count.set(2);
        assert_eq!(*cleanup_runs.borrow(), 1);

        // Another update
        count.set(3);
        assert_eq!(*cleanup_runs.borrow(), 2);
    }

    #[test]
    fn test_cleanup_with_resources() {
        struct Resource {
            cleaned_up: Rc<Cell<bool>>,
        }

        impl Resource {
            fn new(cleaned_up: Rc<Cell<bool>>) -> Self {
                Self { cleaned_up }
            }

            fn cleanup(&mut self) {
                self.cleaned_up.set(true);
            }
        }

        let count = signal(0);
        let cleaned_up = Rc::new(Cell::new(false));
        let cleaned_up_clone = cleaned_up.clone();

        watch_effect(move || {
            let _ = count.get();
            let mut resource = Resource::new(cleaned_up_clone.clone());
            on_cleanup(move || {
                resource.cleanup();
            });
        });

        // Initial run
        assert!(!cleaned_up.get());

        // Trigger re-run - resource should be cleaned up
        count.set(1);
        assert!(cleaned_up.get());
    }

    #[test]
    fn test_cleanup_replacement() {
        let count = signal(0);
        let cleanup_values = Rc::new(RefCell::new(Vec::new()));
        let cleanup_values_clone = cleanup_values.clone();

        watch_effect(move || {
            let current = count.get();
            let values = cleanup_values_clone.clone();
            on_cleanup(move || {
                values.borrow_mut().push(current);
            });
        });

        // Initial run
        assert_eq!(*cleanup_values.borrow(), Vec::<i32>::new());

        // Each re-run should call the previous cleanup with the old value
        count.set(1);
        assert_eq!(*cleanup_values.borrow(), vec![0]);

        count.set(2);
        assert_eq!(*cleanup_values.borrow(), vec![0, 1]);

        count.set(3);
        assert_eq!(*cleanup_values.borrow(), vec![0, 1, 2]);
    }

    #[test]
    fn test_reaction() {
        let count = signal(0);
        let reaction_runs = Rc::new(RefCell::new(0));
        let reaction_runs_clone = reaction_runs.clone();

        let reaction = create_reaction(move || {
            *reaction_runs_clone.borrow_mut() += 1;
        });

        reaction.track(|| {
            count.get();
        });

        assert_eq!(*reaction_runs.borrow(), 0);

        count.set(1);
        assert_eq!(*reaction_runs.borrow(), 1);

        // Tracking the same reaction again should not cause it to run
        count.set(2);
        assert_eq!(*reaction_runs.borrow(), 1);

        reaction.track(|| {
            count.get();
        });
        count.set(3);
        assert_eq!(*reaction_runs.borrow(), 2);
    }

    #[test]
    fn computed_recomputes_only_when_read() {
        let source = signal(1);
        let runs = Rc::new(Cell::new(0));
        let derived = computed({
            let runs = runs.clone();
            move |_| {
                runs.set(runs.get() + 1);
                source.get() * 2
            }
        });
        assert_eq!(runs.get(), 1);
        source.set(2);
        source.set(3);
        source.set(4);
        // Nobody read it: no work.
        assert_eq!(runs.get(), 1);
        assert_eq!(derived.get(), 8);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn effect_reruns_when_a_nested_effect_changes_what_it_read() {
        let x = signal(0);
        let y = signal(0);
        let seen = Rc::new(RefCell::new(Vec::new()));
        // F turns a change of y into a change of x.
        watch_effect(move || {
            let v = y.get();
            if v > 0 {
                x.set(v * 10);
            }
        });
        // E reads x, then sets y, which runs F inside E's run.
        watch_effect({
            let seen = seen.clone();
            move || {
                seen.borrow_mut().push(x.get());
                if y.get_untracked() == 0 {
                    y.set(1);
                }
            }
        });
        // E's first run saw x = 0 before F changed it, so E ran again.
        assert_eq!(*seen.borrow(), vec![0, 10]);
    }

    #[test]
    fn effect_writing_what_it_read_does_not_loop() {
        let x = signal(0);
        let runs = Rc::new(Cell::new(0));
        watch_effect({
            let runs = runs.clone();
            move || {
                runs.set(runs.get() + 1);
                let value = x.get();
                if value < 3 {
                    x.set(value + 1);
                }
            }
        });
        assert_eq!(runs.get(), 1);
        assert_eq!(x.get(), 1);
    }

    #[test]
    fn watching_a_disposed_signal_leaves_nothing_behind() {
        use crate::runtime::resource_counts;
        use std::panic::{AssertUnwindSafe, catch_unwind};

        let owner = OwnedScope::new();
        owner.run(|| {
            let source = signal(0);
            source.dispose();
            let before = resource_counts();
            assert!(catch_unwind(AssertUnwindSafe(|| watch(*source, |_| {}))).is_err());
            assert!(catch_unwind(AssertUnwindSafe(|| watch_immediate(*source, |_| {}))).is_err());
            assert_eq!(resource_counts(), before);
        });
    }

    #[test]
    fn subscribers_keep_their_order_after_others_unsubscribe() {
        let source = signal(0);
        let order = Rc::new(RefCell::new(Vec::new()));
        let effects: Vec<_> = (0..40)
            .map(|index| {
                let order = order.clone();
                watch(*source, move |_| order.borrow_mut().push(index))
            })
            .collect();
        source.set(1);
        assert_eq!(*order.borrow(), (0..40).collect::<Vec<_>>());
        // Down to the inline list and back, through compactions on the way.
        for (index, effect) in effects.iter().enumerate() {
            if index % 3 != 0 || index > 20 {
                effect.dispose();
            }
        }
        order.borrow_mut().clear();
        source.set(2);
        assert_eq!(*order.borrow(), [0, 3, 6, 9, 12, 15, 18]);
        for index in 40..50 {
            let order = order.clone();
            watch(*source, move |_| order.borrow_mut().push(index));
        }
        effects[3].dispose();
        order.borrow_mut().clear();
        source.set(3);
        let expected: Vec<_> = [0, 6, 9, 12, 15, 18].into_iter().chain(40..50).collect();
        assert_eq!(*order.borrow(), expected);
    }
}
