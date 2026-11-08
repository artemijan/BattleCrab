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
//!   unconfirmed, and nothing sets `UNCONFIRMED_RELICS_COUNT`.
//! - `isRelicRegistered` asks whether the relic's id is among the ids of
//!   the collections holding it at its level, so a relic whose id names one
//!   of its own collections skips the collection update from its second
//!   summon on.
//! - The collection update checks completion only for the last collection
//!   it found wanting the relic: a relic finishing two collections applies
//!   the second's option alone (both count for the combat power).
//! - A grade coupon takes a grade when a roll of 100 *beats* its chance.
//! - The bag coupon neither stores nor lists the relics (the logout stores
//!   them), checks a limit of 100 whatever the config says, and opens the
//!   summon request before rolling.
//! - Summon requests have no timeout; only `RequestRelicsSummonCloseUI`
//!   ends one.
//! - A compound succeeds on a roll of 100 under the next grade's summed
//!   weights (each at least 1, at most 100 in all), so every common and
//!   enhanced compound succeeds. Its screen message reads "failed" when
//!   the successes outnumber the failures. Its announce goes to the player
//!   alone, whatever the announce config says.
//! - Compounds and guaranteed compounds give no family skill; the next
//!   login does. A guaranteed compound lists a held relic's new count plus
//!   one.
//! - An upgrade's ingredients are the first relics of each id, the upgraded
//!   one included, and it sends "Not enough adena" twice.
//! - Confirming a full exchange slot empties it and gives nothing (Java's
//!   delivery is a TODO).
//!
//! Not kept:
//! - Java's class switch drops every relic skill until the next login; the
//!   port's keeps the skills it does not store, these included.
//! - A chance-roll coupon loops forever in Java (it rolls over an empty
//!   copy of its rolls), and a grade coupon rolling a grade no relic has
//!   throws; the port ends the summon there, the coupon spent.
//! - The announce always names the player: the port has no "announce
//!   disabled" client setting.

use commons::network::PacketReader;

use crate::data::relic_coupon_data::RelicCoupon;
use crate::data::relic_data::RelicGrade;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    account_var_int, player_var_int, send_message, send_sm_bare_to_client, send_to_client,
    set_player_var_int,
};
use crate::model::components::player::{PlayerRelics, RelicSummonRequest};
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::components::stats::CombatPower;
use crate::network::server_packets::{self as sp, sm_ids};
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
    // `addSkill` starts a passive's stats at once.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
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
        TYPE_COUPON => {
            let Some(coupon) = world.data.relic_coupons.get(value) else {
                return;
            };
            relics.extend_from_slice(world.data.relic_coupons.chances(coupon.item_id));
        }
        _ => {}
    }
    if !relics.is_empty() {
        send_to_client(world, client_id, sp::relics_prob_list(kind, value, &relics));
    }
}

/// `AccountVariables.UNCONFIRMED_RELICS_COUNT`. Nothing sets it.
pub(crate) const UNCONFIRMED_RELICS_COUNT: &str = "UNCONFIRMED_RELICS_COUNT";

/// `Player.storeRelics`. No rows is Java's empty batch, which writes
/// nothing.
fn store_relics(world: &World, oid: i32) {
    let (Some(account), Some(relics)) = (account_of(world, oid), relics_of(world, oid)) else {
        return;
    };
    if relics.relics.is_empty() {
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::StoreRelics {
        account_name: account,
        rows: relics.relics.clone(),
    });
}

/// `Player.storeRelicCollections`; none stores nothing, as for the relics.
fn store_relic_collections(world: &World, oid: i32) {
    let (Some(account), Some(relics)) = (account_of(world, oid), relics_of(world, oid)) else {
        return;
    };
    if relics.collections.is_empty() {
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::StoreRelicCollections {
        account_name: account,
        rows: relics.collections.clone(),
    });
}

fn account_of(world: &World, oid: i32) -> Option<String> {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.account.clone())
}

/// `Player.deleteMe`'s relic half: the relics and the collections.
pub(crate) fn store(world: &World, oid: i32) {
    store_relics(world, oid);
    store_relic_collections(world, oid);
}

