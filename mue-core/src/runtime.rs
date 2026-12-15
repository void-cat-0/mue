use std::{
    cell::{Cell, RefCell, RefMut},
    mem,
};

use crate::local::AccessError;

use slotmap::Key;

use crate::arena::Arena;

use crate::{
    effect::{
        CleanupCallback, Dependencies, DependencyList, EffectCallback, EffectId, EffectInner,
        EffectState,
    },
    scope::{ScopeId, ScopeInner},
    signal::{SignalId, SignalInner, Value},
    update_context::UpdateContext,
};

crate::local! {
    static RUNTIME: Runtime = Runtime::new();
}

/// Each tracked read and the change count right after it, for all runs in
/// progress: a nested run appends after the run it is nested in and removes
/// its part when it ends.
type ReadLog = Vec<(SignalId, u64)>;

/// The capacity an empty read log keeps between runs, about 16 KiB.
const KEPT_READS: usize = 1024;

struct DependencyTracker {
    dependencies: DependencyList,
    index: usize,
    new_dependencies: DependencyList,
    /// The change count when the run began.
    started: u64,
    /// Where this run's reads begin in the runtime's read log.
    reads_from: usize,
}

impl DependencyTracker {
    pub fn new(dependencies: DependencyList, reads_from: usize) -> Self {
        Self {
            dependencies,
            index: 0,
            new_dependencies: DependencyList::new(),
            started: change_count(),
            reads_from,
        }
    }

    pub fn push(&mut self, signal_id: SignalId) {
        if self.new_dependencies.is_empty() && self.dependencies.get(self.index) == Some(&signal_id)
        {
            self.index += 1;
        } else {
            self.new_dependencies.push(signal_id);
        }
    }

    /// Whether a value this run read was changed afterwards by someone else
    /// (another effect running nested in this one): the run saw a stale value.
    fn read_stale(
        &self,
        effect: EffectId,
        signals: &Arena<SignalId, SignalInner>,
        reads: &ReadLog,
    ) -> bool {
        self.started != change_count()
            && reads[self.reads_from..].iter().any(|&(id, read_at)| {
                signals.get(id).is_some_and(|signal| {
                    signal.changed_at > read_at && signal.changed_by != Some(effect)
                })
            })
    }
}

/// Restores the runtime stack and the temporarily removed effect data when the run ends.
struct EffectRun<'a> {
    runtime: &'a Runtime,
    effect_id: EffectId,
    signal_id: SignalId,
    previous_effect: Option<EffectId>,
    previous_running: Option<EffectId>,
    previous_tracker: Option<DependencyTracker>,
    callback: Option<EffectCallback>,
    value: Option<Value>,
    took_callback: bool,
}

