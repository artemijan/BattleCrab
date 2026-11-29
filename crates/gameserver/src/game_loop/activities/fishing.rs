//! Fishing (Java `mechanics/fishing/Fishing`), the single-action system.
//! `ExRequestAutoFish` starts or stops it: with a rod in the right hand and
//! bait in the left, inside a `FishingZone`, the line casts, the reel-in
//! comes after the bait's reel time and rolls the bait's chance, a win rolls
//! its catch table, and the line recasts after the bait's wait.
//!
//! `FishingZone`'s `ExAutoFishAvailable` poll lives here too.

use crate::data::item_data::kinds::WeaponType;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::admin::premium::{has_premium_status, premium_system_enabled};
use crate::game_loop::character::inventory;
use crate::game_loop::commerce::crafting::is_crafting;
use crate::game_loop::helpers::{is_alike_dead, is_gm, is_in_store_mode};
use crate::game_loop::items;
use crate::game_loop::space::boats::is_in_boat;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::stop_move_in_place;
use crate::game_loop::space::zones::in_zone;
use crate::model::Player;
use crate::model::components::player::FishingSession;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

use crate::game_loop::helpers::{client_for_player, send_to_player};
use crate::game_loop::net::broadcast;
use crate::scheduler::ms_to_ticks;

/// Java `FishingEndReason` — the byte `ExFishingEnd` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FishingEndReason {
    Lose = 0,
    Win = 1,
    Stop = 2,
}

/// Java `FishingEndType` — what [`stop_fishing`] tells the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FishingEndType {
    /// The auto-fish button switched off: "You reel your line in and stop
    /// fishing."
    PlayerStop,
    /// "Your attempt at fishing has been cancelled." No Essence caller.
    #[allow(dead_code)]
    PlayerCancel,
    /// A failed cast; silent.
    Error,
}

/// Java `Player.isFishing()`.
pub(crate) fn is_fishing(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<FishingSession>(&player)
        .is_some_and(|f| f.is_fishing)
}

/// `ExRequestAutoFish`: a non-zero byte starts fishing, zero stops it
/// (`PLAYER_STOP`).
pub(crate) fn handle_auto_fish(world: &mut World, player: i32, start: bool) {
    if start {
        start_fishing(world, player);
    } else {
        stop_fishing(world, player, FishingEndType::PlayerStop);
    }
}

/// Java `Fishing.startFishing`: a no-op while already fishing.
fn start_fishing(world: &mut World, player: i32) {
    if is_fishing(world, player) {
        return;
    }
    set_session(world, player, |f| f.is_fishing = true);
    cast_line(world, player);
}

/// Java `Player.getActiveWeaponInstance()` (RHand) item id, or 0.
fn equipped_rod(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::RHand))
        .unwrap_or(0)
}

/// The bait item hooked in the off-hand (LHand), or 0.
fn equipped_bait(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| inv.paperdoll_item_id(PaperdollSlot::LHand))
        .unwrap_or(0)
}

/// Java `Fishing.canFish`: alive, not playing dead, not action-blocked, not
/// sitting. The tackle and the place are `castLine`'s own checks.
fn can_fish(world: &World, player: i32) -> bool {
    !is_alike_dead(world, player)
        && !crate::game_loop::abnormal::is_blocked_from_actions(world, player)
        && !crate::game_loop::character::sit_stand::is_sitting(world, player)
}

/// Refuse a cast: the message, an `ActionFailed`, then `stopFishing(ERROR)`.
fn refuse_cast(world: &mut World, player: i32, sm: i16) {
    send_to_player(world, player, sp::system_message_with(sm, &[]));
    send_to_player(world, player, sp::action_failed());
    stop_fishing(world, player, FishingEndType::Error);
}

