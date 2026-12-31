//! Servitors — the summoned-creature half of G29.
//!
//! Java models a servitor as a `Summon` (a `Creature` subclass) owned by a
//! player. This port reuses the existing NPC entity and marks it with a
//! [`ServitorOf`] component instead: a servitor is already "an NPC with a
//! template, stats, position and an AI", and the only genuinely new state is
//! the owner link and the lifetime.
//!
//! **Scope of this slice:** summoning, ownership, unsummon and the owner's
//! `PetInfo` view. The servitor stands where it was summoned; follow/attack AI
//! and the `SummonInfo` packet that shows it to *other* players are separate
//! slices (see `PLAN_G29_SERVITOR_SUMMON.md`).

mod ai;
mod death;
pub(crate) mod evolve;
mod exp;
mod feeding;
mod lifetime;
pub(crate) mod pet;
mod pet_items;
pub(crate) mod pet_name;
mod restore;
mod shots;
mod stats;
pub(crate) mod tamed_beast;

use crate::game_loop::combat::pvp::flag_of;
use crate::game_loop::helpers::restore_hp_mp;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
pub(crate) use ai::{
    all_servitors_defend, avoid_attack, defend_owner, handle_pet_action, handle_servitor_action,
    on_owner_death, servitor_follow_tick, set_immobilized_follow, summon_attack, summon_avoid_run,
    summon_cast_intention, summon_cast_think, summon_follows, summon_idle, summon_stop,
    summon_use_magic,
};
#[cfg(test)]
pub(crate) use ai::{summon_attack_order, summon_toggle_follow, use_servitor_skill};
use commons::network::PacketWriter;
use data::model::components::space::{Collision, Position};
use data::model::components::stats::{CombatStats, Speeds, Vitals};
use data::model::components::summons::ServitorOf;
pub(crate) use death::{
    hand_hate_to_owner, pet_decay, pet_do_die, pet_restore_exp, store_effects_on_death,
};
pub(crate) use exp::{
    add_pet_exp, admin_add_pet_level, admin_add_servitor_level, servitor_exp, split_exp_with_pet,
    sync_collar_enchant, sync_pet_level_with_owner,
};
#[cfg(test)]
pub(crate) use feeding::apply_feed;
use feeding::npc_template_id;
pub(crate) use feeding::{
    handle_feed_tick, handle_get_item_from_pet, handle_give_item_to_pet, handle_pet_use_item,
    is_hungry, is_uncontrollable, send_pet_item_list, start_feed,
};
use lifetime::notify_owner;
pub(crate) use lifetime::{
    broadcast_summon_info, handle_life_tick, on_owner_leave_world, summon_info_packet,
};
use network::server_packets;
pub(crate) use pet::{
    active_pet_collar, equip_pet_item, handle_request_pet_get_item, pet_of, pet_pickup_think,
    summon_pet, sync_pet_row,
};
pub(crate) use restore::{restore_pet_on_login, restore_servitor_on_login, sync_summon_row};
pub(crate) use shots::{
    blessed_spiritshot_charged, charge_blessed_spiritshot, is_blessed_beast_spiritshot,
    recharge_shots, recharge_spiritshots, shots_per_hit, uncharge_soulshot, uncharge_spiritshot,
};
pub(crate) use stats::{ability_change_pump, recalculate_pet_stats, recompute_servitors};

/// Java's `Servitor.run()` period — a fixed `usedtime = 5000` ms.
const LIFE_TICK_SECS: u64 = 5;

/// Java's default `consumeItemInterval`:
///
/// ```java
/// final int consumeItemInterval = (_consumeItemInterval > 0 ? _consumeItemInterval
///     : (template.getRace() != Race.SIEGE_WEAPON ? 240 : 60)) * 1000;
/// ```
///
/// **240 s for an ordinary servitor, 60 s for a siege weapon.** The split is
/// not decoration: Summon Siege Golem (13) is learnable and costs 40 C-grade
/// gemstones a go, so running it on the ordinary interval quarters the price of
/// the most expensive summon in the game.
///
/// No skill on this dist declares a `consumeItemInterval` of its own, so the
/// default arm is the whole of it.
const CONSUME_INTERVAL_SECS: u64 = 240;
const SIEGE_WEAPON_CONSUME_INTERVAL_SECS: u64 = 60;

/// The consume period for one servitor — [`CONSUME_INTERVAL_SECS`] unless the
/// template's `<race>` is `SIEGE_WEAPON`.
fn consume_interval_secs(world: &World, npc_id: i32) -> u64 {
    let siege_weapon = world
        .data
        .npc_data
        .get(npc_id)
        .and_then(|t| t.race)
        .is_some_and(|r| r == data::enums::Race::SiegeWeapon as i32);
    if siege_weapon {
        SIEGE_WEAPON_CONSUME_INTERVAL_SECS
    } else {
        CONSUME_INTERVAL_SECS
    }
}

/// The `Summon` constructor's spawn scatter: `Rnd.get(-100, 100)` on each axis.
const SPAWN_OFFSET: i32 = 100;

/// Java's leash: further than this from its owner and the servitor is forced
/// back into follow, regardless of what it was doing.
const LEASH_DISTANCE: f64 = 2000.0;

/// The Sin Eater's display id — the one species Java summons at its *owner's*
/// level rather than its template level (`Pet`'s three-arg constructor).
const SIN_EATER_DISPLAY_ID: i32 = 12564;

