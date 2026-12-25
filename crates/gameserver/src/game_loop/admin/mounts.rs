//! `AdminRide` mount commands — `//ride_strider`/`//ride_wolf`/`//ride_wyvern`
//! and `//unride`. Java's `//ride_horse`/`//ride_bike` are *transformations*
//! (not mounts) and stay on the deferred transform subsystem, as does
//! `AdminTransform`.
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
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::Collision;
use data::model::inventory::{Inventory, PaperdollSlot};
use data::model::skill::target::OperateType;
use network::server_packets::{self, sm_ids};

/// The fixed npc ids `AdminRide` mounts (Java `petRideId`), with their
/// `MountType` ordinal (1 strider, 2 wyvern, 3 wolf).
/// `MountType.STRIDER`'s ordinal.
const MOUNT_STRIDER: u8 = 1;

/// `CommonSkill.STRIDER_SIEGE_ASSAULT` (325, level 1).
const STRIDER_SIEGE_ASSAULT: i32 = 325;

pub(super) enum Mount {
    Strider,
    Wolf,
    Wyvern,
}

impl Mount {
    fn npc_id(&self) -> i32 {
        match self {
            Mount::Strider => 12526,
            Mount::Wolf => 16041,
            Mount::Wyvern => 12621,
        }
    }

    fn mount_type(&self) -> u8 {
        match self {
            Mount::Strider => 1,
            Mount::Wyvern => 2,
            Mount::Wolf => 3,
        }
    }
}

/// Java `AdminRide.getRideTarget` — the current target if it's a *different*
/// player, else the GM. Shared with [`super::transforms`], whose `//transform`
/// commands pick their subject the same way.
pub(super) fn ride_target(world: &World, object_id: i32) -> i32 {
    target::current(world, object_id)
        .filter(|&oid| oid != object_id && world.objects.has_component::<Player>(&oid))
        .unwrap_or(object_id)
}

/// `AdminRide`'s `//ride_strider|ride_wolf|ride_wyvern` — mount the ride target
/// on the fixed creature. Refused if already mounted or with a summon out.
pub(super) fn admin_ride(world: &mut World, client_id: u32, object_id: i32, ride: Mount) {
    let target = ride_target(world, object_id);
    if has_mount_or_summon(world, target) {
        send_message(world, client_id, "Target already have a summon.");
        return;
    }
    // `player.mount(petRideId, 0, false)` — no siege gate, no feed clock.
    mount(world, target, ride.npc_id(), ride.mount_type(), false);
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
        || crate::game_loop::servitor::first_servitor(world, target).is_some()
        || crate::game_loop::servitor::pet_of(world, target).is_some()
}

/// Java `Player.mount(Summon pet)`: the siege gate, then the shared mount
/// body with the feed clock on. Only riding a summoned pet goes through here.
pub(crate) fn mount_player(world: &mut World, target: i32, npc_id: i32, mount_type: u8) -> bool {
    // Java's first gate, `!ALLOW_MOUNTS_DURING_SIEGE && isInsideZone(SIEGE)`
    // (**False** on this dist): only the lord of the castle under siege may
    // mount there, and only a Strider — everyone else is told so. Only the
    // `Summon` overload has it: the wyvern manager, `//ride` and the `Ride`
    // effect go through `mount(npcId, 0, useFood)`, which does not look at
    // the zone.
    if !world.cfg.feature.allow_ride_mounts_during_siege && in_active_siege(world, target) {
        const MOUNT_STRIDER: u8 = 1;
        // `CastleManager.getCastle(this)`, `isClanLeader()`, `getClanId() ==
        // castle.getOwnerId()`.
        let lord_of_this_castle =
            crate::game_loop::combat::pvp::active_siege_residence(world, target)
                .and_then(|castle_id| crate::game_loop::siege::owner_clan_id_opt(world, castle_id))
                .is_some_and(|owner_clan| {
                    crate::game_loop::clans::is_clan_leader(world, target)
                        && world
                            .objects
                            .get_component::<Player>(&target)
                            .is_some_and(|p| p.clan_id == owner_clan)
                });
        if !(mount_type == MOUNT_STRIDER && lord_of_this_castle) {
            if let Some(client_id) = super::helpers::client_for_player(world, target) {
                send_message(world, client_id, "You cannot mount during a siege.");
            }
            return false;
        }
    }
    // `setMount(pet.getId(), pet.getLevel())`: the mount is the pet's level,
    // not the rider's.
    let pet_level = crate::game_loop::servitor::pet_of(world, target)
        .and_then(|pet| {
            world
                .objects
                .get_component::<data::model::components::summons::PetOf>(&pet)
        })
        .map(|p| p.level);
    mount_at_level(world, target, npc_id, mount_type, true, pet_level)
}

