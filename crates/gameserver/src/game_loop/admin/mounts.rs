//! `AdminRide`, ported against Java: one if-chain over the raw command
//! ([`admin_ride`]), plus the mount mechanics every other rider path shares
//! (`Player.mount`/`dismount`, the feed gauge).
//!
//! Java's quirks, kept as written:
//!
//! - **The subject is the GM's target only when it is another player**; any
//!   other selection (none, yourself, an NPC) rides the GM.
//! - **`isMounted() || hasSummon()` refuses every `//ride_*`**, the
//!   transform-based horse and bike included.
//! - **`//ride_horse` does nothing on this dist**: it is transform 106, which
//!   Essence ships no template for, and `transform` fails silently. An already
//!   transformed subject still gets
//!   `YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN`.
//! - **`//unride` untransforms a horse (106), then untransforms a bike
//!   (20001) or else dismounts** — so it runs `dismount()` on anyone not on
//!   the bike, mounted or not, transformed into something else or not. An
//!   unmounted dismount still blanks the gauge and broadcasts `Ride` +
//!   UserInfo.
//! - **A GM is exempt from the sky check** (`!isGM() && z > 10000`), not
//!   from the elevation check, which a `NoLandingZone` skips.
//!
//! A mount is durable state on the `Player` (`mount_type` + `mount_npc_id` +
//! `mount_level`) that the UserInfo/CharInfo builders serialize, so it renders
//! on every client that later sees the rider. Mounting swaps the rider's
//! speeds to the mount's `speed_on_ride` row (`recalculate_stats`) and its
//! collision cylinder to the mount NPC template's (Java
//! `Player.getCollisionRadius/Height` read the mount template while mounted);
//! a wyvern (`mount_type == 2`) additionally flies — `Player::is_flying`
//! feeds the movement pipeline's geodata exemptions and the packet fly
//! fields.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_action_failed, send_sm_bare_to_client, send_sys_message};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::model::Player;
use crate::model::components::space::Collision;
use crate::model::skill::target::OperateType;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// `AdminRide.PURPLE_MANED_HORSE_TRANSFORMATION_ID`.
const PURPLE_MANED_HORSE_TRANSFORMATION_ID: i32 = 106;
/// `AdminRide.JET_BIKE_TRANSFORMATION_ID`.
const JET_BIKE_TRANSFORMATION_ID: i32 = 20001;

/// Java `AdminRide.getRideTarget` — the current target if it's a *different*
/// player, else the GM.
fn ride_target(world: &World, object_id: i32) -> i32 {
    target::current(world, object_id)
        .filter(|&oid| oid != object_id && world.objects.has_component::<Player>(&oid))
        .unwrap_or(object_id)
}

/// `AdminRide.onCommand`.
pub(super) fn admin_ride(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let player = ride_target(world, gm);
    if full.starts_with("admin_ride") {
        if has_mount_or_summon(world, player) {
            send_sys_message(world, client_id, "Target already have a summon.");
            return;
        }
        let pet_ride_id = if full.starts_with("admin_ride_wyvern") {
            15955
        } else if full.starts_with("admin_ride_strider") {
            12526
        } else if full.starts_with("admin_ride_wolf") {
            16041
        } else if full.starts_with("admin_ride_horse") || full.starts_with("admin_ride_bike") {
            let id = if full.starts_with("admin_ride_horse") {
                PURPLE_MANED_HORSE_TRANSFORMATION_ID
            } else {
                JET_BIKE_TRANSFORMATION_ID
            };
            if transform_id(world, player) != 0 {
                send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
                );
            } else {
                super::transforms::transform(world, player, id);
            }
            return;
        } else {
            send_sys_message(
                world,
                client_id,
                &format!("Command '{full}' not recognized"),
            );
            return;
        };
        // `player.mount(petRideId, 0, false)` — no feed clock; the mount type
        // is `MountType.findByNpcId`, as in `setMount`.
        let mount_type = mount_type_of(world, pet_ride_id).unwrap_or(0);
        mount(world, player, pet_ride_id, mount_type, false);
    } else if full.starts_with("admin_unride") {
        if transform_id(world, player) == PURPLE_MANED_HORSE_TRANSFORMATION_ID {
            super::transforms::remove_transform(world, player);
        }
        if transform_id(world, player) == JET_BIKE_TRANSFORMATION_ID {
            super::transforms::remove_transform(world, player);
        } else {
            dismount_unchecked(world, player);
        }
    }
}

