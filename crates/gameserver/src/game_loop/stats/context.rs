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

use data::GameData;
use data::model::Player;
use data::model::components;

use crate::game_loop::world::World;
use data::model::inventory::Inventory;
use data::model::skill::active_buff::ActiveBuff;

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
            None,
        );
    }

    /// Take off the one `BuffInfo` of `skill_id` that `effector` landed
    /// (another caster's copy of the same skill stays).
    pub(crate) fn remove_of(&mut self, skill_id: i32, effector: i32) {
        self.player.remove_buff(
            self.data,
            self.base,
            self.mods,
            self.inventory,
            self.buffs,
            self.speeds,
            self.combat,
            skill_id,
            Some(effector),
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
    let hp_percent = world
        .objects
        .get_component::<components::stats::Vitals>(&object_id)
        .map_or(100, |v| {
            data::model::max_vitals::hp_percent_of(v.cur_hp, v.max_hp)
        });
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
    mods.hp_percent = hp_percent;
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
    Some(f(&mut ctx))
}
