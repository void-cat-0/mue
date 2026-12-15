//! Thread-local values that fit Android and OpenHarmony's limit on thread-local keys.
//!
//! Rust on Android and OpenHarmony has no native thread-local storage: every
//! `std::thread_local!` static takes one POSIX key, and both platforms give a
//! process about 128 of them, some already used by the system. An app that
//! declares more crashes the first time it touches one past the limit.
//!
//! [`local!`](crate::local!) takes the same syntax as `std::thread_local!`.
//! On Android and OpenHarmony its values share a single key; elsewhere it is
//! `std::thread_local!` itself. Statics declared with it have the methods of
//! [`LocalKey`](std::thread::LocalKey) that mue uses: `with`, `try_with`,
//! and, for a `Cell` or a `RefCell`, `get`, `set`, `take`, `replace`,
//! `with_borrow`, and `with_borrow_mut`.
//!
//! ```
//! use std::cell::{Cell, RefCell};
//!
//! mue_core::local! {
//!     static COUNT: Cell<u32> = const { Cell::new(0) };
//!     static NAMES: RefCell<Vec<&'static str>> = RefCell::new(Vec::new());
//! }
//!
//! COUNT.set(COUNT.get() + 1);
//! NAMES.with_borrow_mut(|names| names.push("mue"));
//! assert_eq!(COUNT.get(), 1);
//! assert_eq!(NAMES.with_borrow(|names| names.len()), 1);
//! ```

#[cfg(not(any(target_os = "android", target_env = "ohos", mue_shared_tls)))]
mod imp {
    pub use std::thread::{AccessError, LocalKey as Key};

    /// Declares thread-local statics. On Android and OpenHarmony they share one
    /// key; see [the module](mod@crate::local).
    #[macro_export]
    macro_rules! local {
        ($($tt:tt)*) => { ::std::thread_local! { $($tt)* } };
    }
}

#[cfg(any(target_os = "android", target_env = "ohos", mue_shared_tls))]
mod imp {
    use std::{
        any::Any,
        cell::{Cell, RefCell, UnsafeCell},
        fmt,
        mem::ManuallyDrop,
        sync::atomic::{AtomicUsize, Ordering},
    };