/// `Creature.getTransformationId()`.
fn transform_id(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.transform_id)
}

/// Java `AdminRide`'s shared refusal gate — `player.isMounted() ||
/// player.hasSummon()` runs before *every* `//ride_*` branch, including the
/// transform-based horse/bike rides, so a strider rider can't stack a horse on
/// top. `hasSummon()` is either kind of summon: servitor or pet.
pub(super) fn has_mount_or_summon(world: &World, target: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
        || crate::game_loop::servitor::servitor_of(world, target).is_some()
        || crate::game_loop::servitor::pet_of(world, target).is_some()
}

/// Java `Player.mount(Summon pet)`: the siege gate, then the shared mount
/// body with the feed clock on. Only riding a summoned pet goes through here.
pub(crate) fn mount_player(world: &mut World, target: i32, npc_id: i32, mount_type: u8) -> bool {
    // Java's first gate: `if (!ALLOW_MOUNTS_DURING_SIEGE && isInsideZone(SIEGE))
    // return false;` — silent, no message. **False** on this dist, so a rider
    // standing in a live siege zone simply cannot mount. Only the `Summon`
    // overload has it: the wyvern manager, `//ride` and the `Ride` effect go
    // through `mount(npcId, 0, useFood)`, which does not look at the zone.
    if !world.cfg.feature.allow_ride_mounts_during_siege && in_active_siege(world, target) {
        return false;
    }
    mount(world, target, npc_id, mount_type, true)
}

/// Java `Player.mount(npcId, controlItemObjId, useFood)` +
/// `setMount(npcId, getLevel())`: disarm both hands and stop toggles, then
/// set the mount fields (mount level = the *rider's* level on this path),
/// swap collision and speeds to the mount's, and broadcast `Ride` +
/// UserInfo/CharInfo. Returns whether the mount happened (Java returns false
/// when the weapon can't be removed or the rider is transformed).
///
/// `use_food` starts the feed clock ([`start_feed`]) — the gauge that drains
/// every 10 s and force-dismounts at zero. The wyvern manager passes true;
/// `//ride` and the `Ride` skill effect pass false, so their mounts never
/// get hungry.
pub(crate) fn mount(
    world: &mut World,
    target: i32,
    npc_id: i32,
    mount_type: u8,
    use_food: bool,
) -> bool {
    // Java: `if (!disarmWeapons() || !disarmShield() || isTransformed())
    // return false;` — then `getEffectList().stopAllToggles()`. The disarm is
    // load-bearing for the client, not cosmetic: a mounted paperdoll that
    // still carries a weapon is a state retail never produces, and the client
    // renders it as a ghostly, non-animated mount.
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.transform_id != 0)
    {
        return false;
    }
    if !crate::game_loop::items::disarm_hands(world, target) {
        return false;
    }
    stop_all_toggles(world, target);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_type = mount_type;
        p.mount_npc_id = npc_id;
        p.mount_level = p.level;
    }
    // Java `Player.getCollisionRadius/Height`: while mounted, the mount NPC
    // template's cylinder replaces the class template's.
    if let Some(t) = world.data.npc_data.get(npc_id) {
        let (radius, height) = (t.collision_radius, t.collision_height);
        world
            .objects
            .add_components(&target, Collision { radius, height });
    }
    // `startFeed(pet.getId())` runs *before* Java unsummons the pet, so a live
    // pet's own food carries onto the mount's gauge; with no pet out (the
    // admin rides, the wyvern manager) the bar starts full.
    if use_food {
        let inherited = crate::game_loop::servitor::pet_of(world, target)
            .and_then(|pet| {
                world
                    .objects
                    .get_component::<crate::model::components::summons::PetOf>(&pet)
            })
            .map(|p| p.fed);
        start_feed(world, target, inherited);
    }
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    broadcast_ride(world, target, true);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    // The visual list has to follow *after* the client has rebuilt the actor
    // around the mount model, or it is dropped with the old one — Java's
    // `updateAbnormalVisualEffects` schedules it 50 ms out for the same reason.
    crate::game_loop::abnormal::schedule_visual_refresh(world, target);
    true
}

/// Java `EffectList.stopAllToggles()` — every live toggle drops on mount
/// (mounted players can't keep toggles up; `Player.useMagic` blocks
/// re-lighting them while mounted in Java).
fn stop_all_toggles(world: &mut World, target: i32) {
    // Level 1 (not the buff's own level) is what the original lookup used, and
    // `operate_type` does not vary by level.
    crate::game_loop::skills::effects::expire_buffs_where(world, target, |world, buff| {
        world
            .data
            .skill_data
            .get(buff.skill_id, 1)
            .is_some_and(|s| s.operate_type == OperateType::Toggle)
    });
}

