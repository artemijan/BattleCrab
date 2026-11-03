//! The relic (doll) window: Java `clientpackets/relics` and the player's
//! account-scoped relics and relic collections (`Player.restoreRelics` and
//! friends).
//!
//! Each relic family (`baseRelicId`) gives its owner one skill: the best
//! grade's. A relic collection whose `completeCount` relics are registered
//! applies its option and adds its combat power.
//!
//! The skills Java adds with `addSkill(skill, false)` go into
//! [`OptionSkills`], the port's map of skills held but never stored; the
//! active relic's, added with `store = true`, into the [`SkillBook`]. Java
//! has one map for both, so each removal here takes the id out of both.
//!
//! Java quirks kept:
//! - The login restore gives each family's skill relic by relic, as each is
//!   loaded, so the skill level is the one of the family's last relic by
//!   id, even when the best is another.
//! - `RequestRelicsActive` adds the relic's first skill at its level plus
//!   one, stored, whatever the family's best is, and sends no skill list.
//! - Nothing ever sets a relic's index to 300 or more, so no relic is ever
//!   unconfirmed.
//!
//! Not kept: Java's class switch drops every relic skill until the next
//! login; the port's keeps the skills it does not store, these included.

use commons::network::PacketReader;

use crate::data::relic_data::RelicGrade;
use crate::game_loop::helpers::{player_var_int, send_message, send_to_client, set_player_var_int};
use crate::model::components::player::PlayerRelics;
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::components::stats::CombatPower;
use crate::network::server_packets as sp;
use crate::world::World;

/// `PlayerVariables.ACTIVE_RELIC`.
pub(crate) const ACTIVE_RELIC: &str = "ACTIVE_RELIC";

/// `"RELIC_EXCHANGE_REMAIN_" + grade`: a grade slot's compound points.
pub(crate) fn exchange_key(grade: i32) -> String {
    format!("RELIC_EXCHANGE_REMAIN_{grade}")
}

fn relics_of(world: &World, oid: i32) -> Option<&PlayerRelics> {
    world.objects.get_component::<PlayerRelics>(&oid)
}

/// `ExRelicsList` for the player.
pub(crate) fn list_packet(world: &World, oid: i32) -> Option<Vec<u8>> {
    relics_of(world, oid).map(|r| sp::ex_relics_list(&r.relics))
}

/// `ExRelicsCollectionInfo` from a player's relics.
pub(crate) fn collection_info_packet(world: &World, relics: &PlayerRelics) -> Vec<u8> {
    sp::ex_relics_collection_info(&relics.collections, |id| {
        world
            .data
            .relics
            .collection(id)
            .map_or(0, |c| c.complete_count)
    })
}

fn exchange_list_packet(world: &World, oid: i32) -> Vec<u8> {
    sp::ex_relics_exchange_list(|grade| player_var_int(world, oid, &exchange_key(grade), 0))
}

fn point_info_packet(world: &World, oid: i32) -> Option<Vec<u8>> {
    sp::ex_relics_point_info(
        |grade| player_var_int(world, oid, &exchange_key(grade), 0),
        world.cfg.relic_system.guaranteed_compound_limit,
    )
}

/// `Creature.removeSkill(id)`, from either map, with its passive's stats.
fn remove_skill(world: &mut World, oid: i32, skill_id: i32) {
    let mut removed = false;
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) {
        removed |= o.0.remove(&skill_id).is_some();
    }
    if let Some(b) = world.objects.get_component_mut::<SkillBook>(&oid) {
        removed |= b.0.remove(&skill_id).is_some();
    }
    if removed {
        crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| ctx.remove(skill_id));
    }
}

/// `CombatPowerHolder.updateRelicCombatPower`: every relic's rows at its
/// level.
fn update_relic_combat_power(world: &mut World, oid: i32) {
    let Some(relics) = relics_of(world, oid) else {
        return;
    };
    let total = relics
        .relics
        .iter()
        .filter_map(|r| world.data.relics.get(r.relic_id).map(|h| (h, r.level)))
        .flat_map(|(h, level)| h.enchants.iter().filter(move |e| e.level == level))
        .fold(0i32, |a, e| a.wrapping_add(e.combat_power));
    combat_power_mut(world, oid).relic_effect = total;
}