/// A weighted pick over `(relic id, weight)` with `Rnd.get(long)`; `None`
/// for no weight.
fn weighted_pick(world: &World, relics: &[(i32, i64)]) -> Option<i32> {
    let total: i64 = relics.iter().map(|&(_, w)| w).sum();
    if total <= 0 {
        return None;
    }
    let rng = world.roll_i64(total);
    let mut cumulative = 0;
    for &(id, weight) in relics {
        cumulative += weight;
        if rng < cumulative {
            return Some(id);
        }
    }
    Some(0)
}

/// `RelicData.getRelicBySummon`: every relic with a summon chance, by it.
fn relic_by_summon(world: &World) -> i32 {
    let relics: Vec<(i32, i64)> = world
        .data
        .relics
        .all()
        .filter(|r| r.summon_chance > 0)
        .map(|r| (r.id, r.summon_chance))
        .collect();
    weighted_pick(world, &relics).unwrap_or_else(|| {
        tracing::warn!("No valid relics available for summoning.");
        0
    })
}

/// `RelicCouponData.getRelicIdFromSummon`: the coupon's relic, or a grade
/// whose chance a roll of 100 beats (the first after 1000 tries), then a
/// relic of it by summon chance. `None` where Java throws (a grade no relic
/// has) or never returns (a chance-roll coupon).
fn relic_from_coupon(world: &World, coupon: &RelicCoupon) -> Option<i32> {
    const MAX_ATTEMPTS: i32 = 1000;
    if coupon.relic_id != 0 {
        return Some(coupon.relic_id);
    }
    if !coupon.grades.is_empty() {
        let mut attempt = 0;
        let grade = loop {
            attempt += 1;
            if let Some(&(grade, _)) = coupon
                .grades
                .iter()
                .find(|&&(_, chance)| chance.max(1) < world.roll(100) || attempt > MAX_ATTEMPTS)
            {
                break grade;
            }
        };
        world.data.relics.by_grade(grade).next()?;
        let relics: Vec<(i32, i64)> = world
            .data
            .relics
            .by_grade(grade)
            .filter(|r| !coupon.disabled.contains(&r.id))
            .map(|r| (r.id, r.summon_chance))
            .collect();
        return Some(weighted_pick(world, &relics).unwrap_or_else(|| {
            tracing::warn!(
                "No valid relics available for summoning with coupon {}",
                coupon.item_id
            );
            0
        }));
    }
    if !coupon.chance_rolls.is_empty() {
        return None;
    }
    Some(0)
}

/// `RelicCouponData.generateSummonRelics`.
fn relics_from_coupon(world: &World, coupon: &RelicCoupon) -> Option<Vec<i32>> {
    (0..coupon.summon_count)
        .map(|_| relic_from_coupon(world, coupon))
        .collect()
}

/// `Player.isRelicRegisteredInCollection`.
fn registered_in_collection(relics: &PlayerRelics, relic_id: i32, collection_id: i32) -> bool {
    relics
        .collections
        .iter()
        .any(|c| c.relic_id == relic_id && c.collection_id == collection_id)
}

/// `Player.isRelicRegistered`: whether the relic's *id* is among the ids of
/// the collections holding it at that level.
fn is_relic_registered(relics: &PlayerRelics, relic_id: i32, level: i32) -> bool {
    relics
        .collections
        .iter()
        .any(|c| c.relic_id == relic_id && c.level == level && c.collection_id == relic_id)
}