/// Java `Fishing.castLine`, check for check.
fn cast_line(world: &mut World, player: i32) {
    use sp::sm_ids;
    // `Config.ALLOW_FISHING` gates the **cast**, not the rod or the zone, and
    // it is paired with `!isGM()` so a GM can still fish with the
    // subsystem off.
    if !world.cfg.general.allow_fishing && !is_gm(world, player) {
        if let Some(cid) = client_for_player(world, player) {
            crate::game_loop::helpers::send_message(world, cid, "Fishing is disabled.");
        }
        send_to_player(world, player, sp::action_failed());
        stop_fishing(world, player, FishingEndType::Error);
        return;
    }
    // `cancelTasks()`: a pending reel or recast goes stale.
    let seq = world.next_request_seq();
    set_session(world, player, |f| f.cast_seq = seq);

    // Kept from Java: `castLine` only ever runs while fishing, so this
    // message always goes out with the failure.
    if !can_fish(world, player) {
        if is_fishing(world, player) {
            send_to_player(
                world,
                player,
                sp::system_message_with(sm_ids::YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED, &[]),
            );
        }
        stop_fishing(world, player, FishingEndType::Error);
        return;
    }
    let bait = equipped_bait(world, player);
    let Some(bait_data) = world.data.fishing_data.bait(bait).cloned() else {
        refuse_cast(
            world,
            player,
            sm_ids::YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH,
        );
        return;
    };
    if premium_system_enabled(world) {
        let premium = has_premium_status(world, player);
        if world.cfg.premium.only_fishing && !premium {
            refuse_cast(
                world,
                player,
                sm_ids::YOU_CANNOT_FISH_AS_YOU_DO_NOT_MEET_THE_REQUIREMENTS,
            );
            return;
        }
        if bait_data.premium_only && !premium {
            refuse_cast(
                world,
                player,
                sm_ids::FAILED_PLEASE_TRY_AGAIN_USING_THE_CORRECT_BAIT,
            );
            return;
        }
    }
    let level = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.level)
        .unwrap_or(0);
    if level < bait_data.min_player_level || level > bait_data.max_player_level {
        refuse_cast(
            world,
            player,
            sm_ids::YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS,
        );
        return;
    }
    let rod = equipped_rod(world, player);
    let Some(rod_data) = (world.data.item_data.weapon_type(rod) == WeaponType::FishingRod)
        .then(|| world.data.fishing_data.rod(rod).copied())
        .flatten()
    else {
        refuse_cast(world, player, sm_ids::YOU_DO_NOT_HAVE_A_FISHING_ROD);
        return;
    };
    let transformed = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.transform_id != 0);
    if transformed || is_in_boat(world, player) {
        refuse_cast(
            world,
            player,
            sm_ids::YOU_CANNOT_FISH_WHILE_RIDING_AS_A_PASSENGER_OF_A_BOAT_OR_TRANSFORMED,
        );
        return;
    }
    if is_crafting(world, player) || is_in_store_mode(world, player) {
        refuse_cast(
            world,
            player,
            sm_ids::YOU_CANNOT_FISH_WHILE_USING_A_RECIPE_BOOK_PRIVATE_WORKSHOP_OR_PRIVATE_STORE,
        );
        return;
    }
    // `isInsideZone(WATER) || isInWater()` — the drowning task only runs
    // inside a water zone, so the zone test covers both.
    if in_zone(world, player, ZoneKind::Water) {
        refuse_cast(world, player, sm_ids::YOU_CANNOT_FISH_WHILE_UNDER_WATER);
        return;
    }
    // `calculateBaitLocation` sends "You can't fish here." itself on a miss;
    // `castLine` then adds the `ActionFailed` (its "attempt cancelled" line
    // is commented out in Java and stays out).
    let location = calculate_bait_location(world, player);
    let Some((bx, by, bz)) = location.filter(|_| in_zone(world, player, ZoneKind::Fishing)) else {
        send_to_player(world, player, sp::action_failed());
        stop_fishing(world, player, FishingEndType::Error);
        return;
    };
    if !is_charged_fish_shot(world, player) {
        items::recharge_shots(world, player, false, false, true);
    }
    let fishing_time = (bait_data.time_min
        + world.roll(bait_data.time_max - bait_data.time_min + 1)
        - rod_data.reduce_fishing_time)
        .max(1000);
    let wait_time = bait_data.wait_min + world.roll(bait_data.wait_max - bait_data.wait_min + 1);
    let seq = world.next_request_seq();
    set_session(world, player, |f| {
        f.cast_seq = seq;
        f.wait_time = wait_time;
        f.bait_x = bx;
        f.bait_y = by;
        f.bait_z = bz;
    });
    let fire_at = world.tick + ms_to_ticks(fishing_time);
    world.scheduler.schedule(
        fire_at,
        ScheduledTask::FishingReel {
            player_object_id: player,
            cast_seq: seq,
        },
    );
    stop_move_in_place(world, player);
    let start = sp::ex_fishing_start(player, (bx, by, bz));
    broadcast::broadcast_from(world, player, &start);
    send_to_player(
        world,
        player,
        sp::ex_user_info_fishing(player, true, (bx, by, bz)),
    );
    send_to_player(world, player, sp::play_music("sf_p_01"));
    send_to_player(
        world,
        player,
        sp::system_message_with(sm_ids::YOU_CAST_YOUR_LINE_AND_START_TO_FISH, &[]),
    );
}

