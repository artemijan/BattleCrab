//! Players who exchanged items since their last save must be saved in one
//! transaction, or a crash could give the item to both. A dropped item is a
//! member under its ground object id.

use std::collections::BTreeSet;

/// Disjoint groups of object ids (players, and items they dropped).
#[derive(Default)]
pub struct UnsavedMoves {
    groups: Vec<BTreeSet<i32>>,
}

impl UnsavedMoves {
    pub(crate) fn link(&mut self, a: i32, b: i32) {
        if a == b {
            return;
        }
        let mut group = self.take(a);
        group.extend(self.take(b));
        group.extend([a, b]);
        self.groups.push(group);
    }

    pub(crate) fn contains(&self, object_id: i32) -> bool {
        self.groups.iter().any(|g| g.contains(&object_id))
    }

    /// The caller must save the players in the returned group.
    pub(crate) fn take(&mut self, object_id: i32) -> BTreeSet<i32> {
        self.groups
            .iter()
            .position(|g| g.contains(&object_id))
            .map_or_default(|i| self.groups.swap_remove(i))
    }
}