/// `Player.isCompleteRelicCollection`: exactly `completeCount` distinct
/// relics registered.
fn is_complete_collection(world: &World, relics: &PlayerRelics, collection_id: i32) -> bool {
    let Some(collection) = world.data.relics.collection(collection_id) else {
        return false;
    };
    let mut ids: Vec<i32> = relics
        .collections
        .iter()
        .filter(|c| c.collection_id == collection_id)
        .map(|c| c.relic_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.len() as i32 == collection.complete_count
}

/// `ExRelicsCollectionUpdate`, whose writer registers the relic in every
/// collection wanting it at its level, storing and listing the collections
/// each time; and when the last collection it wanted the relic in is now
/// complete (and the relic is not "registered"), announces it and applies
/// the option. The packets its writer sends come after it.
fn send_collection_update(world: &mut World, client_id: u32, oid: i32, relic_id: i32, level: i32) {
    let Some(existing) = relics_of(world, oid).and_then(|r| {
        r.relics
            .iter()
            .find(|r| r.relic_id == relic_id && r.index == 0)
            .copied()
    }) else {
        send_to_client(world, client_id, sp::ex_relics_collection_update(None));
        return;
    };
    let collections: Vec<(i32, Vec<(i32, i32)>)> = world
        .data
        .relics
        .collections()
        .map(|c| (c.id, c.relics.clone()))
        .collect();
    let mut follow_ups = Vec::new();
    let mut needed_collection = 0;
    for (collection_id, entries) in &collections {
        for &(id, _) in entries {
            if id != relic_id
                || relics_of(world, oid)
                    .is_none_or(|r| registered_in_collection(r, relic_id, *collection_id))
            {
                continue;
            }
            for (index, &(id, enchant)) in entries.iter().enumerate() {
                if id != relic_id {
                    continue;
                }
                needed_collection = *collection_id;
                if existing.level < enchant {
                    continue;
                }
                if let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) {
                    r.collections.push(crate::db::RelicCollectionRow {
                        collection_id: *collection_id,
                        relic_id,
                        level: enchant,
                        index: index as i32,
                    });
                }
                store_relic_collections(world, oid);
                if let Some(r) = relics_of(world, oid) {
                    follow_ups.push(collection_info_packet(world, r));
                }
            }
        }
    }
    let mut completed = None;
    if needed_collection != 0
        && relics_of(world, oid).is_some_and(|r| {
            !is_relic_registered(r, relic_id, existing.level)
                && is_complete_collection(world, r, needed_collection)
        })
    {
        follow_ups.push(sp::ex_relics_collection_complete_announce(
            needed_collection,
        ));
        let option_id = world
            .data
            .relics
            .collection(needed_collection)
            .map_or(0, |c| c.option_id);
        if world.data.options.get(option_id).is_some() {
            crate::game_loop::stats::options::apply_option(world, oid, option_id);
            update_relic_collection_combat_power(world, oid);
            crate::game_loop::character::combat_power::send(world, oid);
        }
        let complete = relics_of(world, oid)
            .is_some_and(|r| is_complete_collection(world, r, needed_collection));
        completed = Some((needed_collection, complete, relic_id, level));
    }
    send_to_client(world, client_id, sp::ex_relics_collection_update(completed));
    for packet in follow_ups {
        send_to_client(world, client_id, packet);
    }
}

/// `Player.handleRelic`: the announce, then the collection update unless
/// "registered".
fn handle_relic(world: &mut World, client_id: u32, oid: i32, relic_id: i32, level: i32) {
    let cfg = &world.cfg.relic_system;
    if cfg.summon_announce && !cfg.announce_only_a_b_grade {
        let name = crate::game_loop::character::client_settings::announce_name(world, oid);
        world.broadcast_to_all_online(&sp::ex_relics_announce(&name, relic_id));
    }
    if relics_of(world, oid).is_some_and(|r| !is_relic_registered(r, relic_id, level)) {
        send_collection_update(world, client_id, oid, relic_id, level);
    }
}

/// `Player.handleRelicAcquisition`: one more of a held relic, or a new one
/// at level 0, then the family skill at enchant 0.
fn acquire_relic(world: &mut World, client_id: u32, oid: i32, relic_id: i32) {
    if world.data.relics.get(relic_id).is_none() {
        tracing::warn!("ExRelicsSummonResult: Relic ID {relic_id} is not registered in RelicData.");
        return;
    }
    let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) else {
        return;
    };
    let (relic, count) = match r.relics.iter_mut().find(|r| r.relic_id == relic_id) {
        Some(existing) => {
            existing.count += 1;
            (*existing, 1)
        }
        None => {
            let relic = crate::db::RelicRow {
                relic_id,
                level: 0,
                count: 0,
                index: 0,
                summon_time: 0,
            };
            r.relics.push(relic);
            (relic, 0)
        }
    };
    send_to_client(
        world,
        client_id,
        sp::ex_relics_update_list(1, relic_id, 0, count),
    );
    handle_relic(world, client_id, oid, relic.relic_id, relic.level);
    give_relic_skill(world, oid, relic_id, 0);
}

/// The summon packets' tail: the relics stored and listed, the combat
/// power, the request, and the result.
fn finish_summon(world: &mut World, client_id: u32, oid: i32, source_id: i32, obtained: &[i32]) {
    store_relics(world, oid);
    if let Some(p) = list_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    crate::game_loop::character::combat_power::send(world, oid);
    world.objects.add_components(&oid, RelicSummonRequest);
    if let Some(p) = sp::ex_relics_summon_result(source_id, obtained) {
        send_to_client(world, client_id, p);
    }
}