impl Drop for EffectRun<'_> {
    fn drop(&mut self) {
        let rt = self.runtime;
        rt.current_effect.replace(self.previous_effect);
        rt.running.set(self.previous_running);
        let tracker = rt.tracker.replace(self.previous_tracker.take());
        let mut rerun = false;
        let mut reads = rt.reads.borrow_mut();

        // The callback may have disposed itself or its owning scope. Never
        // resurrect resources removed while their callback was executing.
        if self.took_callback
            && let Some(signal) = rt.signals.borrow_mut().get_mut(self.signal_id)
        {
            signal.value = self.value.take();
        }

        let mut effects = rt.effects.borrow_mut();
        let effect = effects.get_mut(self.effect_id);
        let mut signals = rt.signals.borrow_mut();
        if let Some(effect) = effect {
            if self.took_callback {
                effect.callback = self.callback.take();
            }
            effect.state = EffectState::Clean;
            if let Some(mut tracker) = tracker {
                rerun = tracker.read_stale(self.effect_id, &signals, &reads);
                end_reads(&mut reads, tracker.reads_from);
                for signal_id in tracker.dependencies.drain(tracker.index..) {
                    if let Some(signal) = signals.get_mut(signal_id) {
                        signal.subscribers.remove(&self.effect_id);
                    }
                }
                tracker.dependencies.retain(|id| signals.contains_key(*id));
                // Merge newly observed dependencies so the effect keeps every
                // subscription it established during this run.
                for signal_id in tracker.new_dependencies {
                    if let Some(signal) = signals.get_mut(signal_id) {
                        signal.subscribers.insert(self.effect_id);
                        if !tracker.dependencies.contains(&signal_id) {
                            tracker.dependencies.push(signal_id);
                        }
                    }
                }
                effect.dependencies = Dependencies::Dynamic(tracker.dependencies);
                effect.dependency_revision = effect.dependency_revision.wrapping_add(1);
            }
        } else if let Some(tracker) = tracker {
            end_reads(&mut reads, tracker.reads_from);
            for signal_id in tracker.dependencies.iter().chain(&tracker.new_dependencies) {
                if let Some(signal) = signals.get_mut(*signal_id) {
                    signal.subscribers.remove(&self.effect_id);
                }
            }
        }
        drop(reads);
        drop(signals);
        drop(effects);
        // A write that mark_stale ignored because this effect was still
        // running: run again with the new value.
        if rerun {
            rt.mark_stale(self.effect_id, EffectState::Dirty);
            rt.rerun_queued.set(true);
        }
    }
}

/// Remove a finished run's reads; an empty log keeps a bounded capacity.
fn end_reads(reads: &mut ReadLog, from: usize) {
    reads.truncate(from);
    if from == 0 {
        reads.shrink_to(KEPT_READS);
    }
}

/// The reactive runtime that manages all signals, memos, and effects.
///
/// It is dropped when its thread exits and frees everything left in it then,
/// without running effects or cleanups: a value dropped then that calls back
/// in finds no runtime, so disposals do nothing and `untracked` runs directly.
pub(crate) struct Runtime {
    pub signals: RefCell<Arena<SignalId, SignalInner>>,
    pub effects: RefCell<Arena<EffectId, EffectInner>>,
    pub scopes: RefCell<Arena<ScopeId, ScopeInner>>,

    pub null_signal: SignalId,

    pub current_effect: RefCell<Option<EffectId>>,
    /// The effect whose callback is running, even inside `untracked`.
    running: Cell<Option<EffectId>>,
    /// A finished run queued itself to run again (see `read_stale`).
    rerun_queued: Cell<bool>,
    tracker: RefCell<Option<DependencyTracker>>,
    reads: RefCell<ReadLog>,

    batch_depth: Cell<usize>,
    pending_updates: RefCell<Vec<EffectId>>,
    /// The pending list being flushed, kept to reuse its allocation.
    flushing: RefCell<Vec<EffectId>>,
}

impl Runtime {
    fn new() -> Self {
        let signals = RefCell::new(Arena::with_key());
        let null_signal = signals.borrow_mut().insert(SignalInner::new(
            None,
            None,
            #[cfg(debug_assertions)]
            std::panic::Location::caller(),
        ));

        Self {
            signals,
            effects: RefCell::new(Arena::with_key()),
            scopes: RefCell::new(Arena::with_key()),

            null_signal,

            current_effect: RefCell::default(),
            running: Cell::new(None),
            rerun_queued: Cell::new(false),
            tracker: RefCell::default(),
            reads: RefCell::default(),

            batch_depth: Cell::new(0),
            pending_updates: RefCell::default(),
            flushing: RefCell::default(),
        }
    }

    pub fn with<R>(f: impl FnOnce(&Runtime) -> R) -> R {
        assert!(
            !crate::task::is_background_worker(),
            "reactive runtime is foreground-only; background tasks must return Send values"
        );
        RUNTIME.with(f)
    }
    pub fn try_with<R>(f: impl FnOnce(&Runtime) -> R) -> Result<R, AccessError> {
        assert!(
            !crate::task::is_background_worker(),
            "reactive runtime is foreground-only; background tasks must return Send values"
        );
        RUNTIME.try_with(f)
    }