/// Java `Player.mount(npcId, controlItemObjId, useFood)` +
/// `setMount(npcId, getLevel())`: disarm both hands and stop toggles, then
/// set the mount fields (mount level = the *rider's* level on this path),
/// swap collision and speeds to the mount's, and broadcast `Ride` +
/// UserInfo/CharInfo. Returns whether the mount happened (Java returns false
/// when the weapon can't be removed or the rider is transformed).
///
/// `use_food` starts the feed clock ([`start_feed`]) — the gauge that drains
/// every 10 s and force-dismounts at zero. A pet ride and the wyvern manager
/// pass true; `//ride` and the `Ride` skill effect pass false, so their
/// mounts never get hungry.
pub(crate) fn mount(
    world: &mut World,
    target: i32,
    npc_id: i32,
    mount_type: u8,
    use_food: bool,
) -> bool {
    mount_at_level(world, target, npc_id, mount_type, use_food, None)
}

/// The mount body both Java overloads share. `mount_level` is the second
/// argument of `setMount`: the pet's level when a summoned pet is ridden,
/// `None` for the rider's own (`mount(npcId, controlItemObjId, useFood)`).
fn mount_at_level(
    world: &mut World,
    target: i32,
    npc_id: i32,
    mount_type: u8,
    use_food: bool,
    mount_level: Option<i32>,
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
    if !disarm_hands(world, target) {
        return false;
    }
    stop_all_toggles(world, target);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_type = mount_type;
        p.mount_npc_id = npc_id;
        p.mount_level = mount_level.unwrap_or(p.level);
    }
    // `setMount`'s STRIDER arm: a noble rider gets Strider Siege Assault,
    // `addSkill(skill, false)` — kept off the stored book, no skill list sent.
    if mount_type == MOUNT_STRIDER
        && world
            .objects
            .get_component::<Player>(&target)
            .is_some_and(|p| p.is_noble)
        && let Some(o) = world
            .objects
            .get_component_mut::<data::model::components::skills::OptionSkills>(&target)
    {
        o.0.insert(STRIDER_SIEGE_ASSAULT, 1);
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
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_uses_food = use_food;
    }
    if use_food {
        start_feed(world, target, live_pet_feed(world, target));
    }
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    broadcast_ride(world, target, true);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    // The visual list has to follow *after* the client has rebuilt the actor
    // around the mount model, or it is dropped with the old one — Java's
    // `updateAbnormalVisualEffects` schedules it 50 ms out for the same reason.
    crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
    true
}

/// Java `Player.disarmWeapons()` + `disarmShield()` — unequip both hands
/// before the `Ride` goes out, with the same client traffic as a manual
/// unequip (InventoryUpdate/UserInfo/equip-slot via `finish_equip_change`)
/// plus Java's per-item system message. Returns false when the weapon can't
/// be removed: a cursed weapon or a force-equip weapon refuses the whole
/// mount (Java also refuses on an equipped Combat Flag, a state the port does
/// not have yet). Java additionally calls `abortAttack()` here; the mount
/// paths can't currently be reached mid-swing, so that leg is skipped.
fn disarm_hands(world: &mut World, target: i32) -> bool {
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        return false;
    }
    // "Don't allow disarming if the weapon is force equip."
    let force_equip = world
        .objects
        .get_component::<Inventory>(&target)
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::RHand))
        .and_then(|id| world.data.item_data.get(id))
        .is_some_and(|t| t.is_force_equip);
    if force_equip {
        return false;
    }
    let client_id = super::helpers::client_for_player(world, target).unwrap_or(0);
    for slot in [PaperdollSlot::RHand, PaperdollSlot::LHand] {
        let Some((item_object_id, item_id, enchant)) = world
            .objects
            .get_component::<Inventory>(&target)
            .and_then(|inv| {
                let oid = inv.paperdoll_object_id(slot);
                (oid != 0).then(|| {
                    (
                        oid,
                        inv.paperdoll_item_id(slot),
                        inv.paperdoll_enchant_level(slot),
                    )
                })
            })
        else {
            continue;
        };
        crate::game_loop::items::unequip_if_worn(world, client_id, target, item_object_id);
        crate::game_loop::items::send_equip_line(world, client_id, item_id, enchant, false);
    }
    true
}

