use std::{
    mem::ManuallyDrop,
    ops::{Deref, DerefMut},
    ptr,
};

pub trait Disposable {
    fn dispose(&self);

    /// Take ownership: the returned guard disposes the value when dropped.
    fn owned(self) -> Owned<Self>
    where
        Self: Sized,
    {
        Owned(self)
    }
}

/// Disposes the value it holds when dropped. Create one with
/// [`Disposable::owned`] or `From`.
#[derive(Debug)]
#[repr(transparent)]
pub struct Owned<T: Disposable>(T);

impl<T: Disposable> Owned<T> {
    /// Hand the value to a new owner without disposing it. That owner must
    /// dispose it, or give it to something that will.
    pub fn into_inner(self) -> T {
        let this = ManuallyDrop::new(self);
        // SAFETY: `this` is never used or dropped again, so the value moves out once.
        unsafe { ptr::read(&this.0) }
    }
}

impl<T: Disposable> From<T> for Owned<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T: Disposable> Deref for Owned<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: Disposable> DerefMut for Owned<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T: Disposable> Drop for Owned<T> {
    fn drop(&mut self) {
        self.0.dispose();
    }
}