/// `RequestRelicsSummon`: a coupon from the window.
pub(crate) fn handle_summon(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(coupon_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(coupon) = world.data.relic_coupons.get(coupon_id).cloned() else {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AN_ERROR_HAS_OCCURRED_PLEASE_TRY_AGAIN_LATER,
        );
        return;
    };
    if account_var_int(world, oid, UNCONFIRMED_RELICS_COUNT, 0)
        == world.cfg.relic_system.unconfirmed_list_limit
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::SUMMON_COMPOUND_IS_UNAVAILABLE_AS_YOU_HAVE_MORE_THAN_100_UNCONFIRMED_DOLLS,
        );
        return;
    }
    if inventory::carried_item(world, oid, coupon_id)
        .and_then(|item_oid| {
            inventory::destroy_item_with_message(world, client_id, oid, item_oid, 1)
        })
        .is_none()
    {
        send_sm_bare_to_client(world, client_id, sm_ids::FAILURE_ALL_ITEMS_HAVE_DISAPPEARED);
        return;
    }
    let Some(obtained) = relics_from_coupon(world, &coupon) else {
        return;
    };
    if obtained.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AN_ERROR_HAS_OCCURRED_PLEASE_TRY_AGAIN_LATER,
        );
        return;
    }
    for &relic_id in &obtained {
        acquire_relic(world, client_id, oid, relic_id);
    }
    finish_summon(world, client_id, oid, coupon.item_id, &obtained);
}

/// `RequestRelicsIdSummon`: a summon category, paid for silently. The
/// price id the client sends is not read.
pub(crate) fn handle_id_summon(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(category_id), Some(_)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(category) = world.data.relics.summon_category(category_id).cloned() else {
        return;
    };
    if !inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        category.price_id,
        category.price_count,
        false,
    ) {
        return;
    }
    let obtained: Vec<i32> = (0..category.summon_count)
        .map(|_| relic_by_summon(world))
        .collect();
    if obtained.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AN_ERROR_HAS_OCCURRED_PLEASE_TRY_AGAIN_LATER,
        );
        return;
    }
    for &relic_id in &obtained {
        acquire_relic(world, client_id, oid, relic_id);
    }
    finish_summon(world, client_id, oid, category.id, &obtained);
}

/// `RequestRelicsSummonCloseUI`: the summon request ends.
pub(crate) fn handle_summon_close_ui(world: &mut World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id) {
        world.objects.remove_component::<RelicSummonRequest>(&oid);
    }
}

/// `handlers/items/RelicSummonCoupon`: the coupon used from the bag. It
/// neither stores nor lists the relics; the logout stores them.
pub(crate) fn use_summon_coupon(
    world: &mut World,
    client_id: u32,
    oid: i32,
    item_oid: i32,
) -> bool {
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&oid)
        || world.objects.has_component::<RelicSummonRequest>(&oid)
    {
        return false;
    }
    // The limit is 100 here whatever `RelicUnconfirmedListLimit` says.
    if account_var_int(world, oid, UNCONFIRMED_RELICS_COUNT, 0) == 100 {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::SUMMON_COMPOUND_IS_UNAVAILABLE_AS_YOU_HAVE_MORE_THAN_100_UNCONFIRMED_DOLLS,
        );
        return false;
    }
    let coupon = inventory::item_id_of(world, oid, item_oid)
        .and_then(|item_id| world.data.relic_coupons.get(item_id).cloned());
    let Some(coupon) = coupon.filter(|_| {
        inventory::destroy_item_with_message(world, client_id, oid, item_oid, 1).is_some()
    }) else {
        send_sm_bare_to_client(world, client_id, sm_ids::FAILURE_ALL_ITEMS_HAVE_DISAPPEARED);
        return false;
    };
    world.objects.add_components(&oid, RelicSummonRequest);
    let Some(obtained) = relics_from_coupon(world, &coupon) else {
        return false;
    };
    if obtained.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AN_ERROR_HAS_OCCURRED_PLEASE_TRY_AGAIN_LATER,
        );
        return false;
    }
    for &relic_id in &obtained {
        acquire_relic(world, client_id, oid, relic_id);
    }
    if let Some(p) = sp::ex_relics_summon_result(coupon.item_id, &obtained) {
        send_to_client(world, client_id, p);
    }
    true
}

