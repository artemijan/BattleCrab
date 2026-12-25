//! [`Catalogue`]: how [`GameData`](super::GameData) holds each parsed table.
//!
//! A catalogue is read far more than it is written: the server parses it once
//! at boot and replaces it only on a GM reload, and a test either reads the
//! shared dist parse or patches a row or two into it. Holding each one behind
//! a shared pointer with copy-on-write keeps the value semantics of a plain
//! field — a write never shows through another handle — while making a copy of
//! the bundle cost a refcount bump per table instead of a deep clone.
//!
//! Server cost: one extra pointer load per access (the table now lives behind
//! an `Arc` rather than inline in `World`), and an uncontended atomic check
//! per *mutable* access (`Arc::make_mut`), which only the boot-time fix-ups
//! and the GM reloads take. The server's handles are unique (nothing keeps a
//! second copy of `GameData` alive past a call), so `make_mut` never actually
//! copies there.
//!
//! In the test build a catalogue can also point straight at a fixture's
//! `'static` lazily-decoded snapshot (`data::dist`): nothing is decoded until a
//! test first reads the table, and nothing is copied until it first writes.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub struct Catalogue<T: 'static>(Inner<T>);

enum Inner<T: 'static> {
    Owned(Arc<T>),
    /// A test fixture's shared parse, decoded on first read.
    #[cfg(any(test, feature = "test-support"))]
    Snapshot(&'static std::sync::LazyLock<T>),
}

impl<T> Catalogue<T> {
    pub fn new(value: T) -> Self {
        Self(Inner::Owned(Arc::new(value)))
    }

    /// A handle onto a fixture's shared table: free to make and to clone,
    /// decoded by whichever handle reads it first, copied by the first write.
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

/// Copy-on-write: a handle that shares its table copies it first, so a write
/// through one `GameData` never reaches another.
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