/// Java `Player.dismount()` behind the callers' usual `isMounted()` guard —
/// a no-op if not mounted. Every rider path but `//unride` comes through here.
pub(crate) fn dismount(world: &mut World, target: i32) {
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
    {
        dismount_unchecked(world, target);
    }
}

/// Java `Player.dismount()` itself — refuse mid-air/over-water dismounts, then
/// clear the mount, restore the class collision/speeds, and broadcast. Runs in
/// full on a rider who is not mounted, as Java's does for `//unride`: the
/// gauge blanks and `Ride` + UserInfo go out all the same.
///
/// Java also clears the feed gauge and stops its task here; the port's task
/// self-cancels on the next tick once `is_mounted()` is false, so only the
/// gauge needs sending. The leftover feed is written back onto the ridden
/// pet's collar row first (`storePetFood` — memory-first: the `PlayerPets`
/// row carries it to the next save/summon). Java's `removeSkill(WYVERN_BREATH
/// 4289)` here is dead even in Java: its own `setMount` grants only the
/// noble's Strider Siege Assault, never 4289, so there is nothing to remove.
fn dismount_unchecked(world: &mut World, target: i32) {
    let Some(pos) = maybe_position(world, target) else {
        return;
    };
    let was_mounted = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted);
    // Java: with no water 300 below, a dismount hanging in the sky (z > 10000
    // outside water, GMs exempt) or more than 300 above the geodata floor
    // (outside a `NoLandingZone`) is refused — land the wyvern first. Each
    // refusal also sends `ActionFailed`.
    let water_below = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z - 300)
        .any(|z| z.kind == crate::data::zone_data::ZoneKind::Water);
    if !water_below {
        // Java's guard here is `isInWater()` — the *drowning task*, not the
        // zone flag (`Player.isInWater()` returns `_taskWater != null`). They
        // usually agree, but with `AllowWater = False` the task never starts,
        // and Java then refuses a high-altitude dismount even in open sea.
        let swimming = crate::game_loop::space::water::is_drowning_task_active(world, target);
        let client = super::helpers::client_for_player(world, target);
        if !crate::game_loop::helpers::is_gm(world, target) && !swimming && pos.z > 10000 {
            if let Some(cid) = client {
                send_sm_bare_to_client(
                    world,
                    cid,
                    sm_ids::YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION,
                );
                send_action_failed(world, cid);
            }
            return;
        }
        if !world.data.zone_data.in_no_landing_zone(pos.x, pos.y, pos.z)
            && world.geo.get_height(pos.x, pos.y, pos.z) + 300 < pos.z
        {
            if let Some(cid) = client {
                send_sm_bare_to_client(world, cid, sm_ids::YOU_CANNOT_DISMOUNT_FROM_THIS_ELEVATION);
                send_action_failed(world, cid);
            }
            return;
        }
    } else {
        // Dismounting *into* water: Java re-broadcasts `UserInfo` 1.5 s later
        // if the rider is by then actually swimming. The immediate broadcast at
        // the end of this function still carries the dismounted-but-dry speeds
        // — the fall into the water finishes after it, so without the delayed
        // resend the client keeps running speed while submerged.
        world.scheduler.schedule(
            world.tick + 15,
            crate::scheduler::ScheduledTask::DismountWaterUserInfo { object_id: target },
        );
    }
    // `storePetFood(_mountNpcId)` — the drained gauge goes back onto the
    // ridden pet's collar row before the mount fields clear (memory-first:
    // the `PlayerPets` row is what the save and the next summon read).
    let (collar, feed) = world
        .objects
        .get_component::<Player>(&target)
        .map_or((0, 0), |p| (p.mount_collar_object_id, p.mount_feed));
    if collar != 0
        && let Some(pets) = world
            .objects
            .get_component_mut::<crate::model::components::summons::PlayerPets>(&target)
        && let Some(row) = pets.0.get_mut(&collar)
    {
        row.fed = feed;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_type = 0;
        p.mount_npc_id = 0;
        p.mount_level = 0;
        p.mount_feed = 0;
        p.mount_collar_object_id = 0;
    }
    // `stopFeed()` + `SetupGauge(3, 0, 0)`: blank the bar. Sent by hand rather
    // than through `set_current_feed`, which needs the (now cleared) mount to
    // resolve its level row.
    super::helpers::send_to_player(
        world,
        target,
        server_packets::setup_gauge_range(target, GAUGE_GREEN, 0, 0),
    );
    // Java's collision is derived (the mount template while mounted), so
    // `setMount(0, 0)` restores it implicitly; the port's is stored, and only a
    // rider who was mounted carries the mount's cylinder. Restoring it on an
    // unmounted `//unride` would clobber a transform's.
    if was_mounted {
        super::transforms::restore_class_collision(world, target);
    }
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    broadcast_ride(world, target, false);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    // Same on the way down, and this leg is a *fix*, not a port: Java's
    // `dismount()` sends `Ride` + `broadcastUserInfo()` and never refreshes the
    // visuals, so a GM who dismounts stays invisible with no STEALTH glow and
    // any other abnormal visual silently missing from their own view.
    crate::game_loop::abnormal::schedule_visual_refresh(world, target);
}

