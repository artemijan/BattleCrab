//! `Summon.rechargeShots`: a summon is charged by running its owner's armed
//! shot items.
//!
//! Java quirk kept: the filter takes the owner's *player* shots as well as
//! the Beast ones, and their handlers charge the owner first, feeding the
//! summon only once the owner's own shot is already charged (see
//! [`crate::game_loop::items::use_shot_item`]).

use crate::data::item_data::kinds::ActionType;
use crate::world::World;

/// `Summon.rechargeShots(physical, magic, fish)`; `fish` is never read.
pub(crate) fn recharge_shots(world: &mut World, summon_oid: i32, physical: bool, magic: bool) {
    let Some(owner) = super::owner_of(world, summon_oid) else {
        return;
    };
    for item_id in crate::game_loop::items::auto_shots(world, owner) {
        let held = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&owner)
            .is_some_and(|inv| inv.count_of(item_id) > 0);
        if !held {
            crate::game_loop::items::remove_auto_shot(world, owner, item_id);
            continue;
        }
        let Some((handler, action)) = world
            .data
            .item_data
            .get(item_id)
            .map(|t| (t.handler, t.default_action))
        else {
            continue;
        };
        if magic
            && matches!(
                action,
                ActionType::Spiritshot | ActionType::SummonSpiritshot
            )
        {
            crate::game_loop::items::use_shot_item(world, owner, item_id, handler);
        }
        if physical && matches!(action, ActionType::Soulshot | ActionType::SummonSoulshot) {
            crate::game_loop::items::use_shot_item(world, owner, item_id, handler);
        }
    }
}