/// The summon half of `Player.setTeam`: the summons wear their owner's team
/// (`Summon.getTeam`), so the pet and each servitor `broadcastStatusUpdate`
/// (`updateAndBroadcastStatus(1)`: the owner's `PetSummonInfo` and
/// `PetStatusUpdate`, everyone else's `SummonInfo`). Pet first, as Java.
pub(crate) fn broadcast_team_to_summons(world: &mut World, owner_oid: i32) {
    let mut summons: Vec<i32> = pet_of(world, owner_oid).into_iter().collect();
    summons.extend(servitors_of(world, owner_oid));
    for summon in summons {
        send_pet_info(world, owner_oid, summon, PetInfoKind::Default);
        broadcast_summon_info(world, summon, false);
    }
}

/// The owner's servitors and pet.
pub(crate) fn summons_of(world: &World, owner_oid: i32) -> Vec<i32> {
    let mut all = servitors_of(world, owner_oid);
    all.extend(pet_of(world, owner_oid));
    all
}

/// Java `Player.getServitors().values()` — the owner's live servitors, pet
/// excluded, in summon order.
pub(crate) fn servitors_of(world: &World, owner_oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<data::model::components::summons::SummonRef>(&owner_oid)
        .map(|r| {
            // Validated on read: a despawn path that forgot to clear the link
            // drops out here rather than leaving a dangling id.
            r.servitors
                .iter()
                .copied()
                .filter(|oid| world.objects.has_component::<data::model::npc::Npc>(oid))
                .collect()
        })
        .unwrap_or_default()
}

/// Java `Player.getFirstServitor()` (and `getAnyServitor()`, the same pick
/// here): the first of [`servitors_of`].
pub(crate) fn first_servitor(world: &World, owner_oid: i32) -> Option<i32> {
    servitors_of(world, owner_oid).first().copied()
}

/// The inverse of [`servitor_of`] — given a servitor, who owns it. The owner
/// link lives on the servitor as `ServitorOf`, which is also what makes Java's
/// `canStart` (`effected.isSummon()`) expressible: no component, not a
/// servitor, no owner.
pub(crate) fn owner_of(world: &World, servitor_oid: i32) -> Option<i32> {
    let servitor = world.comp_opt::<ServitorOf>(servitor_oid);
    servitor.map(|s| s.owner_object_id)
}

/// `Summon.instant` — spawn a servitor for `owner_oid`.
///
/// Java unsummons any existing servitors first (`player.getServitors().values()
/// .forEach(s -> s.unSummon(player))`), so re-casting swaps rather than stacks.
/// `SummonMulti` is the same spawn without that step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn summon_servitor(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    reference_skill: i32,
    life_time: i32,
    consume_item_id: i32,
    consume_item_count: i64,
) -> Option<i32> {
    // Players only (Java's `if (!effected.isPlayer()) return`).
    world
        .objects
        .get_component::<data::model::Player>(&owner_oid)?;
    // `getServitors().values().forEach(s -> s.unSummon(player))`: servitors
    // only, a pet stays out.
    for servitor in servitors_of(world, owner_oid) {
        unsummon(world, servitor);
    }
    spawn_servitor(
        world,
        owner_oid,
        npc_id,
        reference_skill,
        life_time,
        (consume_item_id, consume_item_count),
        0,
    )
}

/// `SummonMulti.instant` — another servitor beside those already out, if
/// its `summon_points` still fit under the owner's `MAX_SUMMON_POINTS`.
pub(crate) fn summon_multi(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    reference_skill: i32,
    life_time: i32,
    consume_item: (i32, i64),
    summon_points: i32,
) -> Option<i32> {
    world
        .objects
        .get_component::<data::model::Player>(&owner_oid)?;
    if summon_points_used(world, owner_oid) + summon_points > max_summon_points(world, owner_oid) {
        return None;
    }
    spawn_servitor(
        world,
        owner_oid,
        npc_id,
        reference_skill,
        life_time,
        consume_item,
        summon_points,
    )
}

/// Java `Player.getSummonPoints()` — what the servitors out cost together.
pub(crate) fn summon_points_used(world: &World, owner_oid: i32) -> i32 {
    servitors_of(world, owner_oid)
        .iter()
        .filter_map(|oid| world.objects.get_component::<ServitorOf>(oid))
        .map(|l| l.summon_points)
        .sum()
}

/// Java `Player.getMaxSummonPoints()` — the `MAX_SUMMON_POINTS` stat.
pub(crate) fn max_summon_points(world: &World, owner_oid: i32) -> i32 {
    crate::game_loop::helpers::stat_value(
        world,
        owner_oid,
        data::model::stats::Stat::MaxSummonPoints,
        0.0,
    ) as i32
}