/// The `FishingReel` scheduled task: reel in, then queue the next cast after
/// the wait rolled at cast time. Java schedules the recast unconditionally;
/// a stop in between bumps the seq, which is its `cancelTasks`.
pub(crate) fn handle_reel(world: &mut World, player: i32, cast_seq: u64) {
    if !session_seq_matches(world, player, cast_seq) {
        return;
    }
    reel_in_with_reward(world, player);
    let Some((seq, wait)) = world
        .objects
        .get_component::<FishingSession>(&player)
        .map(|f| (f.cast_seq, f.wait_time))
    else {
        return;
    };
    let fire_at = world.tick + ms_to_ticks(wait.max(0));
    world.scheduler.schedule(
        fire_at,
        ScheduledTask::FishingCast {
            player_object_id: player,
            cast_seq: seq,
        },
    );
}

/// The `FishingCast` scheduled task: the wait elapsed, cast again.
pub(crate) fn handle_cast(world: &mut World, player: i32, cast_seq: u64) {
    if !session_seq_matches(world, player, cast_seq) {
        return;
    }
    cast_line(world, player);
}

/// Java `Fishing.reelInWithReward`: the bait's chance, doubled by a charged
/// fishing shot, against `Rnd.get(100)`.
fn reel_in_with_reward(world: &mut World, player: i32) {
    let bait = equipped_bait(world, player);
    let Some(mut chance) = world.data.fishing_data.bait(bait).map(|b| b.chance) else {
        reel_in(world, player, FishingEndReason::Lose, false);
        return;
    };
    if is_charged_fish_shot(world, player) {
        chance *= 2.0;
    }
    let reason = if f64::from(world.roll(100)) <= chance {
        FishingEndReason::Win
    } else {
        FishingEndReason::Lose
    };
    reel_in(world, player, reason, true);
}

fn is_charged_fish_shot(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.is_charged_shot(crate::model::ShotType::FishSoulshots))
}

/// Java `Fishing.reelIn`. Whatever happens, the `finally` block broadcasts
/// `ExFishingEnd` and sends `ExUserInfoFishing(false)`.
fn reel_in(world: &mut World, player: i32, reason: FishingEndReason, consume_bait: bool) {
    if !is_fishing(world, player) {
        return;
    }
    // `cancelTasks()`.
    let seq = world.next_request_seq();
    set_session(world, player, |f| f.cast_seq = seq);
    let reason = reel_in_body(world, player, reason, consume_bait);
    broadcast::broadcast_from(world, player, &sp::ex_fishing_end(player, reason as u8));
    send_to_player(
        world,
        player,
        sp::ex_user_info_fishing(player, false, (0, 0, 0)),
    );
}

/// The `try` body of `reelIn`; returns the reason the `finally` reports.
fn reel_in_body(
    world: &mut World,
    player: i32,
    reason: FishingEndReason,
    consume_bait: bool,
) -> FishingEndReason {
    let bait = equipped_bait(world, player);
    let client_id = client_for_player(world, player).unwrap_or(0);
    // No bait — no reward, no message, no event.
    if consume_bait && (bait == 0 || !inventory::take_items(world, client_id, player, bait, 1)) {
        return FishingEndReason::Lose;
    }
    if reason == FishingEndReason::Win && bait != 0 {
        let roll = world.roll(100);
        let catch = world
            .data
            .fishing_data
            .bait(bait)
            .and_then(|b| b.pick_catch(roll))
            .map(|c| (c.item_id, c.multiplier));
        // `None` is only Java's "Could not find fishing rewards" warning.
        if let Some((fish, multiplier)) = catch {
            let level = world
                .objects
                .get_component::<Player>(&player)
                .map(|p| p.level)
                .unwrap_or(1);
            let lvl_mod = f64::from(level).powf(2.2) * multiplier;
            let bonus = crate::game_loop::helpers::stat_mul(
                world,
                player,
                crate::model::stats::Stat::FishingExpSpBonus,
            );
            let fd = &world.data.fishing_data;
            let (xp_min, xp_max, sp_min, sp_max) = (
                fd.xp_rate_min,
                fd.xp_rate_max,
                fd.sp_rate_min,
                fd.sp_rate_max,
            );
            let xp_rate = xp_min + world.roll_f64() * (xp_max - xp_min);
            let sp_rate = sp_min + world.roll_f64() * (sp_max - sp_min);
            let xp = (xp_rate * lvl_mod * bonus) as i64;
            let sp_amt = (sp_rate * lvl_mod * bonus) as i64;
            crate::game_loop::death::add_exp_and_sp(world, player, xp as f64, sp_amt as f64, true);
            inventory::give_item_with_earned_message(world, client_id, player, fish, 1);
            if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
                p.uncharge_shot(crate::model::ShotType::FishSoulshots);
            }
            items::recharge_shots(world, player, false, false, true);
        }
    } else if reason == FishingEndReason::Lose {
        send_to_player(
            world,
            player,
            sp::system_message_with(
                sp::sm_ids::THE_BAIT_HAS_BEEN_LOST_BECAUSE_THE_FISH_GOT_AWAY,
                &[],
            ),
        );
    }
    if consume_bait {
        crate::game_loop::character::daily_missions::on_fishing(
            world,
            player,
            reason == FishingEndReason::Win,
        );
    }
    reason
}

