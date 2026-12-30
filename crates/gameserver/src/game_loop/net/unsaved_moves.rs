//! Which players have to be saved together.
//!
//! The memory-first model saves each player on their own clock, so an item that
//! went from one player to another is for a while still in the giver's stored
//! rows. If the receiver were saved in that window and the server then crashed,
//! the item would come back with both. [`UnsavedMoves`] remembers who passed
//! something to whom since their last save; the save triggers (`persistence`)
//! write everyone tied together in one transaction, and the tie is gone.
//!
//! An item on the ground is a member too, under its ground object id: it ties
//! the player who dropped it to whoever picks it up. Once the dropper has been
//! saved the item is in nobody's rows and the pickup ties nothing.

use std::collections::BTreeSet;

/// Groups of object ids (players, and items they dropped) no two of which
/// share a member.
#[derive(Default)]
pub struct UnsavedMoves {
    groups: Vec<BTreeSet<i32>>,
}

impl UnsavedMoves {
    /// Something went from `a` to `b` (or back): whichever is saved first takes
    /// the other along, with everyone either is already tied to.
    pub(crate) fn link(&mut self, a: i32, b: i32) {
        if a == b {
            return;
        }
        let mut group = self.take(a);
        group.extend(self.take(b));
        group.extend([a, b]);
        self.groups.push(group);
    }

    /// Whether `object_id` is tied to anything.
    pub(crate) fn contains(&self, object_id: i32) -> bool {
        self.groups.iter().any(|g| g.contains(&object_id))
    }

    /// Untie `object_id`'s group and return its members, `object_id` included.
    /// Empty when it is tied to nothing. The caller saves the players in it.
    pub(crate) fn take(&mut self, object_id: i32) -> BTreeSet<i32> {
        self.groups
            .iter()
            .position(|g| g.contains(&object_id))
            .map(|i| self.groups.swap_remove(i))
            .unwrap_or_default()
    }
}