/// The spawn both summon effects share: Java's `new Servitor(...)` through
/// `spawnMe()`.
fn spawn_servitor(
    world: &mut World,
    owner_oid: i32,
    npc_id: i32,
    reference_skill: i32,
    life_time: i32,
    (consume_item_id, consume_item_count): (i32, i64),
    summon_points: i32,
) -> Option<i32> {
    let pos = maybe_position(world, owner_oid)?;
    // The `Summon` constructor: "Make sure summon does not spawn in a wall" —
    // the owner's spot plus `Rnd.get(-100, 100)` on x, then on y, walked
    // through `GeoEngine.getValidLocation` from the owner. The heading is the
    // owner's (`summon.setHeading(player.getHeading())`).
    let (tx, ty) = (
        pos.x + world.roll(SPAWN_OFFSET * 2 + 1) - SPAWN_OFFSET,
        pos.y + world.roll(SPAWN_OFFSET * 2 + 1) - SPAWN_OFFSET,
    );
    let (x, y, z) = world
        .geo_of(owner_oid)
        .get_valid_location(pos.x, pos.y, pos.z, tx, ty, pos.z);
    let servitor_oid =
        crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, pos.heading)?;

    // `lifeTime <= 0` → Java's `Integer.MAX_VALUE` ("Classic hack. Resummon
    // upon entering game."), i.e. no expiry while the session lasts.
    let expires_at_tick = if life_time > 0 {
        world.tick + (life_time as u64) * TICKS_PER_SECOND
    } else {
        u64::MAX
    };
    // "Summons must have their master buffs upon spawn." Before the owner
    // link goes on, as Java applies them before `spawnMe()`: the summon is
    // not in anyone's view yet, so no info packet rides on each buff.
    copy_owner_buffs(world, owner_oid, servitor_oid);
    world.set_summon_owner(
        servitor_oid,
        ServitorOf {
            owner_object_id: owner_oid,
            reference_skill,
            expires_at_tick,
            life_time_secs: life_time,
            // Java: a fresh summon follows (`getFollowStatus()` defaults true).
            following: true,
            defending: false,
            consume_item_id,
            consume_item_count,
            // `Servitor.run` runs at once (delay 0) and takes its 5 s off
            // `_consumeItemIntervalRemaining` on that first run too, so the
            // first payment falls one period less one tick after the spawn
            // (235 s, 55 s for a siege weapon); every later one a full period
            // after the last.
            next_consume_tick: if consume_item_id > 0 {
                world.tick
                    + (consume_interval_secs(world, npc_id) - LIFE_TICK_SECS) * TICKS_PER_SECOND
            } else {
                u64::MAX
            },
            summon_points,
        },
    );
    // Now a playable: its stats again, under the player caps.
    crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, servitor_oid);
    // `summon.setCurrentHp(getMaxHp()); setCurrentMp(getMaxMp())`.
    restore_hp_mp(world, servitor_oid);
    add_servitor_link(world, owner_oid, servitor_oid);
    // `spawnMe()` → `Summon.onSpawn` → `restoreEffects()`: the buffs it was
    // last put away with.
    restore::restore_effects(world, servitor_oid);
    // `summon.setRunning()`.
    if let Some(sp) = world.objects.get_component_mut::<Speeds>(&servitor_oid) {
        sp.running = true;
    }
    // `Servitor.onSpawn`: `scheduleAtFixedRate(this, 0, 5000)` — the first
    // run is immediate, then every 5 s.
    world.scheduler.schedule(
        world.tick,
        crate::game_loop::scheduler::ScheduledTask::ServitorLifeTick { servitor_oid },
    );
    send_pet_info(world, owner_oid, servitor_oid, PetInfoKind::Summoned);
    // Everyone else nearby gets `SummonInfo` with the spawn animation — Java's
    // `setShowSummonAnimation(true)` before `spawnMe()`.
    broadcast_summon_info(world, servitor_oid, true);
    send_spawn_relations(world, owner_oid, servitor_oid);
    crate::game_loop::quests::dispatch::notify_summon_spawn(world, owner_oid, servitor_oid, npc_id);
    Some(servitor_oid)
}

/// `Summon.instant` / `SummonMulti.instant`: every buff on the owner that is
/// not negative, not a transformation and `isSharedWithSummon` lands on the
/// new servitor with the time it has left (`sk.applyEffects(player, summon,
/// false, effect.getTime())`).
///
/// A passive never lands through that call in Java (`applyEffects` adds the
/// continuous half only for a toggle or a continuous skill), so it is skipped
/// here. Toggles are skipped too: Java does hand them over, but a toggle's
/// upkeep on this port is driven by its caster's own tick chain, which a
/// servitor does not run.
fn copy_owner_buffs(world: &mut World, owner_oid: i32, servitor_oid: i32) {
    use data::model::skill::target::OperateType;
    let buffs: Vec<(i32, i32, u64)> = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&owner_oid)
        .map(|b| {
            b.0.iter()
                .filter(|b| !b.passive)
                .map(|b| (b.skill_id, b.skill_level, b.expires_at_tick))
                .collect()
        })
        .unwrap_or_default();
    for (skill_id, skill_level, expires_at_tick) in buffs {
        let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, skill_level)
        else {
            continue;
        };
        if skill.is_bad()
            || skill.abnormal_type == "TRANSFORM"
            || skill.abnormal_type == "CHANGEBODY"
            || !skill.shared_with_summon
            || matches!(
                skill.operate_type,
                OperateType::Passive | OperateType::Toggle
            )
        {
            continue;
        }
        // `BuffInfo.getTime()`: whole seconds left.
        let remaining = (expires_at_tick.saturating_sub(world.tick) / TICKS_PER_SECOND) as i32;
        if remaining <= 0 {
            continue;
        }
        crate::game_loop::skills::effects::apply_continuous_effects(
            world,
            owner_oid,
            servitor_oid,
            &skill,
            Some(remaining),
        );
    }
}