/// Java `Fishing.stopFishing(FishingEndType)`: reel in with `STOP`, clear the
/// flag, then the end type's message.
pub(crate) fn stop_fishing(world: &mut World, player: i32, end_type: FishingEndType) {
    if !is_fishing(world, player) {
        return;
    }
    reel_in(world, player, FishingEndReason::Stop, false);
    set_session(world, player, |f| f.is_fishing = false);
    let sm = match end_type {
        FishingEndType::PlayerStop => sp::sm_ids::YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING,
        FishingEndType::PlayerCancel => sp::sm_ids::YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED,
        FishingEndType::Error => return,
    };
    send_to_player(world, player, sp::system_message_with(sm, &[]));
}

/// One beat of Java `FishingZone.onEnter`'s availability poll: while the
/// player stays in a fishing zone, light the auto-fish button whenever they
/// could start (`canFish && !isFishing`; `isAtValidLocation` is the zone
/// itself) and look again in 1.5 s; once they are out, dim it and stop.
///
/// Kept from Java: an idle-but-unable player gets no packet at all, so the
/// button keeps whatever state it last had; re-entering before the old chain
/// notices the exit starts a second chain.
pub(crate) fn fishing_zone_poll(world: &mut World, player: i32) {
    if !world.objects.has_component::<Player>(&player) {
        return;
    }
    if in_zone(world, player, ZoneKind::Fishing) {
        if can_fish(world, player) && !is_fishing(world, player) {
            send_to_player(world, player, sp::ex_auto_fish_available(true));
        }
        let fire_at = world.tick + ms_to_ticks(1500);
        world.scheduler.schedule(
            fire_at,
            ScheduledTask::FishingZonePoll {
                player_object_id: player,
            },
        );
    } else {
        send_to_player(world, player, sp::ex_auto_fish_available(false));
    }
}

// --- helpers ---

/// Java `Fishing.calculateBaitLocation`: the bob lands a random
/// `baitDistance` ahead of the player along their heading. It needs a
/// FishingZone at the player and a WaterZone at the bob's `(x, y)`, whose high
/// Z is the bob's Z; a miss sends "You can't fish here." from here, as in
/// Java. `computeBaitZ`'s geodata height checks are skipped: this server
/// runs without geodata, where Java's `hasGeo` is false too.
fn calculate_bait_location(world: &World, player: i32) -> Option<(i32, i32, i32)> {
    let p = maybe_position(world, player)?;
    let fd = &world.data.fishing_data;
    let distance =
        fd.bait_distance_min + world.roll(fd.bait_distance_max - fd.bait_distance_min + 1);
    let radian = (f64::from(p.heading) / 182.044444444).to_radians();
    let bx = (f64::from(p.x) + radian.cos() * f64::from(distance)) as i32;
    let by = (f64::from(p.y) + radian.sin() * f64::from(distance)) as i32;
    let fishing_zone = world
        .data
        .zone_data
        .zones_at(p.x, p.y, p.z)
        .any(|z| z.kind == ZoneKind::Fishing);
    let water_z = world
        .data
        .zone_data
        .zones_at_xy(bx, by)
        .find(|z| z.kind == ZoneKind::Water)
        .map(|z| z.territory.max_z);
    match water_z.filter(|_| fishing_zone) {
        Some(bz) => Some((bx, by, bz)),
        None => {
            send_to_player(
                world,
                player,
                sp::system_message_with(sp::sm_ids::YOU_CAN_T_FISH_HERE, &[]),
            );
            None
        }
    }
}

fn set_session(world: &mut World, player: i32, f: impl FnOnce(&mut FishingSession)) {
    if let Some(s) = world.objects.get_component_mut::<FishingSession>(&player) {
        f(s);
    } else {
        let mut s = FishingSession::default();
        f(&mut s);
        world.objects.add_components(&player, s);
    }
}

fn session_seq_matches(world: &World, player: i32, seq: u64) -> bool {
    world
        .objects
        .get_component::<FishingSession>(&player)
        .is_some_and(|f| f.is_fishing && f.cast_seq == seq)
}