/// Java `EffectList.stopAllToggles()` — every live toggle drops on mount
/// (mounted players can't keep toggles up; `Player.useMagic` blocks
/// re-lighting them while mounted in Java).
pub(super) fn stop_all_toggles(world: &mut World, target: i32) {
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

/// Java `Player.dismount()` — refuse mid-air/over-water dismounts, then clear
/// the mount, restore the class collision/speeds, and broadcast. No-op if not
/// mounted. The `//unride*` commands route here through the transform module's
/// combined dismount-or-untransform path.
///
/// Java also clears the feed gauge and stops its task here; the port's task
/// self-cancels on the next tick once `is_mounted()` is false, so only the
/// gauge needs sending. The leftover feed is written back onto the ridden
/// pet's collar row first (`storePetFood` — memory-first: the `PlayerPets`
/// row carries it to the next save/summon). Java's `removeSkill(WYVERN_BREATH
/// 4289)` here is dead even in Java: its own `setMount` grants only the
/// noble's Strider Siege Assault, never 4289; the port takes that one off
/// instead.
pub(crate) fn dismount(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(Player::is_mounted)
    {
        return;
    }
    let Some(pos) = maybe_position(world, target) else {
        return;
    };
    // Java: with no water 300 below, a dismount hanging in the sky (z > 10000
    // outside water) or more than 300 above the geodata floor is refused —
    // land the wyvern first.
    let water_below = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z - 300)
        .any(|z| z.kind == data::zone_data::ZoneKind::Water);
    if !water_below {
        // Java's guard here is `isInWater()` — the *drowning task*, not the
        // zone flag (`Player.isInWater()` returns `_taskWater != null`). They
        // usually agree, but with `AllowWater = False` the task never starts,
        // and Java then refuses a high-altitude dismount even in open sea.
        let swimming = crate::game_loop::space::water::is_drowning_task_active(world, target);
        let client = super::helpers::client_for_player(world, target);
        if !swimming && pos.z > 10000 {
            if let Some(cid) = client {
                send_sm_bare_to_client(
                    world,
                    cid,
                    sm_ids::YOU_ARE_NOT_ALLOWED_TO_DISMOUNT_IN_THIS_LOCATION,
                );
            }
            return;
        }
        // "Skip elevation check only in NoLandingZone" — the `DismountTask`
        // brings the wyvern down from any height there.
        let no_landing = world
            .objects
            .get_component::<data::model::components::space::ZoneFlags>(&target)
            .is_some_and(|f| f.in_no_landing);
        if !no_landing && world.geo.get_height(pos.x, pos.y, pos.z) + 300 < pos.z {
            if let Some(cid) = client {
                send_sm_bare_to_client(world, cid, sm_ids::YOU_CANNOT_DISMOUNT_FROM_THIS_ELEVATION);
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
            crate::game_loop::scheduler::ScheduledTask::DismountWaterUserInfo { object_id: target },
        );
    }
    store_pet_food(world, target);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_type = 0;
        p.mount_npc_id = 0;
        p.mount_level = 0;
        p.mount_feed = 0;
        p.mount_collar_object_id = 0;
        p.mount_feed_due = 0;
        p.mount_uses_food = false;
    }
    // J: Java's `dismount` removes Wyvern Breath, which `setMount` never
    // grants; what it means is the mount's skill, the noble's Strider Siege
    // Assault, which otherwise stays until logout.
    if let Some(o) = world
        .objects
        .get_component_mut::<data::model::components::skills::OptionSkills>(&target)
    {
        o.0.remove(&STRIDER_SIEGE_ASSAULT);
    }
    // `stopFeed()` + `SetupGauge(3, 0, 0)`: blank the bar. Sent by hand rather
    // than through `set_current_feed`, which needs the (now cleared) mount to
    // resolve its level row.
    super::helpers::send_to_player(
        world,
        target,
        server_packets::setup_gauge_range(target, GAUGE_GREEN, 0, 0),
    );
    super::transforms::restore_class_collision(world, target);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, target);
    broadcast_ride(world, target, false);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    // Same on the way down, and this leg is a *fix*, not a port: Java's
    // `dismount()` sends `Ride` + `broadcastUserInfo()` and never refreshes the
    // visuals, so a GM who dismounts stays invisible with no STEALTH glow and
    // any other abnormal visual silently missing from their own view.
    crate::game_loop::skills::abnormal::schedule_visual_refresh(world, target);
}

