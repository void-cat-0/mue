use std::{
    cell::{OnceCell, Ref, RefCell, RefMut},
    collections::BTreeMap,
    mem,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    thread::AccessError,
};

use ordered_float::NotNan;
use slotmap::SlotMap;
use taffy::TaffyTree;

use crate::{
    font::{FontsAlreadyInitialized, fontdb},
    hook::{CallbackList, NodeHooks},
    input::gesture::{Gesture, GestureId},
    layout::MeasureFn,
    node::{NodeId, NodeInner, text::FontState},
};

thread_local! {
    static RUNTIME: Runtime = Runtime::new();
    static TAFFY_EDITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts mutable accesses to the Taffy tree (style, children, and dirty
/// marks, and layout computation). Unchanged between two readings means the
/// tree was not touched in between.
pub(crate) fn taffy_edits() -> u64 {
    TAFFY_EDITS.get()
}

pub(crate) struct TimeoutKey {
    pub time: NotNan<f32>,
    pub aborted: Rc<AtomicBool>,
}

impl PartialEq for TimeoutKey {
    fn eq(&self, other: &Self) -> bool {
        self.time == other.time && Rc::ptr_eq(&self.aborted, &other.aborted)
    }
}
impl Eq for TimeoutKey {}

impl PartialOrd for TimeoutKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for TimeoutKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.time
            .cmp(&other.time)
            .then_with(|| Rc::as_ptr(&self.aborted).cmp(&Rc::as_ptr(&other.aborted)))
    }
}

#[repr(transparent)]
pub struct TimeoutHandle {
    aborted: Rc<AtomicBool>,
}

impl TimeoutHandle {
    pub fn cancel(&self) {
        self.aborted.store(true, Ordering::Relaxed);
    }
}

pub(crate) struct Runtime {
    pub taffy: RefCell<TaffyTree<Box<dyn MeasureFn>>>,
    pub nodes: RefCell<SlotMap<NodeId, NodeInner>>,

    fonts: OnceCell<RefCell<FontState>>,

    pub gestures: RefCell<SlotMap<GestureId, Option<Box<dyn Gesture>>>>,

    pub timeouts: RefCell<BTreeMap<TimeoutKey, Box<dyn FnOnce()>>>,
}

/// The runtime is dropped when its thread exits (closing the window ends the
/// main thread). Dropping the node tree then would run the cleanups of every
/// node, and those reach back into this half-destroyed runtime through
/// effects and hooks. Nothing they do matters while the thread is ending, so
/// the tree, gestures, and timers are leaked; the process reclaims them.
impl Drop for Runtime {
    fn drop(&mut self) {
        mem::forget(mem::take(self.nodes.get_mut()));
        mem::forget(mem::take(self.gestures.get_mut()));
        mem::forget(mem::take(self.timeouts.get_mut()));
        mem::forget(mem::replace(self.taffy.get_mut(), TaffyTree::new()));
    }
}

impl Runtime {
    fn new() -> Self {
        let mut taffy = TaffyTree::new();
        // Preserve fractional positions and widths during layout transitions.
        taffy.disable_rounding();
        Self {
            taffy: RefCell::new(taffy),
            nodes: RefCell::new(SlotMap::with_key()),

            fonts: OnceCell::new(),

            gestures: RefCell::new(SlotMap::with_key()),

            timeouts: RefCell::new(BTreeMap::new()),
        }
    }

    pub fn with<R>(f: impl FnOnce(&Runtime) -> R) -> R {
        RUNTIME.with(f)
    }
    pub fn try_with<R>(f: impl FnOnce(&Runtime) -> R) -> Result<R, AccessError> {
        RUNTIME.try_with(f)
    }

    pub fn with_taffy_mut<R>(f: impl FnOnce(&mut TaffyTree<Box<dyn MeasureFn>>) -> R) -> R {
        RUNTIME.with(|rt| f(&mut rt.taffy_mut()))
    }