/// The tail of `Summon.onSpawn` past `updateAndBroadcastStatus(0)`:
/// `RelationChanged` for the summon to its owner and to every player who can
/// see the owner, then `ExPartyPetWindowAdd` to the rest of the party.
///
/// The summon's reputation and pvp flag are its owner's
/// (`Summon.getReputation` / `getPvpFlag`), and so is whether it can be
/// attacked (`Summon.isAutoAttackable`).
pub(crate) fn send_spawn_relations(world: &World, owner_oid: i32, summon_oid: i32) {
    use data::model::components::space::RegionCell;
    let Some(owner) = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
    else {
        return;
    };
    let reputation = owner.reputation;
    let pvp_flag = flag_of(world, owner_oid);
    // `new RelationChanged(this, _owner.getRelation(_owner), false)`.
    send_to_player(
        world,
        owner_oid,
        server_packets::relation_changed(
            summon_oid,
            crate::game_loop::character::player_info::relation_to(world, owner_oid, owner_oid),
            false,
            reputation,
            pvp_flag,
        ),
    );
    if let Some(region) = world
        .objects
        .get_component::<RegionCell>(&owner_oid)
        .map(|r| r.0)
    {
        let instance = crate::game_loop::helpers::instance_of(world, owner_oid);
        for cs in world.clients.values() {
            let crate::game_loop::session::ClientSession::InGame(session) = cs else {
                continue;
            };
            let viewer = session.player_object_id();
            if viewer == owner_oid
                || crate::game_loop::helpers::instance_of(world, viewer) != instance
                || !world
                    .objects
                    .get_component::<RegionCell>(&viewer)
                    .is_some_and(|vr| data::model::region::regions_adjacent(region, vr.0))
            {
                continue;
            }
            cs.send(server_packets::relation_changed(
                summon_oid,
                crate::game_loop::character::player_info::relation_to(world, owner_oid, viewer),
                crate::game_loop::combat::pvp::is_player_auto_attackable(world, viewer, owner_oid),
                reputation,
                pvp_flag,
            ));
        }
    }
    if let Some(party_id) = crate::game_loop::party::command_channel::party_id_of(world, owner_oid)
        && let Some(pkt) = party_pet_window(world, owner_oid, summon_oid, true)
    {
        crate::game_loop::party::broadcast_to_party(world, party_id, &pkt, Some(owner_oid));
    }
}

/// `ExPartyPetWindowAdd` (`add`) or `ExPartyPetWindowUpdate` for one summon.
fn party_pet_window(world: &World, owner_oid: i32, summon_oid: i32, add: bool) -> Option<Vec<u8>> {
    let display_id = world
        .objects
        .get_component::<data::model::npc::Npc>(&summon_oid)?
        .template(&world.data)?
        .display_id;
    let v = world.objects.get_component::<Vitals>(&summon_oid)?;
    let summon_type = summon_type(world, summon_oid);
    Some(server_packets::ex_party_pet_window(
        add,
        summon_oid,
        display_id,
        summon_type,
        owner_oid,
        v,
    ))
}

/// The summon-type discriminator every summon packet carries
/// (`PetSummonInfo`, `PetStatusUpdate`, `PetStatusShow`, `PetDelete`,
/// `ExPartyPetWindow*`): Java's `Servitor.getSummonType()` = 1,
/// `Pet.getSummonType()` = 2. The party-window rows in
/// `party::summon_views` carry the same pair. (`PartySpelled` is the one
/// packet with the other order — pet 1, servitor 2 — written in
/// `skills::effects::icons`.)
pub(crate) fn summon_type(world: &World, summon_oid: i32) -> u8 {
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid)
    {
        2
    } else {
        1
    }
}

/// `Summon.unSummon` — remove one summon, servitor or pet, from the world
/// and from its owner's links.
///
/// Returns the object id that went away, so callers can report it.
pub(crate) fn unsummon(world: &mut World, summon_oid: i32) -> Option<i32> {
    let owner_oid = world
        .objects
        .get_component::<ServitorOf>(&summon_oid)?
        .owner_object_id;
    // `storeEffect(true)`: what it carries now is what it comes back with.
    restore::store_effects(world, summon_oid, true);
    remove_summon_link(world, owner_oid, summon_oid);
    // `owner.sendPacket(new PetDelete(getSummonType(), getObjectId()))`, then
    // `ExPartyPetWindowDelete` to the rest of the party.
    let summon_type = summon_type(world, summon_oid);
    send_to_player(
        world,
        owner_oid,
        server_packets::pet_delete(i32::from(summon_type), summon_oid),
    );
    if let Some(party_id) = crate::game_loop::party::command_channel::party_id_of(world, owner_oid)
    {
        crate::game_loop::party::broadcast_to_party(
            world,
            party_id,
            &server_packets::ex_party_pet_window_delete(summon_oid, summon_type, owner_oid),
            Some(owner_oid),
        );
    }
    // `if (getInventory() != null && getInventory().getSize() > 0)`: a pet
    // put away still carrying things tells its owner the collar is now locked
    // (`setPetInvItems(true)`). The flag itself is not kept: the collar gates
    // (`item_lock::is_available`, the drop refusal) read the pet bag, which
    // stays on the owner, so they see exactly what Java's flag records.
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid)
        && world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner_oid)
            .is_some_and(|inv| !inv.0.items().is_empty())
    {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            owner_oid,
            server_packets::sm_ids::THERE_ARE_ITEMS_IN_YOUR_PET_INVENTORY_RENDERING_YOU_UNABLE_TO_SELL_TRADE_DROP_PET_SUMMONING_ITEMS_PLEASE_EMPTY_YOUR_PET_INVENTORY,
        );
    }
    // A cast it was still walking towards goes with it.
    world
        .objects
        .remove_component::<data::model::components::summons::SummonCastOrder>(&summon_oid);
    let region = world
        .objects
        .get_component::<data::model::components::space::RegionCell>(&summon_oid)?
        .0;
    crate::game_loop::npc::death::despawn_npc(world, summon_oid, region);
    // `if (owner != null)`: the owner's Beast shots stop auto-using.
    shots::disable_beast_auto_shots(world, owner_oid);
    Some(summon_oid)
}