    pub fn signal_mut(&self, signal_id: SignalId) -> RefMut<'_, SignalInner> {
        RefMut::map(self.signals.borrow_mut(), |arena| &mut arena[signal_id])
    }

    pub fn effect_mut(&self, effect_id: EffectId) -> RefMut<'_, EffectInner> {
        RefMut::map(self.effects.borrow_mut(), |arena| &mut arena[effect_id])
    }

    /// Runs `f` outside the current effect and tracker, as tasks run independently
    /// of any effect that drives or cancels them. As with `Scope::run`, panic
    /// recovery is not supported, but the caller's tracker, effect, and
    /// `UpdateContext` are restored on unwind, so a caught task panic cannot leave
    /// the executor's isolation state cleared.
    pub(crate) fn without_effect<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Restore<'a> {
            runtime: &'a Runtime,
            tracker: Option<DependencyTracker>,
            effect: Option<EffectId>,
            context: Option<UpdateContext>,
        }

        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.runtime.current_effect.replace(self.effect.take());
                self.runtime.tracker.replace(self.tracker.take());
                if let Some(context) = self.context.take() {
                    crate::update_context::restore(context);
                }
            }
        }

        let previous_tracker = self.tracker.replace(None);
        let previous_effect = self.current_effect.replace(None);
        let previous_context = crate::update_context::take();
        let restore = Restore {
            runtime: self,
            tracker: previous_tracker,
            effect: previous_effect,
            context: previous_context,
        };
        let result = f();
        drop(restore);
        result
    }

    pub fn track(&self, signal_id: SignalId) {
        if let Some(tracker) = self.tracker.borrow_mut().as_mut() {
            tracker.push(signal_id);
            self.reads.borrow_mut().push((signal_id, change_count()));
        }
    }

    pub fn on_update(&self, signal_id: SignalId) {
        let now = CHANGES.with(|changes| {
            changes.set(changes.get().wrapping_add(1));
            changes.get()
        });
        let mut signal = self.signal_mut(signal_id);
        signal.revision = signal.revision.wrapping_add(1);
        signal.changed_at = now;
        signal.changed_by = self.running.get();
        let subscribers = mem::take(&mut signal.subscribers);
        drop(signal);
        for effect_id in subscribers.iter() {
            self.mark_stale(*effect_id, EffectState::Dirty);
        }
        let mut signal = self.signal_mut(signal_id);
        let added = mem::replace(&mut signal.subscribers, subscribers);
        signal.subscribers.extend(added);
        drop(signal);

        if self.batch_depth.get() == 0 {
            self.flush_updates();
        }
    }

    pub fn update(&self, effect_id: EffectId) {
        self.update_inner(effect_id, Option::<fn()>::None);
    }
    pub fn update_with<R>(&self, effect_id: EffectId, track_fn: impl FnOnce() -> R) -> R {
        self.update_inner(effect_id, Some(track_fn)).unwrap()
    }

    fn update_inner<R>(
        &self,
        effect_id: EffectId,
        track_fn: Option<impl FnOnce() -> R>,
    ) -> Option<R> {
        if effect_id.is_null() {
            return None;
        }

        let mut effect = self.effect_mut(effect_id);
        let cleanups = mem::take(&mut effect.cleanups);
        drop(effect);
        for cleanup in cleanups {
            cleanup();
        }
        if !self.effects.borrow().contains_key(effect_id) {
            return None;
        }
        let mut effect = self.effect_mut(effect_id);
        let update_context = mem::take(&mut effect.update_context);

        let tracker = match &mut effect.dependencies {
            Dependencies::Static(_) => None,
            Dependencies::Dynamic(deps) => {
                let reads_from = self.reads.borrow().len();
                let tracker = DependencyTracker::new(mem::take(deps), reads_from);
                effect.dependency_revision = effect.dependency_revision.wrapping_add(1);
                Some(tracker)
            }
        };
        let prev_tracker = self.tracker.replace(tracker);

        let prev_effect = self.current_effect.replace(Some(effect_id));

        let signal_id = effect.signal;

        let took_callback = track_fn.is_none();
        let callback = if took_callback {
            effect.callback.take()
        } else {
            None
        };
        drop(effect);
        let previous_running = self.running.replace(Some(effect_id));
        let mut run = EffectRun {
            runtime: self,
            effect_id,
            signal_id,
            previous_effect: prev_effect,
            previous_running,
            previous_tracker: prev_tracker,
            callback,
            value: None,
            took_callback,
        };
        let mut result = None;
        let updated = if let Some(track_fn) = track_fn {
            result = Some(track_fn());
            false
        } else {
            run.value = self.signal_mut(signal_id).value.take();
            update_context.run(|| run.callback.as_mut().unwrap()(&mut run.value))
        };
        drop(run);
        if self.rerun_queued.replace(false) && self.batch_depth.get() == 0 {
            self.flush_updates();
        }

        if updated && self.signals.borrow().contains_key(signal_id) {
            update_context.run(|| self.on_update(signal_id));
        }

        result
    }

    pub fn update_effect_if_necessary(&self, effect_id: EffectId) {
        if effect_id.is_null() {
            return;
        }
        let mut index = 0;
        loop {
            let (dependency, revision) = {
                let effects = self.effects.borrow();
                let Some(effect) = effects.get(effect_id) else {
                    return;
                };
                match effect.state {
                    EffectState::Clean => return,
                    EffectState::Dirty => {
                        drop(effects);
                        self.update(effect_id);
                        return;
                    }
                    EffectState::Check => {}
                }
                (
                    effect.dependencies.get(index).copied(),
                    effect.dependency_revision,
                )
            };
            let Some(dependency) = dependency else {
                if let Some(effect) = self.effects.borrow_mut().get_mut(effect_id)
                    && effect.state == EffectState::Check
                {
                    effect.state = EffectState::Clean;
                }
                return;
            };
            // No arena borrow crosses recursive updates or user callbacks.
            let parent = self
                .signals
                .borrow()
                .get(dependency)
                .and_then(|signal| signal.effect);
            if let Some(parent) = parent {
                self.update_effect_if_necessary(parent);
            }
            let effects = self.effects.borrow();
            let Some(effect) = effects.get(effect_id) else {
                return;
            };
            // Disposal can remove dependencies before the current position;
            // nested reruns can replace the entire list. Recheck the new list.
            if effect.dependency_revision != revision {
                index = 0;
            } else {
                index += 1;
            }
        }
    }

    pub fn update_signal_if_necessary(&self, signal_id: SignalId) {
        let effect_id = self.signal_mut(signal_id).effect;
        if let Some(effect_id) = effect_id {
            self.update_effect_if_necessary(effect_id);
        }
    }

    fn mark_stale(&self, effect_id: EffectId, state: EffectState) {
        let mut effect = self.effect_mut(effect_id);
        effect.update_context = crate::update_context::UpdateContext::current();
        if effect.state >= state {
            return;
        }

        let old_state = mem::replace(&mut effect.state, state);
        if old_state != EffectState::Clean {
            return;
        }
        let signal = effect.signal;
        drop(effect);
        // Only effects run on their own: a computed value updates when read,
        // so one nobody reads costs nothing when its inputs change.
        if signal == self.null_signal {
            self.pending_updates.borrow_mut().push(effect_id);
            return;
        }

        let subscribers = mem::take(&mut self.signal_mut(signal).subscribers);
        for subscriber in subscribers.iter() {
            self.mark_stale(*subscriber, EffectState::Check);
        }
        self.signal_mut(signal).subscribers = subscribers;
    }

    fn flush_updates(&self) {
        loop {
            // Swap the queue with the reused list instead of allocating one.
            let mut pending = mem::take(&mut *self.flushing.borrow_mut());
            mem::swap(&mut pending, &mut *self.pending_updates.borrow_mut());
            if pending.is_empty() {
                *self.flushing.borrow_mut() = pending;
                break;
            }
            for &effect_id in &pending {
                self.update_effect_if_necessary(effect_id);
            }
            pending.clear();
            *self.flushing.borrow_mut() = pending;
        }
    }

    pub fn batch(&self, f: impl FnOnce()) {
        let depth = self.batch_depth.get();
        self.batch_depth.set(depth + 1);
        f();

        if depth == 0 {
            self.flush_updates();
        }
        self.batch_depth.set(depth);
    }

    pub(crate) fn begin_scope_disposal(&self, root: ScopeId) -> Option<Vec<ScopeId>> {
        let mut scopes = self.scopes.borrow_mut();
        if scopes.get(root)?.disposing {
            return None;
        }
        let mut scope_ids = vec![root];
        let mut index = 0;
        while index < scope_ids.len() {
            if let Some(scope) = scopes.get(scope_ids[index]) {
                scope_ids.extend(scope.subscopes.iter().copied());
            }
            index += 1;
        }
        for scope_id in &scope_ids {
            if let Some(scope) = scopes.get_mut(*scope_id) {
                scope.disposing = true;
            }
        }
        Some(scope_ids)
    }

    /// Stop every effect and computed producer the scope tree owns: remove it,
    /// unsubscribe it, and unlink computed outputs, which keep their cached
    /// values. Returns their cleanups with the owning scope, and the removed
    /// effects for the caller to drop after the cleanups ran.
    pub(crate) fn stop_scope_tree(
        &self,
        scope_ids: &[ScopeId],
    ) -> (Vec<(ScopeId, CleanupCallback)>, Vec<EffectInner>) {
        let scopes = self.scopes.borrow();
        let mut signals = self.signals.borrow_mut();
        let mut effects = self.effects.borrow_mut();
        let mut cleanups = Vec::new();
        let mut stopped = Vec::new();
        for scope_id in scope_ids {
            let Some(scope) = scopes.get(*scope_id) else {
                continue;
            };
            let producers: Vec<_> = scope
                .signals
                .iter()
                .filter_map(|id| signals.get_mut(*id)?.effect.take())
                .collect();
            for effect_id in scope.effects.iter().copied().chain(producers) {
                let Some(mut effect) = effects.remove(effect_id) else {
                    continue;
                };
                for signal_id in &*effect.dependencies {
                    if let Some(signal) = signals.get_mut(*signal_id) {
                        signal.subscribers.remove(&effect_id);
                    }
                }
                let owned = effect.cleanups.drain(..);
                cleanups.extend(owned.map(|cleanup| (*scope_id, cleanup)));
                stopped.push(effect);
            }
        }
        (cleanups, stopped)
    }

    pub(crate) fn assert_resource_creation_allowed(&self) {
        crate::scope::current_scope().assert_not_disposing();
    }

    pub(crate) fn assert_scope_not_disposing(&self, scope_id: ScopeId) {
        assert!(
            self.scopes
                .borrow()
                .get(scope_id)
                .is_some_and(|scope| !scope.disposing),
            "Cannot create reactive resources in a disposing scope"
        );
    }

    /// Dispose a signal, removing it and cleaning up all dependencies.
    pub fn dispose_signal(&self, signal_id: SignalId) {
        // Don't dispose the null signal
        if signal_id == self.null_signal {
            return;
        }

        let Some(mut signal) = self.signals.borrow_mut().remove(signal_id) else {
            return;
        };

        // Remove this signal from all effects that depend on it
        let subscribers = mem::take(&mut signal.subscribers);
        for &effect_id in subscribers.iter() {
            if let Some(effect) = self.effects.borrow_mut().get_mut(effect_id) {
                // Remove signal from effect's dependencies
                if let Dependencies::Dynamic(deps) = &mut effect.dependencies {
                    let previous_len = deps.len();
                    deps.retain(|&mut id| id != signal_id);
                    if deps.len() != previous_len {
                        effect.dependency_revision = effect.dependency_revision.wrapping_add(1);
                    }
                }
            }
        }

        // If there's an effect associated with this signal (computed), dispose it too
        if let Some(effect_id) = signal.effect {
            self.dispose_effect(effect_id);
        }
    }

    /// Dispose an effect, removing it and cleaning up all dependencies.
    pub fn dispose_effect(&self, effect_id: EffectId) {
        let Some(mut effect) = self.effects.borrow_mut().remove(effect_id) else {
            return;
        };

        // Execute cleanup before disposing
        effect.cleanup();

        // Remove this effect from all signals it depends on
        for signal_id in &*effect.dependencies {
            if let Some(signal) = self.signals.borrow_mut().get_mut(*signal_id) {
                signal.subscribers.remove(&effect_id);
            }
        }

        self.dispose_signal(effect.signal);
    }
}

