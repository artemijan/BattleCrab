//! Fishing engine (G32) — the new single-action system (Java
//! `model/fishing/Fishing`). Auto-fish (`ExRequestAutoFish`): with a fishing
//! rod equipped and a bait hooked in the off-hand, the line casts, waits out
//! the bait's reel time, and reels in on the bait's win chance — a hit rolls
//! the bait's catch table for a fish (consuming one bait) and awards XP/SP;
//! then it auto-recasts after the wait window.
//!
//! The cast needs a `FishingZone` (`fishing.xml`) around the player and a
//! `WaterZone` under the bob, whose top is the bob's z; with geodata loaded
//! the ground there must not rise above that surface.

use crate::data::item_data::kinds::WeaponType;
use crate::data::zone_data::ZoneKind;
use crate::game_loop::character::inventory;
use crate::game_loop::items;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::zones::in_zone;
use crate::model::Player;
use crate::model::ShotType;
use crate::model::components::player::FishingSession;
use crate::model::components::space::ZoneFlags;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::network::server_packets as sp;
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;
use crate::world::World;

use crate::game_loop::helpers::{client_for_player, send_sm_bare_to_player, send_to_player};
use crate::game_loop::net::broadcast;
use crate::model::ticks::ms_to_ticks;

// FishingEndReason (Java `getReason()` values).
const REASON_LOSE: u8 = 0;
const REASON_WIN: u8 = 1;
const REASON_STOP: u8 = 2;

/// `FishingZone.onEnter`'s poll period.
const ZONE_POLL_MS: i64 = 1500;

/// Java `FishingEndType`. `PLAYER_CANCEL` has no caller in Java.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EndType {
    PlayerStop,
    Error,
}

/// `Player.isFishing()`.
pub(crate) fn is_fishing(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<FishingSession>(&player)
        .is_some_and(|f| f.is_fishing)
}

/// `ExRequestAutoFish`: a non-zero byte starts fishing (`startFishing`, a
/// no-op while fishing), zero stops it (`stopFishing()`, `PLAYER_STOP`).
pub(crate) fn request_auto_fish(world: &mut World, player: i32, start: bool) {
    if !start {
        stop_fishing(world, player, EndType::PlayerStop);
    } else if !is_fishing(world, player) {
        set_session(world, player, |f| f.is_fishing = true);
        cast_line(world, player);
    }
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

/// `PlayerStat.addExpAndSp`'s "rod fishing bonus": the equipped fishing rod's
/// XP and SP multipliers, 1 without a fishing rod.
pub(crate) fn rod_exp_sp_multipliers(world: &World, player: i32) -> (f64, f64) {
    let rod = equipped_rod(world, player);
    if world.data.item_data.weapon_type(rod) != WeaponType::FishingRod {
        return (1.0, 1.0);
    }
    world
        .data
        .fishing_data
        .rod(rod)
        .map_or((1.0, 1.0), |r| (r.xp_multiplier, r.sp_multiplier))
}

/// `GeneralConfig.ALLOW_FISHING || isGM()`.
fn fishing_allowed(world: &World, player: i32) -> bool {
    world.cfg.general.allow_fishing
        || world
            .objects
            .get_component::<Player>(&player)
            .is_some_and(|p| p.is_gm(&world.data))
}

/// Java `Fishing.canFish`: alive, not playing dead, no action block, standing.
fn can_fish(world: &World, player: i32) -> bool {
    !crate::game_loop::helpers::is_alike_dead(world, player)
        && !crate::game_loop::skills::abnormal::is_blocked_from_actions(world, player)
        && !crate::game_loop::character::sit_stand::is_sitting(world, player)
}

/// `FishingZone.onEnter` / `onExit`. Entering starts the 1.5 s
/// `ExAutoFishAvailable` poll (when fishing is allowed for the player);
/// leaving stops it and sends NO.
pub(crate) fn on_fishing_zone_change(world: &mut World, player: i32, inside: bool) {
    let poll = inside && fishing_allowed(world, player);
    let seq = if poll { world.next_request_seq() } else { 0 };
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&player) {
        f.in_fishing_zone = inside;
        f.fishing_poll_seq = seq;
    }
    if poll {
        handle_zone_poll(world, player, seq);
    } else if !inside {
        send_to_player(world, player, sp::ex_auto_fish_available(false));
    }
}

