//! Reactive primitives and a foreground executor for mue applications.
//!
//! Signals, derived values, effects, and context are managed by a thread-local
//! reactive runtime. Non-owning handles are confined to that runtime thread; use
//! [`OwnedScope`] to control resource lifetime.
//!
//! # Foreground tasks
//!
//! [`task::spawn`] schedules a non-`Send` future on the current thread. The
//! host drives future polling with [`task::tick`], typically once per frame.
//! Dropping a [`Task`] requests cancellation. [`Task::detach`] leaves execution
//! with the executor. Wrap an operation in [`scope_future`] when it needs an
//! operation-local owner or inherited context.
//!
//! ```
//! use mue_core::task::{block_on, spawn};
//!
//! let task = spawn(async { 6 * 7 });
//! assert_eq!(block_on(task), 42);
//! ```
//!
//! # Reactive lifetimes
//!
//! Resources created under an attached [`scope::Scope`] are disposed with that
//! scope. A detached [`OwnedScope`] provides explicit RAII ownership.
//! [`ScopedFuture`] owns resources created while its inner future is polled and
//! disposes them on completion or drop. Handles returned from a disposed scope
//! do not keep its resources alive.
//!
//! See [`scope`], [`signal`], [`effect`], and [`task`] for their respective
//! lifecycle and scheduling contracts.

#[doc(hidden)]
pub mod arena;
mod disposable;
pub mod effect;
pub mod local;
pub mod prelude;
pub mod prop;
pub mod runtime;
pub mod scope;
pub mod signal;
mod subscribers;
pub mod task;

pub use disposable::{Disposable, Owned};
pub use runtime::batch;
pub use scope::{OwnedScope, ScopedFuture, scope_future};
pub use task::{
    BlockingTask, Elapsed, ExecutorClosed, FallibleTask, JoinSet, Task, block_on,
    block_with_timeout, next_timer_deadline, sleep, spawn, spawn_blocking, timeout, try_spawn,
};
pub mod units;
pub mod update_context;
pub use units::{FontSize, Size};

/// A reactive string: `format!` that runs again when a signal it reads
/// changes, as a `Prop<Rc<str>>` for text and labels.
///
/// Signals, read signals, and props format as their current value, so they
/// can be named inline:
///
/// ```
/// use mue_core::{prelude::*, rstr};
///
/// let count = signal(3);
/// let label = rstr!("{count} items");
/// assert_eq!(&*label.get_clone(), "3 items");
/// count.set(4);
/// assert_eq!(&*label.get_clone(), "4 items");
/// ```
#[macro_export]
macro_rules! rstr {
    ($($arg:tt)*) => {
        $crate::prop::Prop::<::std::rc::Rc<str>>::from($crate::effect::computed(move |_| {
            ::std::rc::Rc::<str>::from(::std::format!($($arg)*))
        }))
    };
}