/// A weighted pick over the relics of a grade by their compound chance
/// against `grade`, with Java's fallback when no relic is picked.
fn relic_by_compound_chance(
    world: &World,
    of: RelicGrade,
    grade: RelicGrade,
    fallback_bound: impl Fn(usize) -> usize,
) -> i32 {
    let data = &world.data.relics;
    let relics: Vec<(i32, i64)> = data
        .by_grade(of)
        .map(|r| (r.id, data.compound_chance(r.id, grade)))
        .collect();
    let total = relics.iter().map(|&(_, w)| w).sum::<i64>().max(1);
    let rng = world.roll_i64(total);
    let mut cumulative = 0;
    for &(id, weight) in &relics {
        cumulative += weight;
        if rng < cumulative {
            return id;
        }
    }
    let pick = world.roll(fallback_bound(relics.len()) as i32) as usize;
    relics.get(pick).map_or(0, |&(id, _)| id)
}

/// `RelicData.getRelicByCompound`: a roll of 100 against the next grade's
/// summed weights (at most 100) picks the grade, then a relic of it by
/// compound chance. `None` where Java throws: no next grade, or none of its
/// relics.
fn relic_by_compound(world: &World, grade: RelicGrade) -> Option<(bool, i32)> {
    let success_grade = RelicGrade::from_ordinal(grade.ordinal() + 1)?;
    let data = &world.data.relics;
    data.by_grade(success_grade).next()?;
    let success_weight: i64 = data
        .by_grade(success_grade)
        .map(|r| {
            let div = r.compound_up_grade_chance_modifier.max(1.0);
            let scaled = (r.summon_chance / 100_000_000).max(1);
            ((scaled as f32 / div) as i64).max(1)
        })
        .sum();
    let success = i64::from(world.roll(100)) < success_weight.min(100);
    let result_grade = if success { success_grade } else { grade };
    if data.by_grade(result_grade).next().is_none() {
        return Some((success, 0));
    }
    // The fallback rolls one short of the list, as Java's does.
    let id = relic_by_compound_chance(world, result_grade, grade, |n| n.saturating_sub(1));
    Some((success, id))
}

/// `RelicData.getGuaranteedRelicByCompound`: a relic of the next grade by
/// compound chance, or 0 for none. `None` where Java throws: no next grade.
fn guaranteed_relic_by_compound(world: &World, grade: RelicGrade) -> Option<i32> {
    let success_grade = RelicGrade::from_ordinal(grade.ordinal() + 1)?;
    if world.data.relics.by_grade(success_grade).next().is_none() {
        return Some(0);
    }
    Some(relic_by_compound_chance(world, success_grade, grade, |n| n))
}