/// `CombatPowerHolder.updateRelicCollectionCombatPower`: every complete
/// collection's.
fn update_relic_collection_combat_power(world: &mut World, oid: i32) {
    let Some(relics) = relics_of(world, oid) else {
        return;
    };
    let total = complete_collections(world, relics)
        .into_iter()
        .fold(0i32, |a, c| a.wrapping_add(c.combat_power));
    combat_power_mut(world, oid).relic_collection = total;
}

fn combat_power_mut(world: &mut World, oid: i32) -> &mut CombatPower {
    if !world.objects.has_component::<CombatPower>(&oid) {
        world.objects.add_components(&oid, CombatPower::default());
    }
    world
        .objects
        .get_component_mut::<CombatPower>(&oid)
        .expect("just added")
}

/// The collections holding at least `completeCount` of the player's
/// entries, by id.
fn complete_collections<'a>(
    world: &'a World,
    relics: &PlayerRelics,
) -> Vec<&'a crate::data::relic_data::RelicCollection> {
    let mut ids: Vec<i32> = relics.collections.iter().map(|c| c.collection_id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| {
            let collection = world.data.relics.collection(id)?;
            let count = relics
                .collections
                .iter()
                .filter(|c| c.collection_id == id)
                .count() as i32;
            (count >= collection.complete_count).then_some(collection)
        })
        .collect()
}

/// `Player.giveRelicSkill(holder, enchant)`: take every owned family
/// member's skill off and give the best member's at `enchant`. The best is
/// the highest grade, then the highest skill id at `enchant`; the first
/// owned wins a tie.
pub(crate) fn give_relic_skill(world: &mut World, oid: i32, relic_id: i32, enchant: i32) {
    let data = &world.data.relics;
    let Some(holder) = data.get(relic_id) else {
        return;
    };
    let parent = holder.parent_id;
    let Some(relics) = relics_of(world, oid) else {
        return;
    };
    let family: Vec<(i32, i32)> = relics
        .relics
        .iter()
        .filter(|r| data.get(r.relic_id).is_some_and(|h| h.parent_id == parent))
        .map(|r| (r.relic_id, r.level))
        .collect();
    let key = |id: i32| {
        data.get(id)
            .map(|h| (h.grade, h.enchant(enchant).map_or(0, |e| e.skill_id)))
    };
    let mut best: Option<i32> = None;
    for &(id, _) in &family {
        if best.is_none_or(|b| key(id) > key(b)) {
            best = Some(id);
        }
    }
    let Some(best) = best.and_then(|id| data.get(id)) else {
        return;
    };
    let removed: Vec<i32> = family
        .iter()
        .filter_map(|&(id, level)| data.get(id)?.enchant(level).map(|e| e.skill_id))
        .collect();
    let granted = best.enchant(enchant).copied();
    for skill_id in removed {
        remove_skill(world, oid, skill_id);
    }
    let Some(granted) = granted.filter(|e| e.skill_id > 0) else {
        return;
    };
    if world
        .data
        .skill_data
        .get(granted.skill_id, granted.skill_level)
        .is_none()
    {
        return;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) {
        o.0.insert(granted.skill_id, granted.skill_level);
    }
    update_relic_combat_power(world, oid);
    crate::game_loop::character::combat_power::send(world, oid);
}

/// `Player.restoreRelicCollectionBonuses`: every complete collection's
/// option, then the collection combat power.
pub(crate) fn apply_collection_bonuses(world: &mut World, oid: i32) {
    let Some(relics) = relics_of(world, oid) else {
        return;
    };
    let options: Vec<i32> = complete_collections(world, relics)
        .into_iter()
        .map(|c| c.option_id)
        .collect();
    for option_id in options {
        crate::game_loop::stats::options::apply_option(world, oid, option_id);
    }
    update_relic_collection_combat_power(world, oid);
    crate::game_loop::character::combat_power::send(world, oid);
}

/// `Player.load`'s relic half: `restoreRelics` gives each relic's family
/// skill as the relic is loaded, then the collection bonuses.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    let Some(loaded) = world
        .objects
        .get_component_mut::<PlayerRelics>(&oid)
        .map(|r| std::mem::take(&mut r.relics))
    else {
        return;
    };
    for relic in loaded {
        if let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) {
            r.relics.push(relic);
        }
        give_relic_skill(world, oid, relic.relic_id, relic.level);
    }
    apply_collection_bonuses(world, oid);
}