    pub(crate) fn taffy_mut(&self) -> RefMut<'_, TaffyTree<Box<dyn MeasureFn>>> {
        TAFFY_EDITS.set(TAFFY_EDITS.get().wrapping_add(1));
        self.taffy
            .try_borrow_mut()
            .expect("cannot mutate a borrowed Taffy tree; MeasureFn must only read sizing inputs")
    }
    pub fn with_fonts_mut<R>(f: impl FnOnce(&mut FontState) -> R) -> R {
        RUNTIME.with(|rt| {
            let fonts = rt.fonts.get_or_init(|| RefCell::new(FontState::default()));
            f(&mut fonts.borrow_mut())
        })
    }

    /// Reads an already initialized font state without creating one.
    pub(crate) fn with_fonts<R>(f: impl FnOnce(&FontState) -> R) -> Option<R> {
        RUNTIME.with(|rt| rt.fonts.get().map(|fonts| f(&fonts.borrow())))
    }

    pub(crate) fn begin_text_render_pass() {
        RUNTIME.with(|rt| {
            if let Some(fonts) = rt.fonts.get() {
                fonts.borrow_mut().begin_render_pass();
            }
        });
    }

    pub(crate) fn end_text_render_pass() {
        RUNTIME.with(|rt| {
            if let Some(fonts) = rt.fonts.get() {
                fonts.borrow_mut().end_render_pass();
            }
        });
    }

    pub(crate) fn initialize_fonts(
        locale: String,
        db: fontdb::Database,
    ) -> Result<(), FontsAlreadyInitialized> {
        RUNTIME.with(|rt| {
            if rt.fonts.get().is_some() {
                return Err(FontsAlreadyInitialized);
            }
            rt.fonts
                .set(RefCell::new(FontState::with_locale_and_db(locale, db)))
                .map_err(|_| FontsAlreadyInitialized)
        })
    }

    pub fn invoke_hook<T: 'static>(
        &self,
        node_id: NodeId,
        hook_fn: impl Fn(&mut NodeHooks) -> &mut CallbackList<T>,
        arg: &T,
    ) {
        self.invoke_hook_while(node_id, hook_fn, arg, || true);
    }

    pub(crate) fn invoke_hook_while<T: 'static>(
        &self,
        node_id: NodeId,
        hook_fn: impl Fn(&mut NodeHooks) -> &mut CallbackList<T>,
        arg: &T,
        may_invoke: impl Fn() -> bool,
    ) {
        let mut hook = {
            let mut nodes = self.nodes.borrow_mut();
            let Some(node) = nodes.get_mut(node_id) else {
                return;
            };
            let hook = hook_fn(&mut node.hooks);
            // Most nodes have no callback for most hooks.
            if hook.is_empty() {
                return;
            }
            mem::take(hook)
        };
        hook.invoke_while(arg, &|| {
            may_invoke() && self.nodes.borrow().contains_key(node_id)
        });
        let mut nodes = self.nodes.borrow_mut();
        if let Some(node) = nodes.get_mut(node_id) {
            *hook_fn(&mut node.hooks) = hook;
        } else {
            drop(nodes);
            drop(hook);
        }
    }

    /// Keep the key reserved, but release arena borrows while user code runs.
    /// A callback may dispose its node and remove this slot; never resurrect it.
    pub(crate) fn invoke_gesture(&self, id: GestureId, callback: impl FnOnce(&mut dyn Gesture)) {
        let gesture = self
            .gestures
            .borrow_mut()
            .get_mut(id)
            .and_then(Option::take);
        if let Some(mut gesture) = gesture {
            callback(gesture.as_mut());
            let mut arena = self.gestures.borrow_mut();
            if let Some(slot) = arena.get_mut(id) {
                *slot = Some(gesture);
            } else {
                drop(arena);
                drop(gesture);
            }
        }
    }

    pub fn node(&self, id: NodeId) -> Ref<'_, NodeInner> {
        Ref::map(self.nodes.borrow(), |arena| &arena[id])
    }
}

pub fn get_time() -> f32 {
    macroquad::time::get_time() as f32
}

pub fn set_timeout(delay: f32, callback: impl FnOnce() + 'static) -> TimeoutHandle {
    Runtime::with(|rt| {
        let key = TimeoutKey {
            time: NotNan::new(get_time() + delay).unwrap(),
            aborted: Rc::default(),
        };
        let handle = TimeoutHandle {
            aborted: key.aborted.clone(),
        };
        rt.timeouts.borrow_mut().insert(key, Box::new(callback));
        handle
    })
}