/// `RequestRelicsCombination`: `count / 4` compounds of `grade`, paid by
/// the grade's fee per compound, each taking one of every ingredient and
/// adding a point to the grade's slot.
pub(crate) fn handle_combination(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(grade_ordinal), Some(used_count)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let ingredients: Vec<i32> = std::iter::from_fn(|| r.read_i32()).collect();
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let attempts = used_count / 4;
    let unconfirmed = relics_of(world, oid).map_or(0, |r| {
        r.relics
            .iter()
            .filter(|r| r.index >= sp::UNCONFIRMED_INDEX && r.count == 1)
            .count()
    }) as i32;
    if unconfirmed == world.cfg.relic_system.unconfirmed_list_limit {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::SUMMON_COMPOUND_IS_UNAVAILABLE_AS_YOU_HAVE_MORE_THAN_100_UNCONFIRMED_DOLLS,
        );
        return;
    }
    // An unknown grade, or one with no fee, throws in Java.
    let Some(grade) = RelicGrade::from_ordinal(grade_ordinal) else {
        return;
    };
    let Some((fee_id, fee_count)) = world.data.relics.compound_fee(grade) else {
        return;
    };
    if !inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        fee_id,
        fee_count * i64::from(attempts),
        true,
    ) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUTO_COMPOUNDING_IS_CANCELLED_NOT_ENOUGH_MONEY,
        );
        return;
    }
    if let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) {
        for &id in &ingredients {
            if let Some(relic) = r
                .relics
                .iter_mut()
                .find(|r| r.relic_id == id && r.index < sp::UNCONFIRMED_INDEX)
                .filter(|r| r.count > 0)
            {
                relic.count -= 1;
            }
        }
    }
    let mut success_ids = Vec::new();
    let mut fail_ids = Vec::new();
    let pity_key = exchange_key(grade_ordinal);
    for _ in 0..attempts {
        let Some((success, relic_id)) = relic_by_compound(world, grade) else {
            return;
        };
        if success {
            success_ids.push(relic_id);
        } else {
            fail_ids.push(relic_id);
        }
        let name = crate::game_loop::character::client_settings::announce_name(world, oid);
        send_to_client(world, client_id, sp::ex_relics_announce(&name, relic_id));
        let pity = player_var_int(world, oid, &pity_key, 0);
        if pity < sp::RELIC_EXCHANGE_MAX_POINTS {
            set_player_var_int(world, oid, &pity_key, pity + 1);
        }
        let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) else {
            return;
        };
        let relic = match r.relics.iter_mut().find(|r| r.relic_id == relic_id) {
            Some(existing) => {
                existing.count += 1;
                *existing
            }
            None => {
                let relic = crate::db::RelicRow {
                    relic_id,
                    level: 0,
                    count: 0,
                    index: 0,
                    summon_time: 0,
                };
                r.relics.push(relic);
                relic
            }
        };
        if relic.index == 0
            && relics_of(world, oid).is_some_and(|r| !is_relic_registered(r, relic_id, relic.level))
        {
            send_collection_update(world, client_id, oid, relic_id, relic.level);
        }
    }
    if success_ids.len() > fail_ids.len() {
        send_to_client(
            world,
            client_id,
            sp::ex_show_screen_message_styled(
                "Relics compound has failed.",
                2,
                5000,
                0,
                true,
                false,
            ),
        );
    }
    send_message(
        world,
        client_id,
        &format!("You obtained through compounding: {attempts} relics."),
    );
    send_message(
        world,
        client_id,
        &format!(
            "Relics compound summary: {} succeded and {} failed.",
            success_ids.len(),
            fail_ids.len()
        ),
    );
    send_to_client(
        world,
        client_id,
        sp::ex_relics_combination(&success_ids, &fail_ids),
    );
    if let Some(p) = list_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    send_to_client(world, client_id, exchange_list_packet(world, oid));
    if let Some(p) = point_info_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    store_relics(world, oid);
}

/// `RequestRelicsCombinationComplete`: the item list.
pub(crate) fn handle_combination_complete(world: &mut World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id) {
        inventory::send_inventory_item_list(world, oid);
    }
}

/// `RequestRelicsConfirmCombination`: every guaranteed compound the grade
/// slot's points pay for (165 / `RelicGuaranteedCompoundLimit` each), each
/// a relic of the next grade.
pub(crate) fn handle_confirm_combination(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(grade_ordinal) = PacketReader::new(body).read_i32() else {
        return;
    };
    let limit = world.cfg.relic_system.guaranteed_compound_limit;
    // A limit of 0 divides by zero in Java.
    if limit == 0 {
        return;
    }
    let points_per_attempt = sp::RELIC_EXCHANGE_MAX_POINTS / limit;
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let pity_key = exchange_key(grade_ordinal);
    let pity = player_var_int(world, oid, &pity_key, 0);
    if pity < points_per_attempt {
        return;
    }
    let attempts = pity / points_per_attempt;
    let Some(grade) = RelicGrade::from_ordinal(grade_ordinal) else {
        return;
    };
    let mut success_ids = Vec::new();
    for _ in 0..attempts {
        let Some(relic_id) = guaranteed_relic_by_compound(world, grade) else {
            return;
        };
        success_ids.push(relic_id);
        let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) else {
            return;
        };
        let (relic, listed_count) = match r.relics.iter_mut().find(|r| r.relic_id == relic_id) {
            // Java lists the new count plus one.
            Some(existing) => {
                existing.count += 1;
                (*existing, existing.count + 1)
            }
            None => {
                let relic = crate::db::RelicRow {
                    relic_id,
                    level: 0,
                    count: 0,
                    index: 0,
                    summon_time: 0,
                };
                r.relics.push(relic);
                (relic, 0)
            }
        };
        send_to_client(
            world,
            client_id,
            sp::ex_relics_update_list(1, relic_id, 0, listed_count),
        );
        if relics_of(world, oid).is_some_and(|r| !is_relic_registered(r, relic_id, relic.level)) {
            send_collection_update(world, client_id, oid, relic_id, relic.level);
        }
        let name = crate::game_loop::character::client_settings::announce_name(world, oid);
        send_to_client(world, client_id, sp::ex_relics_announce(&name, relic_id));
    }
    send_to_client(
        world,
        client_id,
        sp::ex_relics_combination(&success_ids, &[]),
    );
    set_player_var_int(world, oid, &pity_key, pity - attempts * points_per_attempt);
    if let Some(p) = point_info_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    if let Some(p) = list_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    send_to_client(world, client_id, exchange_list_packet(world, oid));
    store_relics(world, oid);
}