/// `Player.storePetFood(_mountNpcId)` — the drained gauge goes back onto the
/// ridden pet's collar row (memory-first: the `PlayerPets` row is what the
/// save and the next summon read). `dismount` runs it before the mount fields
/// clear, and `stopAllTimers` at logout for a rider still mounted.
pub(crate) fn store_pet_food(world: &mut World, target: i32) {
    let (collar, feed) = world
        .objects
        .get_component::<Player>(&target)
        .map_or((0, 0), |p| (p.mount_collar_object_id, p.mount_feed));
    if collar != 0
        && let Some(pets) = world
            .objects
            .get_component_mut::<data::model::components::summons::PlayerPets>(&target)
        && let Some(row) = pets.0.get_mut(&collar)
    {
        row.fed = feed;
    }
}

/// `NoLandingZone.dismountDelay`: no zone of `no_landing.xml` sets the
/// parameter, so every one keeps the 5 s default.
const NO_LANDING_DISMOUNT_DELAY_TICKS: u64 = 5 * TICKS_PER_SECOND;

/// `NoLandingZone.onEnter`/`onExit` for a player. On entry a GM is told the
/// restriction is waived; a wyvern rider is warned and dismounted after the
/// zone's delay (`Player.enteredNoLanding` → `DismountTask`). Leaving it on a
/// wyvern cancels the task (`exitedNoLanding`).
pub(crate) fn on_no_landing_change(world: &mut World, object_id: i32, inside: bool) {
    use data::model::components::space::ZoneFlags;
    const MOUNT_WYVERN: u8 = 2;
    let wyvern = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.mount_type == MOUNT_WYVERN);
    let gm = super::helpers::is_gm(world, object_id);
    let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) else {
        return;
    };
    f.in_no_landing = inside;
    if !inside {
        if wyvern {
            exited_no_landing(world, object_id);
        }
        return;
    }
    if gm {
        if let Some(cid) = super::helpers::client_for_player(world, object_id) {
            send_message(
                world,
                cid,
                "You have entered a no-landing zone. Dismount restrictions are ignored for GMs.",
            );
        }
        return;
    }
    if !wyvern {
        return;
    }
    entered_no_landing(world, object_id);
}

/// The wyvern warning and `Player.enteredNoLanding(5)`: the `DismountTask` is
/// armed 5 s out (no zone on this dist sets another `dismountDelay`; the
/// siege zone's `DISMOUNT_DELAY` is 5 too).
pub(crate) fn entered_no_landing(world: &mut World, object_id: i32) {
    let due = world.tick + NO_LANDING_DISMOUNT_DELAY_TICKS;
    let Some(f) = world
        .objects
        .get_component_mut::<data::model::components::space::ZoneFlags>(&object_id)
    else {
        return;
    };
    f.no_landing_dismount_due = due;
    super::helpers::send_sm_bare_to_player(
        world,
        object_id,
        sm_ids::THIS_AREA_CANNOT_BE_ENTERED_WHILE_MOUNTED_ATOP_OF_A_WYVERN_YOU_WILL_BE_DISMOUNTED_FROM_YOUR_WYVERN_IF_YOU_DO_NOT_LEAVE,
    );
    world.scheduler.schedule(
        due,
        crate::game_loop::scheduler::ScheduledTask::NoLandingDismount {
            player_oid: object_id,
            due,
        },
    );
}