    /// Declares thread-local statics. On Android and OpenHarmony they share one
    /// key; see [the module](mod@crate::local).
    #[macro_export]
    macro_rules! local {
        () => {};
        ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = const $init:block $(; $($rest:tt)*)?) => {
            $crate::local!($(#[$attr])* $vis static $name: $t = $init $(; $($rest)*)?);
        };
        ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr $(; $($rest:tt)*)?) => {
            $(#[$attr])*
            $vis static $name: $crate::local::Key<$t> = {
                fn init() -> $t {
                    $init
                }
                $crate::local::Key::new(init)
            };
            $($crate::local!($($rest)*);)?
        };
    }

    enum Slot {
        Empty,
        Live(Box<dyn Any>),
        /// Dropped while the thread ended; reading it fails, as in std.
        Destroyed,
    }

    /// Values of this thread, by key index. A value is boxed once and never
    /// moves, so a reference to it stays valid while the list grows. The
    /// list itself is never dropped by std: [`Teardown`] empties it one
    /// value at a time, so a value's destructor can still use the others.
    struct Slots {
        list: UnsafeCell<ManuallyDrop<Vec<Slot>>>,
        done: Cell<bool>,
    }

    std::thread_local! {
        static SLOTS: Slots = const {
            Slots { list: UnsafeCell::new(ManuallyDrop::new(Vec::new())), done: Cell::new(false) }
        };
        static TEARDOWN: Teardown = const { Teardown };
    }

    struct Teardown;

    impl Drop for Teardown {
        fn drop(&mut self) {
            let _ = SLOTS.try_with(|slots| {
                loop {
                    // SAFETY: the borrow ends before the value is dropped.
                    let list = unsafe { &mut *slots.list.get() };
                    let Some(slot) = list.iter_mut().rev().find(|slot| matches!(slot, Slot::Live(_))) else {
                        break;
                    };
                    drop(std::mem::replace(slot, Slot::Destroyed));
                }
                slots.done.set(true);
                // SAFETY: nothing reads the list once `done` is set.
                unsafe { ManuallyDrop::drop(&mut *slots.list.get()) };
            });
        }
    }

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    /// The value of a thread-local could not be reached: this thread is
    /// tearing down its thread-locals.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct AccessError;

    impl fmt::Display for AccessError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("already destroyed")
        }
    }

    impl std::error::Error for AccessError {}

    fn downcast<T: 'static>(value: &Box<dyn Any>) -> *const T {
        value.downcast_ref::<T>().expect("thread-local slot type")
    }

    /// A thread-local value declared with [`local!`](crate::local!).
    pub struct Key<T: 'static> {
        /// The slot index plus one; zero until first used.
        index: AtomicUsize,
        init: fn() -> T,
    }

    impl<T: 'static> Key<T> {
        #[doc(hidden)]
        pub const fn new(init: fn() -> T) -> Self {
            Self { index: AtomicUsize::new(0), init }
        }

        fn index(&self) -> usize {
            match self.index.load(Ordering::Relaxed) {
                0 => {
                    let next = NEXT.fetch_add(1, Ordering::Relaxed) + 1;
                    match self.index.compare_exchange(0, next, Ordering::Relaxed, Ordering::Relaxed) {
                        Ok(_) => next - 1,
                        Err(other) => other - 1,
                    }
                }
                index => index - 1,
            }
        }

        fn get_ptr(&'static self) -> Result<*const T, AccessError> {
            let index = self.index();
            let found = SLOTS
                .try_with(|slots| {
                    if slots.done.get() {
                        return Err(AccessError);
                    }
                    // SAFETY: no reference into the list outlives this
                    // closure; values are reached through their boxes.
                    let list = unsafe { &*slots.list.get() };
                    match list.get(index) {
                        Some(Slot::Live(value)) => Ok(Some(downcast::<T>(value))),
                        Some(Slot::Destroyed) => Err(AccessError),
                        _ => Ok(None),
                    }
                })
                .map_err(|_| AccessError)??;
            if let Some(ptr) = found {
                return Ok(ptr);
            }
            // The initializer may use other thread-locals, so it runs with
            // no borrow of the list.
            let value: Box<dyn Any> = Box::new((self.init)());
            let ptr = SLOTS
                .try_with(|slots| {
                    if slots.done.get() {
                        return Err(AccessError);
                    }
                    // SAFETY: as above; nothing else holds the list now.
                    let list = unsafe { &mut *slots.list.get() };
                    if list.len() <= index {
                        list.resize_with(index + 1, || Slot::Empty);
                    }
                    // An initializer that reached this key itself already
                    // filled the slot; that value wins.
                    match &list[index] {
                        Slot::Live(existing) => Ok(downcast::<T>(existing)),
                        Slot::Destroyed => Err(AccessError),
                        Slot::Empty => {
                            list[index] = Slot::Live(value);
                            let Slot::Live(value) = &list[index] else { unreachable!() };
                            Ok(downcast::<T>(value))
                        }
                    }
                })
                .map_err(|_| AccessError)??;
            // Register the teardown with the first value of this thread.
            let _ = TEARDOWN.try_with(|_| ());
            Ok(ptr)
        }

        /// Runs `f` with this thread's value, panicking while thread-locals
        /// are torn down.
        pub fn with<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
            self.try_with(f)
                .expect("cannot access a thread-local value during or after destruction")
        }

        /// Runs `f` with this thread's value, or fails while thread-locals
        /// are torn down.
        pub fn try_with<R>(&'static self, f: impl FnOnce(&T) -> R) -> Result<R, AccessError> {
            let ptr = self.get_ptr()?;
            // SAFETY: the value is boxed in this thread's list, which only
            // drops it when the thread ends.
            Ok(f(unsafe { &*ptr }))
        }
    }

    impl<T: 'static> Key<Cell<T>> {
        pub fn set(&'static self, value: T) {
            self.with(|cell| cell.set(value));
        }

        pub fn get(&'static self) -> T
        where
            T: Copy,
        {
            self.with(Cell::get)
        }

        pub fn take(&'static self) -> T
        where
            T: Default,
        {
            self.with(Cell::take)
        }

        pub fn replace(&'static self, value: T) -> T {
            self.with(|cell| cell.replace(value))
        }
    }

    impl<T: 'static> Key<RefCell<T>> {
        pub fn with_borrow<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
            self.with(|cell| f(&cell.borrow()))
        }

        pub fn with_borrow_mut<R>(&'static self, f: impl FnOnce(&mut T) -> R) -> R {
            self.with(|cell| f(&mut cell.borrow_mut()))
        }

        pub fn set(&'static self, value: T) {
            self.with(|cell| *cell.borrow_mut() = value);
        }

        pub fn take(&'static self) -> T
        where
            T: Default,
        {
            self.with(RefCell::take)
        }

        pub fn replace(&'static self, value: T) -> T {
            self.with(|cell| cell.replace(value))
        }
    }
}

pub use imp::{AccessError, Key};