/// `Player.onTeleported`'s summon step: the pet and every servitor are
/// teleported onto their owner (`teleToLocation(getLocation(), false)` — the
/// exact spot), move into the owner's instance, drop what they were doing,
/// come off Hold and trail the owner again; then `updateAndBroadcastStatus`.
pub(crate) fn on_owner_teleported(world: &mut World, owner_oid: i32) {
    let Some(pos) = maybe_position(world, owner_oid) else {
        return;
    };
    for summon in pet_of(world, owner_oid)
        .into_iter()
        .chain(servitors_of(world, owner_oid))
    {
        teleport_summon(world, owner_oid, summon, (pos.x, pos.y, pos.z), 0);
        ai::follow_after_teleport(world, summon);
        // `updateAndBroadcastStatus(0)`: the owner's `PetSummonInfo` with
        // the teleported value, `PetStatusUpdate` and the party rows (the
        // onlookers have it through the re-introduction).
        send_pet_info(world, owner_oid, summon, PetInfoKind::Teleported);
    }
}

/// `Player.doRevive`'s summon step: an owner revived inside a peace zone
/// pulls the pet to them, and every servitor that is not standing on an
/// active siege field (`teleToLocation(this, true)` — scattered by
/// `MaxOffsetOnTeleport`). The AI is not touched.
pub(crate) fn on_owner_revived(world: &mut World, owner_oid: i32) {
    if !crate::game_loop::space::zones::in_zone(world, owner_oid, data::zone_data::ZoneKind::Peace)
    {
        return;
    }
    let Some(pos) = maybe_position(world, owner_oid) else {
        return;
    };
    let pet = pet_of(world, owner_oid);
    let servitors: Vec<i32> = servitors_of(world, owner_oid)
        .into_iter()
        .filter(|&s| crate::game_loop::combat::pvp::active_siege_residence(world, s).is_none())
        .collect();
    for summon in pet.into_iter().chain(servitors) {
        // `summon.teleToLocation(this, true)`: the owner's spot, scattered.
        let spot = crate::game_loop::combat::death::restart::scattered_spot(
            world,
            summon,
            (pos.x, pos.y, pos.z),
            false,
        );
        teleport_summon(world, owner_oid, summon, spot, 0);
    }
}

/// `summon.teleToLocation(loc)` called on the summon itself (Orfen's
/// `onSkillSee` pull), not from its owner's teleport: `Creature.teleToLocation`'s
/// prologue — one `ActionFailed` per casting bar (`Summon.sendPacket` goes to
/// the owner), `abortCast()` behind its nothing-selected gate,
/// `setTarget(null)`, `setIntention(ACTIVE)` — then [`teleport_summon`] with
/// the location's heading. The summon stays in its own instance
/// (`getInstanceWorld()`), which is its owner's.
pub(crate) fn teleport_summon_to(
    world: &mut World,
    summon_oid: i32,
    spot: (i32, i32, i32),
    heading: i32,
) {
    let Some(owner_oid) = owner_of(world, summon_oid) else {
        return;
    };
    send_to_player(world, owner_oid, server_packets::action_failed());
    send_to_player(world, owner_oid, server_packets::action_failed_bar(1));
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, summon_oid);
    crate::game_loop::combat::target::set_ref(world, summon_oid, None);
    ai::set_active(world, summon_oid);
    teleport_summon(world, owner_oid, summon_oid, spot, heading);
}

/// `Summon.teleToLocation` + `Summon.onTeleported`: vanish from the old spot,
/// appear at the new one in the owner's instance, and tell the owner's client
/// where it went (`TeleportToLocation`). The re-introduction is
/// `npc::introduce_npc`'s summon leg — `PetSummonInfo` with `PetStatusUpdate`
/// for the owner, `SummonInfo` for everyone else. A `heading` of 0 keeps the
/// summon's own (`if (heading != 0) setHeading(heading)`).
fn teleport_summon(
    world: &mut World,
    owner_oid: i32,
    summon_oid: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) {
    let Some(own_heading) = world
        .objects
        .get_component::<Position>(&summon_oid)
        .map(|p| p.heading)
    else {
        return;
    };
    let heading = if heading != 0 { heading } else { own_heading };
    // `setInstance(owner.getInstanceWorld())`.
    let instance = crate::game_loop::helpers::instance_of(world, owner_oid);
    if instance != crate::game_loop::helpers::instance_of(world, summon_oid) {
        if instance == 0 {
            world
                .objects
                .remove_component::<data::model::components::space::InstanceId>(&summon_oid);
        } else {
            world.objects.add_components(
                &summon_oid,
                data::model::components::space::InstanceId(instance),
            );
        }
    }
    crate::game_loop::npc::relocate_npc(world, summon_oid, x, y, z, heading);
    send_to_player(
        world,
        owner_oid,
        server_packets::teleport_to_location(summon_oid, x, y, z, heading),
    );
}

/// The `value` byte of `PetSummonInfo`: 0 = teleported, 1 = default,
/// 2 = summoned (Java sends 2 whenever `isShowSummonAnimation()`).
#[derive(Clone, Copy)]
pub(crate) enum PetInfoKind {
    Summoned,
    Default,
    Teleported,
}

