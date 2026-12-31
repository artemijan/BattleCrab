use data::GameData;
use data::model::Player;
use data::model::components;

use crate::game_loop::world::World;
use data::model::inventory::Inventory;
use data::model::skill::active_buff::ActiveBuff;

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

pub(crate) fn with_stat_ctx<R>(
    world: &mut World,
    object_id: i32,
    f: impl FnOnce(&mut StatCtx<'_>) -> R,
) -> Option<R> {
    let hp_percent = crate::game_loop::combat::hp_percent_of(world, object_id);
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
