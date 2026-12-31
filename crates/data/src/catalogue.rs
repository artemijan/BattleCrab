//! Copy-on-write: a write never shows through another handle, and copying the
//! bundle only bumps refcounts.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub struct Catalogue<T: 'static>(Inner<T>);

enum Inner<T: 'static> {
    Owned(Arc<T>),
    #[cfg(any(test, feature = "test-support"))]
    Snapshot(&'static std::sync::LazyLock<T>),
}

impl<T> Catalogue<T> {
    pub fn new(value: T) -> Self {
        Self(Inner::Owned(Arc::new(value)))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn snapshot(cell: &'static std::sync::LazyLock<T>) -> Self {
        Self(Inner::Snapshot(cell))
    }
}

impl<T> From<T> for Catalogue<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T> Clone for Catalogue<T> {
    fn clone(&self) -> Self {
        match &self.0 {
            Inner::Owned(arc) => Self(Inner::Owned(Arc::clone(arc))),
            #[cfg(any(test, feature = "test-support"))]
            Inner::Snapshot(cell) => Self(Inner::Snapshot(cell)),
        }
    }
}

impl<T> Deref for Catalogue<T> {
    type Target = T;

    fn deref(&self) -> &T {
        match &self.0 {
            Inner::Owned(arc) => arc,
            #[cfg(any(test, feature = "test-support"))]
            Inner::Snapshot(cell) => cell,
        }
    }
}

impl<T: Clone> DerefMut for Catalogue<T> {
    fn deref_mut(&mut self) -> &mut T {
        #[cfg(any(test, feature = "test-support"))]
        if let Inner::Snapshot(cell) = self.0 {
            self.0 = Inner::Owned(Arc::new(T::clone(cell)));
        }
        match &mut self.0 {
            Inner::Owned(arc) => Arc::make_mut(arc),
            #[cfg(any(test, feature = "test-support"))]
            Inner::Snapshot(_) => unreachable!("replaced by an owned copy above"),
        }
    }
}

impl<T: Default> Default for Catalogue<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Catalogue<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        T::fmt(self, f)
    }
}