/// `Summon.sendInfo(player)` for the owner — the summon coming (back) into
/// the owner's view: `PetSummonInfo(this, isDead() ? 0 : 1)` and, for a pet,
/// its `PetItemList`. Nothing else: the status window and the party rows are
/// `updateAndBroadcastStatus`'s ([`send_pet_info`]).
pub(crate) fn send_info_to_owner(world: &World, owner_oid: i32, summon_oid: i32) {
    let kind = if crate::game_loop::helpers::is_dead(world, summon_oid) {
        PetInfoKind::Teleported
    } else {
        PetInfoKind::Default
    };
    let info = build_pet_info(world, owner_oid, summon_oid, kind);
    crate::game_loop::helpers::send_any_to_player(world, owner_oid, info);
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&summon_oid)
    {
        send_pet_item_list(world, owner_oid);
    }
}

/// A summon's stats again: a pet's from its level row, any other from its
/// template.
pub(crate) fn recalculate_summon_stats(world: &mut World, summon_oid: i32) {
    if world.has::<data::model::components::summons::PetOf>(summon_oid) {
        recalculate_pet_stats(world, summon_oid);
    } else {
        crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, summon_oid);
    }
}

/// `updateAndBroadcastStatus(1)`: the owner's window and what everyone else sees.
pub(crate) fn show_summon(world: &mut World, owner_oid: i32, summon_oid: i32) {
    send_pet_info(world, owner_oid, summon_oid, PetInfoKind::Default);
    broadcast_summon_info(world, summon_oid, false);
}

/// `Summon.sendInfo` for the owner: `PetSummonInfo` (`PET_INFO`, 0xB2).
///
/// Other players get `SummonInfo` (0x8B, a masked packet) — not ported in this
/// slice, so a servitor is currently visible only to the player who summoned
/// it. That is a deliberate, documented narrowing, not an oversight.
///
/// Every caller on this port is the owner's half of
/// `Summon.updateAndBroadcastStatus`, which pairs the packet with
/// `PetStatusUpdate` and, in a party, `ExPartyPetWindowUpdate` for the other
/// members — so both ride along here.
pub(crate) fn send_pet_info(world: &World, owner_oid: i32, servitor_oid: i32, kind: PetInfoKind) {
    let Some(pkt) = build_pet_info(world, owner_oid, servitor_oid, kind) else {
        return;
    };
    send_to_player(world, owner_oid, pkt);
    if let Some(view) = pet_status_view(world, owner_oid, servitor_oid) {
        send_to_player(world, owner_oid, server_packets::pet_status_update(&view));
    }
    if let Some(party_id) = crate::game_loop::party::command_channel::party_id_of(world, owner_oid)
        && let Some(pkt) = party_pet_window(world, owner_oid, servitor_oid, false)
    {
        crate::game_loop::party::broadcast_to_party(world, party_id, &pkt, Some(owner_oid));
    }
}

/// The fed / max-fed pair of `PetSummonInfo` and `PetStatusUpdate`: a pet's
/// food bar, or a servitor's `getLifeTimeRemaining()` / `getLifeTime()` — in
/// **milliseconds** (the `Summon` effect stores `lifeTime * 1000`), and
/// `-1 / -1` for a servitor with no lifetime.
fn fed_pair(
    world: &World,
    servitor: &ServitorOf,
    pet: Option<data::model::components::summons::PetOf>,
) -> (i32, i32) {
    match pet {
        Some(p) => (p.fed, p.max_fed),
        None if servitor.life_time_secs > 0 => (
            remaining_life_ms(world, servitor),
            servitor.life_time_secs.saturating_mul(1000),
        ),
        None => (-1, -1),
    }
}

/// `Servitor.getLifeTimeRemaining()`, milliseconds.
pub(super) fn remaining_life_ms(world: &World, servitor: &ServitorOf) -> i32 {
    let ticks = servitor.expires_at_tick.saturating_sub(world.tick);
    (ticks.saturating_mul(1000) / TICKS_PER_SECOND).min(i32::MAX as u64) as i32
}

/// `getExpForThisLevel()` / `getExpForNextLevel()`: a pet's from its own
/// table, a servitor's from the players' one, both 0 at the top pet levels.
fn exp_bar_ends(world: &World, template_id: i32, is_pet: bool, level: i32) -> (i64, i64) {
    let max_pet_level = i32::from(world.data.experience.max_pet_level);
    let exp_for = |lvl: i32| {
        if is_pet {
            world
                .data
                .pet_data
                .get(template_id)
                .map_or(0, |t| t.exp_for_level(lvl))
        } else {
            world.data.experience.exp_for_level(lvl)
        }
    };
    let this_level = if level >= max_pet_level {
        0
    } else {
        exp_for(level)
    };
    let next_level = if level >= max_pet_level - 1 {
        0
    } else {
        exp_for(level + 1)
    };
    (this_level, next_level)
}

/// What both windows of a summon's owner are drawn from.
struct SummonParts<'a> {
    template: &'a data::npc_data::NpcTemplate,
    pos: &'a Position,
    vitals: &'a Vitals,
    servitor: &'a ServitorOf,
    /// `None` for a servitor.
    pet: Option<data::model::components::summons::PetOf>,
}

/// The parts of a live summon; `None` once any of them is gone.
fn summon_parts(world: &World, servitor_oid: i32) -> Option<SummonParts<'_>> {
    let npc: &data::model::npc::Npc = world.comp_opt(servitor_oid)?;
    Some(SummonParts {
        template: npc.template(&world.data)?,
        pos: world.comp_opt(servitor_oid)?,
        vitals: world.comp_opt(servitor_oid)?,
        servitor: world.comp_opt(servitor_oid)?,
        pet: world.comp_opt(servitor_oid).copied(),
    })
}