/// Broadcast the `Ride` packet (mount/dismount) to the rider and everyone
/// nearby.
fn broadcast_ride(world: &World, target: i32, mounted: bool) {
    let (Some(p), Some(pos)) = (
        world.objects.get_component::<Player>(&target),
        maybe_position(world, target),
    ) else {
        return;
    };
    let packet = server_packets::ride(
        target,
        mounted,
        p.mount_type,
        p.mount_npc_id,
        pos.x,
        pos.y,
        pos.z,
    );
    broadcast::broadcast_including_self(world, target, &packet);
}

/// Java `isInsideZone(ZoneId.SIEGE)` for a player — the zone flag the
/// `SiegeZone` sets while its castle's siege is running (`ZoneFlags`, kept
/// separately from the plain membership mask because a siege zone is only a
/// combat zone while active).
pub(crate) fn in_active_siege(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::space::ZoneFlags>(&object_id)
        .is_some_and(|f| f.in_active_siege)
}

// ---------------------------------------------------------------------------
// Mount feeding (Java `Player.startFeed`/`stopFeed` + `PetFeedTask`)
// ---------------------------------------------------------------------------

/// Java `ThreadPool.scheduleAtFixedRate(new PetFeedTask(this), 10000, 10000)`.
const FEED_TICK_SECS: u64 = 10;
/// `SetupGauge`'s green bar — the colour the feed gauge uses.
const GAUGE_GREEN: i32 = 3;

/// Java `Player.startFeed(npcId)`: fill the gauge, show it, and start the 10 s
/// clock. `inherited` is the food a **live pet** brings to the mount — Java
/// calls `startFeed` while `hasPet()` is still true (the pet is unsummoned one
/// line later), so mounting your own half-starved strider gives you a
/// half-empty bar; every other path (admin `//ride_*`, the wyvern manager,
/// the enter-world restore) has no pet and starts full.
pub(crate) fn start_feed(world: &mut World, target: i32, inherited: Option<i32>) {
    let Some(max) = max_feed(world, target) else {
        // Java: `getPetData(npcId) == null` → the task stops itself on the
        // first tick. Nothing to drain, so don't arm it at all.
        return;
    };
    let feed = inherited.unwrap_or(max).clamp(0, max);
    set_current_feed(world, target, feed);
    world.scheduler.schedule(
        world.tick + FEED_TICK_SECS * TICKS_PER_SECOND,
        crate::scheduler::ScheduledTask::MountFeedTick { player_oid: target },
    );
}

/// Java `Player.setCurrentFeed(num)` — clamp to the maximum and re-send the
/// gauge. (Java also re-broadcasts UserInfo when `isHungry()` flips; that
/// predicate is inert here — see [`is_hungry`].)
pub(crate) fn set_current_feed(world: &mut World, target: i32, feed: i32) {
    let Some(max) = max_feed(world, target) else {
        return;
    };
    let feed = feed.min(max);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_feed = feed;
    }
    send_feed_gauge(world, target, feed, max);
}