/// One beat of the `FishingZone` poll: YES while the player can fish and is
/// not fishing (`isAtValidLocation` is only the zone test, which holds here),
/// nothing otherwise; then again in 1.5 s while still inside.
pub(crate) fn handle_zone_poll(world: &mut World, player: i32, seq: u64) {
    if !world
        .objects
        .get_component::<ZoneFlags>(&player)
        .is_some_and(|f| f.in_fishing_zone && f.fishing_poll_seq == seq)
    {
        return;
    }
    if can_fish(world, player) && !is_fishing(world, player) {
        send_to_player(world, player, sp::ex_auto_fish_available(true));
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(ZONE_POLL_MS),
        ScheduledTask::FishingZonePoll {
            player_object_id: player,
            poll_seq: seq,
        },
    );
}

/// Java `Rnd.get(min, max)`: inclusive, and `min` without a draw when
/// `min >= max`.
fn rnd_between(world: &World, min: i32, max: i32) -> i32 {
    if min >= max {
        min
    } else {
        min + world.roll(max - min + 1)
    }
}

/// Java `Rnd.get(double, double)`, `min` without a draw when `min >= max`.
fn rnd_between_f64(world: &World, min: f64, max: f64) -> f64 {
    if min >= max {
        min
    } else {
        min + (max - min) * world.roll_f64()
    }
}

/// `isInBoat()`: aboard a boat (not an airship).
pub(crate) fn in_boat(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::boat::InVehicle>(&player)
        .is_some_and(|v| {
            world
                .objects
                .has_component::<crate::model::boat::Boat>(&v.boat_object_id)
        })
}

/// `Fishing.castLine`'s refusals after `canFish`, in Java's order; each is
/// its message, an `ActionFailed` and `stopFishing(ERROR)`.
fn cast_refusal(world: &World, player: i32) -> Option<i16> {
    let Some(bait) = world.data.fishing_data.bait(equipped_bait(world, player)) else {
        return Some(sm_ids::YOU_MUST_PUT_BAIT_ON_YOUR_HOOK_BEFORE_YOU_CAN_FISH);
    };
    if crate::game_loop::admin::premium::premium_system_enabled(world) {
        let premium = crate::game_loop::admin::premium::has_premium_status(world, player);
        if world.cfg.premium.only_fishing && !premium {
            return Some(sm_ids::FISHING_IS_AVAILABLE_TO_PREMIUM_USERS_ONLY);
        }
        if bait.premium_only && !premium {
            return Some(sm_ids::FAILED_PLEASE_TRY_AGAIN_USING_THE_CORRECT_BAIT);
        }
    }
    let p = world.objects.get_component::<Player>(&player)?;
    if p.level < bait.min_player_level || p.level > bait.max_player_level {
        return Some(sm_ids::YOU_DO_NOT_MEET_THE_FISHING_LEVEL_REQUIREMENTS);
    }
    let rod = equipped_rod(world, player);
    if world.data.item_data.weapon_type(rod) != WeaponType::FishingRod
        || world.data.fishing_data.rod(rod).is_none()
    {
        return Some(sm_ids::YOU_DO_NOT_HAVE_A_FISHING_POLE_EQUIPPED);
    }
    if p.transform_id != 0 || in_boat(world, player) {
        return Some(
            sm_ids::YOU_CANNOT_FISH_WHEN_TRANSFORMED_OR_WHILE_RIDING_AS_A_PASSENGER_OF_A_BOAT_IT_S_AGAINST_THE_RULES,
        );
    }
    // `isCrafting() || isInStoreMode()`: a craft finishes inside its own
    // request (`commerce::crafting`), and the private workshop is a store type.
    if p.store_type != 0 {
        return Some(
            sm_ids::YOU_CANNOT_FISH_WHILE_USING_A_RECIPE_BOOK_PRIVATE_WORKSHOP_OR_PRIVATE_STORE,
        );
    }
    if in_zone(world, player, ZoneKind::Water) {
        return Some(sm_ids::YOU_CANNOT_FISH_WHILE_UNDER_WATER);
    }
    None
}