/// The fields of `PetStatusUpdate` for one summon.
fn pet_status_view(
    world: &World,
    owner_oid: i32,
    servitor_oid: i32,
) -> Option<server_packets::PetStatusView> {
    let SummonParts {
        template,
        pos,
        vitals,
        servitor,
        pet,
    } = summon_parts(world, servitor_oid)?;
    let title = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| p.name.clone())?;
    let (cur_fed, max_fed) = fed_pair(world, servitor, pet);
    let (level, exp) = pet.map_or_else(
        || {
            (
                template.level,
                servitor_exp(world, servitor_oid, template.level),
            )
        },
        |p| (p.level, p.exp),
    );
    let (exp_this_level, exp_next_level) = exp_bar_ends(world, template.id, pet.is_some(), level);
    Some(server_packets::PetStatusView {
        summon_type: i32::from(summon_type(world, servitor_oid)),
        object_id: servitor_oid,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        title,
        cur_fed,
        max_fed,
        cur_hp: vitals.cur_hp as i32,
        max_hp: vitals.max_hp,
        cur_mp: vitals.cur_mp as i32,
        max_mp: vitals.max_mp,
        level,
        exp,
        exp_this_level,
        exp_next_level,
    })
}

fn build_pet_info(
    world: &World,
    owner_oid: i32,
    servitor_oid: i32,
    kind: PetInfoKind,
) -> Option<Vec<u8>> {
    let SummonParts {
        template,
        pos,
        vitals,
        servitor,
        pet,
    } = summon_parts(world, servitor_oid)?;
    let cs = world.objects.get_component::<CombatStats>(&servitor_oid)?;
    let speeds = world.objects.get_component::<Speeds>(&servitor_oid)?;
    let collision = world.objects.get_component::<Collision>(&servitor_oid)?;
    let (owner_name, owner_reputation, owner_team) = world
        .objects
        .get_component::<data::model::Player>(&owner_oid)
        .map(|p| (p.name.clone(), p.reputation, p.team))?;

    // Java divides the wire speeds by `getMovementSpeedMultiplier()` (the
    // client multiplies them back), the run/walk pair water-aware: the same
    // fields and multiplier `UserInfo`/`CharInfo`/`SummonInfo` write.
    let mult = speeds.client_move_multiplier();
    let [run, walk, swim_run, swim_walk] = speeds.client_speed_fields();

    // For a **pet** this pair is the real food bar; for a servitor Java reuses
    // the same two fields for its remaining lifetime, which is what draws the
    // summon time bar.
    let (cur_fed, max_fed) = fed_pair(world, servitor, pet);
    // `Pet.getWeapon()` / `getArmor()`: what the pet wears in its right hand
    // and on its chest; 0 for a servitor.
    let (weapon, armor) = match pet {
        Some(_) => world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner_oid)
            .map_or((0, 0), |pi| {
                (
                    pi.0.paperdoll_item_id(data::model::inventory::PaperdollSlot::RHand),
                    pi.0.paperdoll_item_id(data::model::inventory::PaperdollSlot::Chest),
                )
            }),
        None => (0, 0),
    };

    let mut w = PacketWriter::new();
    w.write_u8(server_packets::opcodes::PET_INFO);
    // `getSummonType()` — see [`summon_type`] for the pair written here.
    w.write_u8(summon_type(world, servitor_oid));
    w.write_i32(servitor_oid);
    w.write_i32(template.display_id + 1_000_000);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(pos.heading);
    w.write_i32(cs.m_atk_spd);
    w.write_i32(cs.p_atk_spd);
    for v in [run, walk, swim_run, swim_walk, 0, 0, 0, 0] {
        w.write_i16(v); // run/walk, swim run/walk, fly-ground run/walk, fly run/walk
    }
    w.write_f64(mult);
    w.write_f64(attack_speed_multiplier(world, servitor_oid, template));
    w.write_f64(collision.radius);
    w.write_f64(collision.height);
    w.write_i32(weapon); // right hand weapon
    w.write_i32(armor); // body armor
    w.write_i32(0); // left hand weapon
    w.write_u8(match kind {
        PetInfoKind::Summoned => 2,
        PetInfoKind::Default => 1,
        PetInfoKind::Teleported => 0,
    });
    w.write_i32(-1); // NPCString id
    // A pet sends its own name (empty until named); a servitor its
    // template's only when the template is server-side named.
    let pet_name = if pet.is_some() {
        crate::game_loop::servitor::pet::summon_pet_name(world, servitor_oid).unwrap_or_default()
    } else if template.server_side_name {
        template.name.clone()
    } else {
        String::new()
    };
    w.write_string(&pet_name);
    w.write_i32(-1); // NPCString id
    w.write_string(&owner_name); // the title slot carries the owner's name
    // `Summon.getPvpFlag()` / `getReputation()`: the owner's.
    w.write_u8(flag_of(world, owner_oid));
    w.write_i32(owner_reputation);
    w.write_i32(cur_fed);
    w.write_i32(max_fed);
    w.write_i32(vitals.cur_hp as i32);
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_mp as i32);
    w.write_i32(vitals.max_mp);
    // `getStat().getSp()`, `getLevel()`, `getExp()`; then the bar's ends,
    // `getExpForThisLevel()` (the exp itself when below it) and
    // `getExpForNextLevel()`: a pet's from its own table, a servitor's from
    // the players' one, both 0 at the top pet levels. A servitor's exp is
    // its `SummonStat`'s (`servitor_exp`), its sp 0.
    let (level, exp, sp) = pet.map_or_else(
        || {
            (
                template.level,
                servitor_exp(world, servitor_oid, template.level),
                0,
            )
        },
        |p| (p.level, p.exp, p.sp),
    );
    let (this_level, next_level) = exp_bar_ends(world, template.id, pet.is_some(), level);
    w.write_i64(sp);
    w.write_u8(level as u8);
    w.write_i64(exp);
    w.write_i64(if this_level > exp { exp } else { this_level });
    w.write_i64(next_level);
    // `getInventory().getTotalWeight()` for a pet, else 0; `getMaxLoad()`,
    // which is 0 for anything but a player or a pet.
    let (load, max_load) = match pet {
        Some(_) => (
            world
                .objects
                .get_component::<data::model::inventory::PetInventory>(&owner_oid)
                .map_or(0, |pi| {
                    data::model::inventory::total_load(&pi.0, &world.data)
                }),
            crate::game_loop::stats::weight::max_load(world, servitor_oid),
        ),
        None => (0, 0),
    };
    w.write_i32(load as i32);
    w.write_i32(max_load);
    w.write_i32(cs.p_atk as i32);
    w.write_i32(cs.p_def as i32);
    w.write_i32(cs.accuracy);
    w.write_i32(cs.evasion);
    w.write_i32(cs.crit_hit as i32);
    w.write_i32(cs.m_atk as i32);
    w.write_i32(cs.m_def as i32);
    w.write_i32(cs.magic_accuracy);
    w.write_i32(cs.magic_evasion);
    w.write_i32(cs.m_crit_hit as i32);
    w.write_i32(speeds.move_speed() as i32);
    w.write_i32(cs.p_atk_spd);
    w.write_i32(cs.m_atk_spd);
    w.write_u8(0); // ride status
    w.write_u8(owner_team); // `Summon.getTeam()`: the owner's
    // `getSoulShotsPerHit()` / `getSpiritShotsPerHit()`.
    w.write_u8(shots_per_hit(world, servitor_oid, true) as u8);
    w.write_u8(shots_per_hit(world, servitor_oid, false) as u8);
    w.write_i32(0);
    w.write_i32(0); // transformation id
    w.write_u8(summon_points_used(world, owner_oid) as u8);
    w.write_u8(max_summon_points(world, owner_oid) as u8);
    let aves = crate::game_loop::skills::abnormal::visual_effects(world, servitor_oid);
    w.write_i16(aves.len() as i16);
    for id in aves {
        w.write_i16(id);
    }
    // `_statusMask`: 0x01 betrayed (auto-attackable), 0x02 "can be chatted
    // with" (unconditional), 0x04 running, 0x08 in attack stance, 0x10 dead,
    // 0x20 `isMountable()`.
    let mut status = 0x02u8;
    if crate::game_loop::skills::abnormal::flags_of(world, servitor_oid)
        & data::model::skill::effect_flag::BETRAYED
        != 0
    {
        status |= 0x01;
    }
    if speeds.running {
        status |= 0x04;
    }
    if crate::game_loop::combat::has_attack_stance(world, servitor_oid) {
        status |= 0x08;
    }
    if vitals.dead {
        status |= 0x10;
    }
    if pet.is_some() && crate::game_loop::admin::mounts::mount_type_of(world, template.id).is_some()
    {
        status |= 0x20;
    }
    w.write_u8(status);
    Some(w.into_bytes())
}