pub fn batch(f: impl FnOnce()) {
    Runtime::with(|rt| rt.batch(f))
}

crate::local! {
    static CHANGES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A counter of signal changes on this thread: it grows whenever a signal
/// takes a new value (sets of an equal value do not count). Compare two
/// readings to learn whether anything reactive changed in between, for
/// example to skip work that only depends on signals.
pub fn change_count() -> u64 {
    CHANGES.with(std::cell::Cell::get)
}

/// Give back the storage of reactive resources that are gone: after a
/// large tree was disposed, the arenas of signals, effects, and scopes are
/// cut down to what is still alive. Cheap when nothing is sparse; hosts call
/// it between frames (mue's `App` does).
pub fn shrink_storage() {
    let _ = Runtime::try_with(|rt| {
        fn shrink<K: Key, V>(arena: &RefCell<Arena<K, V>>) {
            if let Ok(mut arena) = arena.try_borrow_mut()
                && arena.is_sparse()
            {
                arena.shrink();
            }
        }
        shrink(&rt.signals);
        shrink(&rt.effects);
        shrink(&rt.scopes);
    });
}

/// Live arena entry counts for current-thread lifecycle instrumentation.
/// This reports live entries, not cumulative allocations or memory usage.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResourceCounts {
    pub scopes: usize,
    /// Includes the runtime's permanent null signal.
    pub signals: usize,
    pub effects: usize,
}