/// `RequestRelicsUpgrade`: the enchant fee, then a roll against the
/// ingredient count's chance raises a held relic below level 4. Every
/// ingredient spends one.
pub(crate) fn handle_upgrade(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(relic_id), Some(mut relic_level), Some(count)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let mut ingredients = Vec::new();
    for _ in 0..count {
        let Some(id) = r.read_i32() else {
            return;
        };
        ingredients.push(id);
    }
    // `ENCHANT_CHANCES.get(count - 1)` throws in the read for any other
    // count, and the packet is dropped.
    let Some(chance) = usize::try_from(count - 1)
        .ok()
        .and_then(|i| world.data.relics.enchant_chances.get(i).copied())
    else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((fee_id, fee_count)) = world.data.relics.enchant_fee else {
        return;
    };
    if !inventory::destroy_item_by_item_id(world, client_id, oid, fee_id, fee_count, true) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    let success = world.roll(100) < chance;
    let upgraded = world
        .objects
        .get_component_mut::<PlayerRelics>(&oid)
        .and_then(|r| {
            r.relics
                .iter_mut()
                .find(|r| r.relic_id == relic_id && r.index < sp::UNCONFIRMED_INDEX)
        })
        .filter(|r| r.level < 4)
        .map(|r| {
            if success {
                r.level += 1;
            }
            *r
        });
    if let Some(relic) = upgraded {
        relic_level = relic.level;
        send_to_client(
            world,
            client_id,
            sp::ex_relics_update_list(1, relic_id, relic.level, relic.count),
        );
        if relics_of(world, oid).is_some_and(|r| !is_relic_registered(r, relic_id, relic.level)) {
            send_collection_update(world, client_id, oid, relic_id, relic.level);
        }
    }
    if let Some(r) = world.objects.get_component_mut::<PlayerRelics>(&oid) {
        for &id in &ingredients {
            if let Some(relic) = r
                .relics
                .iter_mut()
                .find(|r| r.relic_id == id)
                .filter(|r| r.count > 0)
            {
                relic.count -= 1;
            }
        }
    }
    store_relics(world, oid);
    // An unknown relic throws in `giveRelicSkill`.
    if world.data.relics.get(relic_id).is_none() {
        return;
    }
    give_relic_skill(world, oid, relic_id, relic_level);
    if let Some(p) = list_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    send_to_client(
        world,
        client_id,
        sp::ex_relics_upgrade(success, relic_id, relic_level),
    );
}

/// `RequestRelicsExchange`: the slot's points out of 165.
pub(crate) fn handle_exchange(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(index), Some(relic_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let remain = player_var_int(world, oid, &exchange_key(index), 0);
    send_to_client(
        world,
        client_id,
        sp::ex_relics_exchange(index, true, remain, sp::RELIC_EXCHANGE_MAX_POINTS, relic_id),
    );
}

/// `RequestRelicsExchangeConfirm`: a full slot is emptied, and gives
/// nothing (Java's delivery is a TODO).
pub(crate) fn handle_exchange_confirm(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(index), Some(relic_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let key = exchange_key(index);
    if player_var_int(world, oid, &key, 0) < sp::RELIC_EXCHANGE_MAX_POINTS {
        send_to_client(
            world,
            client_id,
            sp::ex_relics_exchange_confirm(index, false, relic_id),
        );
        return;
    }
    set_player_var_int(world, oid, &key, 0);
    if let Some(p) = point_info_packet(world, oid) {
        send_to_client(world, client_id, p);
    }
    send_to_client(
        world,
        client_id,
        sp::ex_relics_exchange_confirm(index, true, relic_id),
    );
}