/// `Summon.getAttackSpeedMultiplier()` (`Formulas.calcAtkSpdMultiplier`) over
/// the summon's buffs, plus the owner's Servitor Share pump the stat pass
/// folds in.
fn attack_speed_multiplier(
    world: &World,
    summon_oid: i32,
    template: &data::npc_data::NpcTemplate,
) -> f64 {
    let mut buffs = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&summon_oid)
        .cloned()
        .unwrap_or_default();
    buffs
        .0
        .extend(stats::ability_change_pump(world, summon_oid));
    data::model::npc_stats::npc_atk_spd_multiplier(&world.data, template, &buffs)
}

/// The owner's `SummonRef`, created on first use.
fn summon_ref_mut(
    world: &mut World,
    owner_oid: i32,
) -> Option<&mut data::model::components::summons::SummonRef> {
    if !world
        .objects
        .has_component::<data::model::components::summons::SummonRef>(&owner_oid)
    {
        world.objects.add_components(
            &owner_oid,
            data::model::components::summons::SummonRef::default(),
        );
    }
    world
        .objects
        .get_component_mut::<data::model::components::summons::SummonRef>(&owner_oid)
}

/// `Player.addServitor`. Links of summons that have since gone are pruned on
/// the way.
fn add_servitor_link(world: &mut World, owner_oid: i32, servitor_oid: i32) {
    let live = servitors_of(world, owner_oid);
    if let Some(r) = summon_ref_mut(world, owner_oid) {
        r.servitors = live;
        r.servitors.push(servitor_oid);
    }
}

/// `Player.setPet`.
pub(super) fn set_pet_link(world: &mut World, owner_oid: i32, pet: Option<i32>) {
    if let Some(r) = summon_ref_mut(world, owner_oid) {
        r.pet = pet;
    }
}

/// `Player.removeServitor` / `setPet(null)`: drop `summon_oid` from whichever
/// link holds it.
fn remove_summon_link(world: &mut World, owner_oid: i32, summon_oid: i32) {
    if let Some(r) = world
        .objects
        .get_component_mut::<data::model::components::summons::SummonRef>(&owner_oid)
    {
        r.servitors.retain(|&oid| oid != summon_oid);
        if r.pet == Some(summon_oid) {
            r.pet = None;
        }
    }
}