/// The gauge, in the milliseconds-of-riding-left the client draws: each unit of
/// feed buys one 10 s tick, so `feed * 10000 / consume` ms.
fn send_feed_gauge(world: &World, target: i32, feed: i32, max: i32) {
    let consume = feed_consume(world, target).max(1);
    // **Java bug, not reproduced.** All four feed call sites read
    // `new SetupGauge(3, cur, max)` — the *three*-argument constructor, whose
    // first parameter is the **object id**. Mobius added `objectId` to the
    // signature and never updated these lines, so retail-Mobius sends
    // `objectId = 3, colour = cur`: garbage the client cannot draw. Every other
    // `SetupGauge` call site passes `getObjectId()` first, which is what the
    // four-argument form here does.
    super::helpers::send_to_player(
        world,
        target,
        server_packets::setup_gauge_range(
            target,
            GAUGE_GREEN,
            feed * 10000 / consume,
            max * 10000 / consume,
        ),
    );
}

/// Java `PetFeedTask.run`: burn one tick's feed, or force-dismount when the bar
/// cannot cover it. Self-cancelling — a rider who has dismounted (or whose
/// mount has no pet data) simply stops re-arming, which is Java's `stopFeed`.
pub(crate) fn handle_mount_feed_tick(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
    {
        return;
    }
    if max_feed(world, target).is_none() {
        return;
    }
    let consume = feed_consume(world, target);
    let feed = world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.mount_feed);
    if feed > consume {
        set_current_feed(world, target, feed - consume);
    } else {
        // "You are out of feed. Mount status canceled."
        set_current_feed(world, target, 0);
        dismount(world, target);
        send_sm_bare_to_client(
            world,
            super::helpers::client_for_player(world, target).unwrap_or(0),
            sm_ids::YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED,
        );
        return;
    }
    world.scheduler.schedule(
        world.tick + FEED_TICK_SECS * TICKS_PER_SECOND,
        crate::scheduler::ScheduledTask::MountFeedTick { player_oid: target },
    );
}

/// Java `Player.getFeedConsume()` — the battle rate while swinging, else the
/// normal one, from the mount's level row.
fn feed_consume(world: &World, target: i32) -> i32 {
    let attacking = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&target)
        .is_some_and(|a| a.attack_end_tick > world.tick);
    mount_level_row(world, target).map_or(1, |row| {
        if attacking {
            row.consume_meal_in_battle
        } else {
            row.consume_meal_in_normal
        }
    })
}

/// Java `Player.getMaxFeed()` — the level row's `max_meal`. `None` when the
/// ridden species has no pet data (Java's `getPetData(...) == null` guard).
fn max_feed(world: &World, target: i32) -> Option<i32> {
    mount_level_row(world, target).map(|row| row.max_meal)
}

/// The mount's `<level>` row, at the *mount's* level (Java `getPetLevelData`).
fn mount_level_row(world: &World, target: i32) -> Option<&crate::data::pet_data::PetLevel> {
    let p = world.objects.get_component::<Player>(&target)?;
    world
        .data
        .pet_data
        .get(p.mount_npc_id)
        .and_then(|pet| pet.level_row(p.mount_level))
}

/// Java `Player.isHungry()` — **inert, and faithfully so**: the predicate reads
/// `hasPet() && _canFeed && _curFeed < hungryLimit% * maxFeed`, but `mount()`
/// unsummons the pet immediately after starting the feed, so a rider never has
/// one. Both consumers — the `SpeedFinalizer` halving and the "a hungry strider
/// cannot be dismounted" refusal — are therefore dead code in this Java build.
/// Kept as a named function so the two call sites can point at the reason
/// rather than silently omitting a branch.
pub(crate) fn is_hungry(world: &World, target: i32) -> bool {
    if crate::game_loop::servitor::pet_of(world, target).is_none() {
        return false;
    }
    let Some(limit) = world
        .objects
        .get_component::<Player>(&target)
        .and_then(|p| world.data.pet_data.get(p.mount_npc_id))
        .map(|t| t.hungry_limit)
    else {
        return false;
    };
    let (Some(feed), Some(max)) = (
        world
            .objects
            .get_component::<Player>(&target)
            .map(|p| p.mount_feed),
        max_feed(world, target),
    ) else {
        return false;
    };
    (feed as f64) < (limit as f64 / 100.0) * max as f64
}

/// Java `MountType.findByNpcId` — the pet template's mount category
/// (`STRIDER` / `WYVERN_GROUP` / `WOLF_GROUP`), `None` for an unrideable pet.
pub(crate) fn mount_type_of(world: &World, npc_id: i32) -> Option<u8> {
    let c = &world.data.categories;
    if c.contains("STRIDER", npc_id) {
        Some(1)
    } else if c.contains("WYVERN_GROUP", npc_id) {
        Some(2)
    } else if c.contains("WOLF_GROUP", npc_id) {
        Some(3)
    } else {
        None
    }
}