/// `RequestRelicsOpenUI`: the active relic (or none, which the variable
/// then holds), the list, and the compound points.
pub(crate) fn handle_open_ui(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let active = player_var_int(world, oid, ACTIVE_RELIC, 0);
    let (id, level) = relics_of(world, oid)
        .and_then(|r| r.relics.iter().find(|r| r.relic_id == active))
        .map_or((0, 0), |r| (r.relic_id, r.level));
    send_to_client(world, client_id, sp::ex_relics_active_info(id, level));
    set_player_var_int(world, oid, ACTIVE_RELIC, id);
    if let Some(p) = list_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    send_to_client(world, client_id, exchange_list_packet(world, oid));
    if let Some(p) = point_info_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    for grade in RelicGrade::ALL {
        let points = player_var_int(world, oid, &exchange_key(grade.ordinal()), 0);
        send_to_client(
            world,
            client_id,
            sp::ex_relics_exchange(grade.ordinal(), true, points, 0, 0),
        );
    }
}

/// `RequestRelicsActive`: the relic's first skill at its level plus one,
/// stored, in place of every relic's first skill.
pub(crate) fn handle_active(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(relic_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let level = relics_of(world, oid)
        .and_then(|r| r.relics.iter().find(|r| r.relic_id == relic_id))
        .map_or(0, |r| r.level);
    // `getRelicSkillId` throws for an unknown relic.
    let Some(skill_id) = world
        .data
        .relics
        .get(relic_id)
        .and_then(|h| h.enchant(0))
        .map(|e| e.skill_id)
    else {
        return;
    };
    let skill_level = level + 1;
    send_to_client(world, client_id, sp::ex_relics_active_info(relic_id, level));
    set_player_var_int(world, oid, ACTIVE_RELIC, relic_id);
    if world.data.skill_data.get(skill_id, skill_level).is_none() {
        send_message(world, client_id, "Relic skill does not exist!");
        return;
    }
    let first_skills: Vec<i32> = world
        .data
        .relics
        .all()
        .filter_map(|h| h.enchant(0).map(|e| e.skill_id))
        .collect();
    for id in first_skills {
        remove_skill(world, oid, id);
    }
    if let Some(b) = world.objects.get_component_mut::<SkillBook>(&oid) {
        b.0.insert(skill_id, skill_level);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// `RequestRelicsSummonList`: Java's writer writes nothing with the system
/// off.
pub(crate) fn handle_summon_list(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_none() || !world.cfg.relic_system.enabled {
        return;
    }
    let ids = world.data.relics.active_category_ids();
    send_to_client(world, client_id, sp::ex_relics_summon_list(&ids));
}

/// `RequestRelicsProbList`'s summon and compound kinds. A grade with no
/// relic throws in Java and sends nothing; the relics of a grade come in id
/// order where Java's set has none.
pub(crate) fn handle_prob_list(world: &mut World, client_id: u32, body: &[u8]) {
    const TYPE_SUMMON: i32 = 0;
    const TYPE_COMBINE: i32 = 1;
    const TYPE_COUPON: i32 = 4;
    let mut r = PacketReader::new(body);
    let (Some(kind), Some(value)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    if world.player_oid(client_id).is_none()
        || (kind != TYPE_COUPON && value >= RelicGrade::ALL.len() as i32)
    {
        return;
    }
    let data = &world.data.relics;
    let mut relics: Vec<(i32, i64)> = Vec::new();
    match kind {
        TYPE_SUMMON => {
            let mut summonable: Vec<_> = data.all().filter(|r| r.summon_chance > 0).collect();
            summonable.sort_by_key(|r| std::cmp::Reverse(r.grade));
            relics.extend(summonable.into_iter().map(|r| (r.id, r.summon_chance)));
        }
        TYPE_COMBINE => {
            let Some(grade) = RelicGrade::from_ordinal(value) else {
                return;
            };
            let put = |relics: &mut Vec<(i32, i64)>, of: RelicGrade| -> bool {
                let mut any = false;
                for r in data.by_grade(of) {
                    any = true;
                    let chance = data.compound_chance(r.id, grade);
                    match relics.iter_mut().find(|(id, _)| *id == r.id) {
                        Some(entry) => entry.1 = chance,
                        None => relics.push((r.id, chance)),
                    }
                }
                any
            };
            if !put(&mut relics, grade) {
                return;
            }
            if let Some(next) = RelicGrade::from_ordinal(value + 1)
                && !put(&mut relics, next)
            {
                return;
            }
        }
        _ => {}
    }
    if !relics.is_empty() {
        send_to_client(world, client_id, sp::relics_prob_list(kind, value, &relics));
    }
}
