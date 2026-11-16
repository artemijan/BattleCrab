//! The seven-component borrow every buff change needs, resolved once.
//!
//! [`Player::apply_buff`] and `remove_buff` rebuild the modifier
//! maps from scratch, so they need the player, their base stats, the modifier
//! maps, the inventory, the buff list, and the speed and combat blocks — seven
//! components plus [`GameData`]. Ten call sites across the game loop used to
//! spell that `get_many_mut` tuple out in full, twenty-odd lines apiece, purely
//! to reach a one-line buff call.
//!
//! The borrow is deliberately scoped by a closure rather than handed out: half
//! the call sites make *several* buff calls against one lookup (a loop over
//! removed skills, or a remove-then-reapply at a new level), and re-resolving
//! seven components per call would turn one lookup into N.

use crate::data::GameData;
use crate::model::Player;
use crate::model::components;

use crate::model::inventory::Inventory;
use crate::model::skill::active_buff::ActiveBuff;
use crate::world::World;

/// A resolved buff-editing borrow. Obtain one with [`with_stat_ctx`].
pub(crate) struct StatCtx<'a> {
    data: &'a GameData,
    player: &'a Player,
    base: &'a mut components::stats::BaseStats,
    mods: &'a mut components::stats::StatModifiers,
    inventory: &'a Inventory,
    buffs: &'a mut components::skills::Buffs,
    speeds: &'a mut components::stats::Speeds,
    combat: &'a mut components::stats::CombatStats,
}

impl StatCtx<'_> {
    /// [`Player::apply_buff`] — `false` when the buff was refused (a same-type
    /// buff of equal or higher level is already up).
    pub(crate) fn apply(&mut self, buff: ActiveBuff) -> bool {
        self.player.apply_buff(
            self.data,
            self.base,
            self.mods,
            self.inventory,
            self.buffs,
            self.speeds,
            self.combat,
            buff,
        )
    }

    /// [`Player::rebuild_modifiers`] — for callers that edited a live buff's
    /// effects in place and now need the maps refolded.
    pub(crate) fn rebuild(&mut self) {
        self.player.rebuild_modifiers(
            self.data,
            self.base,
            self.mods,
            self.inventory,
            self.buffs,
            self.speeds,
            self.combat,
        );
    }

    /// Java's bare `mergeAdd`/`mergeMul` outside a pump: edit the live maps
    /// and recompute the derived stats from them **without** refolding, so
    /// the merge lasts until the next rebuild wipes it.
    pub(crate) fn merge_unpumped(
        &mut self,
        add: Option<(crate::model::stats::Stat, f64)>,
        mul: Option<(crate::model::stats::Stat, f64)>,
    ) {
        if let Some((stat, v)) = add {
            *self.mods.add.entry(stat).or_insert(0.0) += v;
        }
        if let Some((stat, v)) = mul {
            *self.mods.mul.entry(stat).or_insert(1.0) *= v;
        }
        self.player.recalculate_stats(
            self.data,
            self.base,
            self.mods,
            self.inventory,
            self.speeds,
            self.combat,
        );
    }

    /// [`Player::remove_buff_entry`] — one copy of a skill that sits twice.
    pub(crate) fn remove_entry(&mut self, skill_id: i32, index: usize) {
        self.player.remove_buff_entry(
            self.data,
            self.base,
            self.mods,
            self.inventory,
            self.buffs,
            self.speeds,
            self.combat,
            skill_id,
            index,
        );
    }

    /// [`Player::remove_buff`] — a no-op when the skill isn't up.
    pub(crate) fn remove(&mut self, skill_id: i32) {
        self.player.remove_buff(
            self.data,
            self.base,
            self.mods,
            self.inventory,
            self.buffs,
            self.speeds,
            self.combat,
            skill_id,
        );
    }
}

/// Resolve the buff-editing components for `object_id` and run `f` against
/// them. `None` — and `f` never runs — when the object is gone or is missing
/// one of the seven, which is the same guard every call site used to write by
/// hand.
///
/// `world` stays borrowed for the closure's duration, exactly as it did while
/// the `get_many_mut` tuple was alive; reach anything else the body needs
/// (`world.tick`, packet sends) before or after the call.
pub(crate) fn with_stat_ctx<R>(
    world: &mut World,
    object_id: i32,
    f: impl FnOnce(&mut StatCtx<'_>) -> R,
) -> Option<R> {
    let out = {
        let World { objects, data, .. } = world;
        let (player, mut base, mut mods, inventory, mut buffs, mut speeds, mut combat) = objects
            .get_many_mut::<(
                &Player,
                &mut components::stats::BaseStats,
                &mut components::stats::StatModifiers,
                &Inventory,
                &mut components::skills::Buffs,
                &mut components::stats::Speeds,
                &mut components::stats::CombatStats,
            )>(&object_id)?;
        let mut ctx = StatCtx {
            data,
            player,
            base: &mut base,
            mods: &mut mods,
            inventory,
            buffs: &mut buffs,
            speeds: &mut speeds,
            combat: &mut combat,
        };
        f(&mut ctx)
    };
    // Every buff change ends a recompute: queue the delayed pumps.
    super::stat_pump::request(world, object_id);
    Some(out)
}