/// `Player.exitedNoLanding()`: the pending `DismountTask` is cancelled.
pub(crate) fn exited_no_landing(world: &mut World, object_id: i32) {
    if let Some(f) = world
        .objects
        .get_component_mut::<data::model::components::space::ZoneFlags>(&object_id)
    {
        f.no_landing_dismount_due = 0;
    }
}

/// `DismountTask.run`: `player.dismount()`, unless the rider left the zone
/// (or logged out) since it was armed.
pub(crate) fn handle_no_landing_dismount(world: &mut World, player_oid: i32, due: u64) {
    let Some(f) = world
        .objects
        .get_component_mut::<data::model::components::space::ZoneFlags>(&player_oid)
    else {
        return;
    };
    if f.no_landing_dismount_due != due {
        return;
    }
    f.no_landing_dismount_due = 0;
    dismount(world, player_oid);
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
        .get_component::<data::model::components::space::ZoneFlags>(&object_id)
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
    // `if (!isDead())`: a dead rider gets the bar but no clock.
    if !crate::game_loop::helpers::is_dead(world, target) {
        arm_feed_tick(world, target);
    }
}

/// The food a live pet brings to the gauge (`hasPet()` →
/// `_pet.getCurrentFed()`); `None` with no pet out.
fn live_pet_feed(world: &World, target: i32) -> Option<i32> {
    crate::game_loop::servitor::pet_of(world, target)
        .and_then(|pet| {
            world
                .objects
                .get_component::<data::model::components::summons::PetOf>(&pet)
        })
        .map(|p| p.fed)
}

/// The next `PetFeedTask` firing, 10 s out. Arming replaces any chain still
/// running: Java's `startFeed` overwrites `_mountFeedTask` without cancelling
/// it, so a second start would drain the bar twice as fast (J, fixed).
fn arm_feed_tick(world: &mut World, target: i32) {
    let due = world.tick + FEED_TICK_SECS * TICKS_PER_SECOND;
    let Some(p) = world.objects.get_component_mut::<Player>(&target) else {
        return;
    };
    p.mount_feed_due = due;
    world.scheduler.schedule(
        due,
        crate::game_loop::scheduler::ScheduledTask::MountFeedTick {
            player_oid: target,
            due,
        },
    );
}

/// `Player.doDie`'s `if (isMounted()) stopFeed()`: the clock stops; the bar
/// and the mount stay.
pub(crate) fn stop_feed(world: &mut World, target: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.mount_feed_due = 0;
    }
}

/// `Player.doRevive`'s `if (isMounted()) startFeed(_mountNpcId)`: the clock
/// starts again (with a pet, the pet's food is taken).
pub(crate) fn on_revive(world: &mut World, target: i32) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_mounted() && p.mount_uses_food)
    {
        return;
    }
    // J, fixed: with no pet out Java's `startFeed` refills the bar to the
    // top (it is the mount-up path), so dying would feed the mount. The
    // revive keeps the food the rider had.
    let kept = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.mount_feed);
    start_feed(world, target, live_pet_feed(world, target).or(kept));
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
pub(crate) fn handle_mount_feed_tick(world: &mut World, target: i32, due: u64) {
    if !world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_mounted() && p.mount_feed_due == due)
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
        // `isFlying() && getMountType() == WYVERN`: a wyvern that runs dry in
        // the air drops its rider off in the nearest town.
        let flying_wyvern = world
            .objects
            .get_component::<Player>(&target)
            .is_some_and(|p| p.is_flying() && p.mount_type == 2);
        dismount(world, target);
        if flying_wyvern {
            let pick = world.roll(i32::MAX) as usize;
            crate::game_loop::death::teleport_to_town(world, target, pick);
        }
        send_sm_bare_to_client(
            world,
            super::helpers::client_for_player(world, target).unwrap_or(0),
            sm_ids::YOU_ARE_OUT_OF_FEED_MOUNT_STATUS_CANCELED,
        );
        return;
    }
    arm_feed_tick(world, target);
}

/// Java `Player.getFeedConsume()` — the battle rate while swinging, else the
/// normal one, from the mount's level row.
fn feed_consume(world: &World, target: i32) -> i32 {
    let attacking = world
        .objects
        .get_component::<data::model::components::combat::AttackState>(&target)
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
fn mount_level_row(world: &World, target: i32) -> Option<&data::pet_data::PetLevel> {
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