/// A cast refused: the message, an `ActionFailed`, `stopFishing(ERROR)`.
fn refuse(world: &mut World, player: i32, message_id: i16) {
    send_sm_bare_to_player(world, player, message_id);
    send_to_player(world, player, sp::action_failed());
    stop_fishing(world, player, EndType::Error);
}

fn cast_line(world: &mut World, player: i32) {
    // `Config.ALLOW_FISHING` gates the cast, paired with `!isGM()`.
    if !fishing_allowed(world, player) {
        if let Some(cid) = client_for_player(world, player) {
            crate::game_loop::helpers::send_message(world, cid, "Fishing is disabled.");
        }
        send_to_player(world, player, sp::action_failed());
        stop_fishing(world, player, EndType::Error);
        return;
    }
    // `_isFishing` always holds here (start sets it first, recasts need it),
    // so Java's `if (_isFishing)` around the message is always true.
    if !can_fish(world, player) {
        send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOUR_ATTEMPT_AT_FISHING_HAS_BEEN_CANCELLED,
        );
        stop_fishing(world, player, EndType::Error);
        return;
    }
    if let Some(message_id) = cast_refusal(world, player) {
        refuse(world, player, message_id);
        return;
    }
    // `calculateBaitLocation` sends "you can't fish here" itself; castLine's
    // `_isFishing` branch adds only the `ActionFailed`.
    let Some((bx, by, bz)) = calculate_bait_location(world, player) else {
        // Java `_baitLocation = calculateBaitLocation()` stores the null:
        // `CharInfo` writes zeros for the bob from here on.
        set_session(world, player, |f| {
            (f.bait_x, f.bait_y, f.bait_z) = (0, 0, 0)
        });
        refuse(
            world,
            player,
            sm_ids::YOU_CAN_T_FISH_HERE_YOUR_CHARACTER_IS_NOT_FACING_WATER_OR_YOU_ARE_NOT_IN_A_FISHING_GROUND,
        );
        return;
    };
    if !is_charged(world, player, ShotType::FishSoulshots)
        || !is_charged(world, player, ShotType::GoldFishSoulshots)
    {
        items::recharge_shots(world, player, false, false, true);
    }
    let bait = equipped_bait(world, player);
    let rod = equipped_rod(world, player);
    let Some((time_min, time_max, wait_min, wait_max)) = world
        .data
        .fishing_data
        .bait(bait)
        .map(|b| (b.time_min, b.time_max, b.wait_min, b.wait_max))
    else {
        return;
    };
    let reduce = world
        .data
        .fishing_data
        .rod(rod)
        .map_or(0, |r| r.reduce_fishing_time);
    let fishing_time = (rnd_between(world, time_min, time_max) - reduce).max(1000);
    let wait_ms = rnd_between(world, wait_min, wait_max);

    let seq = world.next_request_seq();
    set_session(world, player, |f| {
        f.cast_seq = seq;
        f.bait_x = bx;
        f.bait_y = by;
        f.bait_z = bz;
        f.wait_ms = wait_ms;
    });
    world.scheduler.schedule(
        world.tick + ms_to_ticks(fishing_time),
        ScheduledTask::FishingReel {
            player_object_id: player,
            cast_seq: seq,
        },
    );
    crate::game_loop::space::position::stop_move_at(world, player, None);
    broadcast::broadcast_including_self(world, player, &sp::ex_fishing_start(player, (bx, by, bz)));
    send_to_player(
        world,
        player,
        sp::ex_user_info_fishing(player, true, (bx, by, bz)),
    );
    send_to_player(world, player, sp::play_music("sf_p_01"));
    send_sm_bare_to_player(world, player, sm_ids::YOU_CAST_YOUR_LINE_AND_START_TO_FISH);
}