/// Snapshot current-thread reactive resources, including the null signal.
/// Compare snapshots on the same thread to measure creation and cleanup.
#[doc(hidden)]
pub fn resource_counts() -> ResourceCounts {
    Runtime::with(|rt| ResourceCounts {
        scopes: rt.scopes.borrow().len(),
        signals: rt.signals.borrow().len(),
        effects: rt.effects.borrow().len(),
    })
}

#[cfg(debug_assertions)]
pub fn debug() {
    crate::runtime::Runtime::with(|rt| {
        let signals = rt.signals.borrow();
        eprintln!("Signals: {}", signals.len());
        for signal in signals.values() {
            eprintln!("  {}", signal.location);
        }

        let effects = rt.effects.borrow();
        eprintln!("Effects: {}", effects.len());
        for effect in effects.values() {
            eprintln!("  {}", effect.location);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use std::{
        panic::{AssertUnwindSafe, catch_unwind},
        rc::Rc,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    #[test]
    fn thread_exit_frees_the_graph_without_running_cleanups() {
        // Values left in the runtime may call back into it from their
        // destructors while the thread drops it.
        struct CallsBack(Arc<AtomicUsize>);
        impl PartialEq for CallsBack {
            fn eq(&self, _: &Self) -> bool {
                false
            }
        }
        impl Drop for CallsBack {
            fn drop(&mut self) {
                crate::effect::untracked(|| ());
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let dropped = Arc::new(AtomicUsize::new(0));
        let cleaned = Arc::new(AtomicUsize::new(0));
        let (in_effect, in_signal, cleanup) = (dropped.clone(), dropped.clone(), cleaned.clone());
        std::thread::spawn(move || {
            let held = CallsBack(in_effect);
            let value = signal(CallsBack(in_signal));
            let owner = crate::scope::Scope::new_detached();
            owner.run(move || {
                watch_effect(move || {
                    let _ = &held;
                    value.track();
                    let cleanup = cleanup.clone();
                    on_cleanup(move || {
                        cleanup.fetch_add(1, Ordering::SeqCst);
                    });
                });
            });
            // Owned by nothing when the thread's runtime is dropped.
        })
        .join()
        .expect("no panic during thread exit");
        assert_eq!(dropped.load(Ordering::SeqCst), 2, "the effect and the signal value are freed");
        assert_eq!(cleaned.load(Ordering::SeqCst), 0, "no cleanup runs at thread exit");
    }

    #[test]
    fn change_count_counts_only_real_changes() {
        let owner = crate::scope::OwnedScope::new();
        owner.run(|| {
            let value = signal(1);
            let start = change_count();
            value.set(1);
            assert_eq!(change_count(), start, "an equal value is not a change");
            value.set(2);
            assert_eq!(change_count(), start + 1);
        });
    }

    fn assert_context_restored() {
        Runtime::with(|rt| {
            assert_eq!(rt.batch_depth.get(), 0);
            assert!(rt.current_effect.borrow().is_none());
            assert!(rt.tracker.borrow().is_none());
            assert!(rt.reads.borrow().is_empty());
        });
    }

    #[test]
    fn check_restarts_after_upstream_removes_multiple_earlier_dependencies() {
        let baseline = resource_counts();
        let owner = OwnedScope::new();
        owner.run(|| {
            let first = signal(0);
            let second = signal(0);
            let source = signal(0);
            let armed = Rc::new(Cell::new(false));
            let parent = computed({
                let armed = armed.clone();
                move |_| {
                    source.get();
                    if armed.get() {
                        first.dispose();
                        second.dispose();
                    }
                    0
                }
            });
            let tail_runs = Rc::new(Cell::new(0));
            let tail = computed({
                let runs = tail_runs.clone();
                move |_| {
                    source.get();
                    runs.set(runs.get() + 1);
                    0
                }
            });
            let child_runs = Rc::new(Cell::new(0));
            let child = computed({
                let runs = child_runs.clone();
                move |_| {
                    runs.set(runs.get() + 1);
                    if !first.is_disposed() {
                        first.get();
                    }
                    if !second.is_disposed() {
                        second.get();
                    }
                    parent.get() + tail.get()
                }
            });
            armed.set(true);
            batch(|| {
                source.set(1);
                // Pull in dependency order before the pending queue can pick a parent.
                assert_eq!(child.get(), 0);
                assert_eq!(tail_runs.get(), 2);
                assert_eq!(child_runs.get(), 1);
            });
            assert!(first.is_disposed() && second.is_disposed());
            Runtime::with(|rt| {
                let id = rt.signal_mut(child.id).effect.unwrap();
                assert_eq!(&*rt.effect_mut(id).dependencies, &[parent.id, tail.id]);
            });
        });
        drop(owner);
        assert_eq!(resource_counts(), baseline);
    }

    #[test]
    fn check_returns_if_upstream_disposes_the_checking_effect() {
        let baseline = resource_counts();
        let owner = OwnedScope::new();
        owner.run(|| {
            let source = signal(0);
            let target = Rc::new(Cell::new(None::<ReadSignal<i32>>));
            let parent = computed({
                let target = target.clone();
                move |_| {
                    source.get();
                    if let Some(child) = target.get() {
                        child.dispose();
                    }
                    0
                }
            });
            let child = computed(move |_| parent.get());
            target.set(Some(child));
            batch(|| {
                source.set(1);
                Runtime::with(|rt| {
                    let id = rt.signal_mut(child.id).effect.unwrap();
                    rt.update_effect_if_necessary(id);
                });
                assert!(child.is_disposed());
            });
        });
        drop(owner);
        assert_eq!(resource_counts(), baseline);
    }

    #[test]
    fn check_respects_nested_rerun_and_replaced_dependencies() {
        let baseline = resource_counts();
        let owner = OwnedScope::new();
        owner.run(|| {
            let source = signal(0);
            let replacement = signal(7);
            let use_replacement = Rc::new(Cell::new(false));
            let target = Rc::new(Cell::new(None::<EffectId>));
            let parent = computed({
                let target = target.clone();
                let branch = use_replacement.clone();
                move |_| {
                    source.get();
                    if let Some(id) = target.get() {
                        branch.set(true);
                        Runtime::with(|rt| rt.update(id));
                    }
                    0
                }
            });
            let runs = Rc::new(Cell::new(0));
            let child = computed({
                let runs = runs.clone();
                move |_| {
                    runs.set(runs.get() + 1);
                    if use_replacement.get() {
                        replacement.get()
                    } else {
                        parent.get()
                    }
                }
            });
            Runtime::with(|rt| target.set(rt.signal_mut(child.id).effect));
            batch(|| {
                source.set(1);
                assert_eq!(child.get(), 7);
            });
            assert_eq!(runs.get(), 2);
            replacement.set(8);
            assert_eq!(child.get(), 8);
            assert_eq!(runs.get(), 3);
        });
        drop(owner);
        assert_eq!(resource_counts(), baseline);
    }

    #[test]
    fn resource_snapshot_counts_live_entries_and_returns_to_baseline() {
        let baseline = resource_counts();
        let owner = OwnedScope::new();
        owner.run(|| {
            let source = signal(1);
            let derived = computed(move |_| source.get() * 2);
            watch_effect(move || {
                derived.get();
            });
        });
        let live = resource_counts();
        assert_eq!(live.scopes - baseline.scopes, 1);
        assert_eq!(live.signals - baseline.signals, 2);
        assert_eq!(live.effects - baseline.effects, 2);
        drop(owner);
        assert_eq!(resource_counts(), baseline);
    }

    #[test]
    fn inner_failed_effect_restores_outer_effect_and_dependency_tracker() {
        let owner = OwnedScope::new();
        owner.run(|| {
            let source = signal(0);
            let runs = Rc::new(Cell::new(0));
            let cleanups = Rc::new(Cell::new(0));
            watch_effect({
                let runs = runs.clone();
                let cleanups = cleanups.clone();
                move || {
                    let outer = Runtime::with(|rt| *rt.current_effect.borrow());
                    assert!(
                        catch_unwind(AssertUnwindSafe(|| {
                            let failed = OwnedScope::new();
                            failed.run(|| {
                                computed::<i32>(move |_| {
                                    source.get();
                                    panic!("inner failed build");
                                });
                            });
                        }))
                        .is_err()
                    );
                    assert_eq!(Runtime::with(|rt| *rt.current_effect.borrow()), outer);
                    source.get();
                    let cleanups = cleanups.clone();
                    on_cleanup(move || cleanups.set(cleanups.get() + 1));
                    runs.set(runs.get() + 1);
                }
            });
            assert_eq!(runs.get(), 1);
            source.set(1);
            assert_eq!(runs.get(), 2);
            assert_eq!(cleanups.get(), 1);
            assert_context_restored();
            Runtime::with(|rt| assert_eq!(rt.signal_mut(source.id).subscribers.len(), 1));
        });
    }
}
