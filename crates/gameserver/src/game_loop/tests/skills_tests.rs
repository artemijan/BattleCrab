//! Skill tests, split to mirror the `game_loop::skills` modules; the helpers
//! more than one area needs live here.

mod buffs;
mod cast;
mod charges;
mod damage;
mod damage_mods;
mod debuffs;
mod dispel;
pub(super) mod fly;
mod hate;
mod learning;
mod npc;
pub(super) mod passives;
mod reuse;
mod souls;
mod suppress;
mod targeting;

use super::*;
use crate::game_loop::combat::death;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::expertise;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::stats::passive_skills;
use commons::system_messages::generated::{
    C1_HAS_RESISTED_S2_CHANCE_WAS_S3, S1_LANDED_ON_C2_CHANCE_WAS_S3,
};

/// Spawn the level-5 test mob (40001) targeted for a debuff cast and drain the
/// spawn/target chatter, returning its object id.
fn spawn_debuff_target(world: &mut World, a_rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    let npc_oid = NPC_OID + 14;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 40, 0, 0, 1_000_000, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);
    drain(a_rx);
    npc_oid
}

/// A synthetic self-buff with a `PhysicalDefence +8%` modifier so it lands (a
/// non-empty effect list), tagged with the given abnormal type/level and
/// magic type (3 = dance/song).
fn synthetic_buff(
    id: i32,
    level: i32,
    abnormal_type: &str,
    abnormal_level: i32,
    magic_type: i32,
) -> Skill {
    use model::skill::effects::SkillEffect;
    use model::stats::{Stat, StatModifierType};
    Skill {
        id,
        level,
        magic_type,
        effect_point: 100, // >= 0 → not a debuff
        abnormal_time: 100,
        abnormal_level,
        abnormal_type: abnormal_type.into(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalDefence,
            StatModifierType::Per,
            8.0,
        ))],
        ..Default::default()
    }
}

/// Put `item_id` in a player's hand, past every equip check. A weapon skill of
/// the dist carries an `<condition name="EquipWeapon">`, so its caster has to
/// hold the weapon. The object id follows the item id: two calls in one test
/// swap the item.
pub(super) fn arm(world: &mut World, object_id: i32, item_id: i32) {
    // `world.data` is borrowed immutably while the inventory is borrowed
    // mutably, so the catalog has to come out of the ECS first.
    let mut inv = world.bag(object_id).clone();
    let oid = inv.add_item(&world.data.item_data, 0x5000_0000 + item_id, item_id, 1);
    inv.equip_item(
        &world.data.item_data,
        oid,
        data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    world.objects.add_components(&object_id, inv);
}