/// The `FishingReel` scheduled task: reel in (win/lose), then queue the next
/// cast after the wait rolled with this one.
pub(crate) fn handle_reel(world: &mut World, player: i32, cast_seq: u64) {
    if !session_seq_matches(world, player, cast_seq) {
        return;
    }
    let wait = world
        .objects
        .get_component::<FishingSession>(&player)
        .map_or(0, |f| f.wait_ms);
    reel_in_with_reward(world, player);
    if !is_fishing(world, player) {
        return;
    }
    let seq = current_seq(world, player);
    world.scheduler.schedule(
        world.tick + ms_to_ticks(wait.max(1)),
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

fn reel_in_with_reward(world: &mut World, player: i32) {
    let bait = equipped_bait(world, player);
    let mut chance = match world.data.fishing_data.bait(bait) {
        Some(b) => b.chance,
        None => {
            reel_in(world, player, REASON_LOSE, false);
            return;
        }
    };
    // A fishing shot doubles the win chance; the Golden one makes the catch
    // certain.
    if is_charged(world, player, ShotType::FishSoulshots) {
        chance *= 2;
    } else if is_charged(world, player, ShotType::GoldFishSoulshots) {
        chance = 100;
    }
    let reason = if world.roll(100) <= chance {
        REASON_WIN
    } else {
        REASON_LOSE
    };
    reel_in(world, player, reason, true);
}

/// `_player.isChargedShot(type)`.
fn is_charged(world: &World, player: i32, shot: ShotType) -> bool {
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.is_charged_shot(shot))
}

/// Java `Fishing.reelIn`: the outcome, then (Java's `finally`) the end
/// broadcast and the self-view fishing flag off.
fn reel_in(world: &mut World, player: i32, reason: u8, consume_bait: bool) {
    if !is_fishing(world, player) {
        return;
    }
    // `cancelTasks()`: a pending reel or cast no longer matches.
    let seq = world.next_request_seq();
    set_session(world, player, |f| f.cast_seq = seq);
    let reason = reel_in_outcome(world, player, reason, consume_bait);
    broadcast::broadcast_including_self(world, player, &sp::ex_fishing_end(player, reason));
    send_to_player(
        world,
        player,
        sp::ex_user_info_fishing(player, false, (0, 0, 0)),
    );
}

/// The body of `reelIn`'s `try`: spend the bait, reward a win or report a
/// loss, raise `ON_PLAYER_FISHING`. Returns the reason the end packet carries.
fn reel_in_outcome(world: &mut World, player: i32, reason: u8, consume_bait: bool) -> u8 {
    let bait = equipped_bait(world, player);
    let client_id = client_for_player(world, player).unwrap_or(0);
    if consume_bait && (bait == 0 || !inventory::take_items(world, client_id, player, bait, 1)) {
        // No bait — no reward.
        return REASON_LOSE;
    }
    if reason == REASON_WIN && bait != 0 {
        award_catch(world, player, client_id, bait);
    } else if reason == REASON_LOSE {
        send_sm_bare_to_player(
            world,
            player,
            sm_ids::THE_BAIT_HAS_BEEN_LOST_BECAUSE_THE_FISH_GOT_AWAY,
        );
    }
    // `ON_PLAYER_FISHING`, raised only when bait was spent. A win whose
    // catch roll found nothing (`getRandom` null) stays a win.
    if consume_bait {
        let win = reason == REASON_WIN;
        crate::game_loop::clans::mission::on_fishing(world, player, win);
        crate::game_loop::quests::notify_fishing(world, player, win);
    }
    reason
}

/// `reelIn`'s WIN branch: roll the catch table; on a catch, XP/SP (the rod's
/// multipliers apply inside `addExpAndSp` while fishing), the fish and its
/// "You have earned" line, and the charged fishing shot is spent.
fn award_catch(world: &mut World, player: i32, client_id: u32, bait: i32) {
    let roll = world.roll(100);
    let Some(caught) = world
        .data
        .fishing_data
        .bait(bait)
        .and_then(|b| b.pick_catch(roll))
        .copied()
    else {
        return;
    };
    let level = world
        .objects
        .get_component::<Player>(&player)
        .map_or(1, |p| p.level);
    let lvl_mod = (level as f64).powf(2.2) * caught.multiplier as f64;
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
    let xp = (rnd_between_f64(world, xp_min, xp_max) * lvl_mod * bonus) as i64;
    let sp_amt = (rnd_between_f64(world, sp_min, sp_max) * lvl_mod * bonus) as i64;
    if xp > 0 || sp_amt > 0 {
        crate::game_loop::death::add_exp_and_sp(world, player, xp as f64, sp_amt as f64, true);
    }
    inventory::give_item_with_earned_message(world, client_id, player, caught.item_id, 1);
    // `isChargedShot(GOLD_FISH_SOULSHOTS) ? GOLD_FISH_SOULSHOTS : FISH_SOULSHOTS`.
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        let shot = if p.is_charged_shot(ShotType::GoldFishSoulshots) {
            ShotType::GoldFishSoulshots
        } else {
            ShotType::FishSoulshots
        };
        p.uncharge_shot(shot);
    }
    items::recharge_shots(world, player, false, false, true);
}

/// Java `stopFishing(endType)`: `reelIn(STOP, false)`, the flag off, and the
/// player's own stop announced.
fn stop_fishing(world: &mut World, player: i32, end: EndType) {
    if !is_fishing(world, player) {
        return;
    }
    reel_in(world, player, REASON_STOP, false);
    set_session(world, player, |f| f.is_fishing = false);
    if end == EndType::PlayerStop {
        send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOU_REEL_YOUR_LINE_IN_AND_STOP_FISHING,
        );
    }
}

/// Java `Fishing.calculateBaitLocation` + `computeBaitZ`: the bob lands a
/// random `baitDistance` ahead of the player along their heading. It fails
/// (sending nothing here; the caller sends "you can't fish here") unless the
/// player is in a FishingZone and the bob's `(x, y)` lies in a WaterZone,
/// whose top (`getWaterZ`) is the bob's z; with geodata at the bob, the ground
/// at the bob's z and at the player's z must not rise above that surface.
fn calculate_bait_location(world: &World, player: i32) -> Option<(i32, i32, i32)> {
    let p = maybe_position(world, player)?;
    let fd = &world.data.fishing_data;
    let dist = rnd_between(world, fd.bait_distance_min, fd.bait_distance_max) as f64;
    let angle = p.heading as f64 * (std::f64::consts::TAU / 65536.0);
    let bx = (p.x as f64 + angle.cos() * dist) as i32;
    let by = (p.y as f64 + angle.sin() * dist) as i32;
    if !in_zone(world, player, ZoneKind::Fishing) {
        return None;
    }
    let water_z = world
        .data
        .zone_data
        .zones_at_xy(bx, by)
        .find(|z| z.kind == ZoneKind::Water)
        .map(|z| z.territory.max_z)?;
    if world.geo.has_geo(bx, by)
        && (world.geo.get_height(bx, by, water_z) > water_z
            || world.geo.get_height(bx, by, p.z) > water_z)
    {
        return None;
    }
    Some((bx, by, water_z))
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

fn current_seq(world: &World, player: i32) -> u64 {
    world
        .objects
        .get_component::<FishingSession>(&player)
        .map(|f| f.cast_seq)
        .unwrap_or(0)
}

fn session_seq_matches(world: &World, player: i32, seq: u64) -> bool {
    world
        .objects
        .get_component::<FishingSession>(&player)
        .is_some_and(|f| f.is_fishing && f.cast_seq == seq)
}
