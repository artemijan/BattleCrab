//! `ai/areas/GardenOfAuthority/GardenOfAuthority`: Radin, Empress of
//! Judgment (25984), in the Garden of Authority.
//!
//! - Every day at 23:00 Radin appears for an hour. Players in
//!   `fg_authority_thz` get the "Empress of Judgment Radin has appeared"
//!   banner, an earthquake and the fourteen teleport-cube emitters.
//! - While she is out, stepping into one of the five "Garden Authority Cube"
//!   zones teleports a player to (-51348, 83629, -5089).
//! - Her killer gets an Improved Scroll: Enchant A-grade Weapon (5%), a
//!   Scroll: Enchant A-grade Weapon (10%) or a Scroll: Enchant A-grade Armor
//!   (85%), announced to the zone. Phon (34405) then appears for 5 minutes
//!   and the cubes go out. If she is still alive after the hour she is
//!   removed.
//! - Phon's page sells teleports to the Primeval Garden and the Garden of
//!   Eva for 1 000 000 adena.
//!
//! The cube zones have no id in the XML; they are listened to by name (Java
//! looks them up by name and listens on the id it assigns them).
//!
//! Java only lets a bypass through when the page the player was shown held
//! it (`validateHtmlAction`). The port has no such registry, so the
//! teleports here need the bypass's NPC to be Phon.
//!
//! Times are UTC here (the server's zone in Java).
//!
//! Java quirks kept:
//! - Phon appears at (-50394, 883279, -5131): y is 883279 where 83279 was
//!   meant, far off the map, so nobody can reach Phon or the teleports.
//! - The arrival branch of `onEnterZone` for `fg_authority_thz` never runs,
//!   because the script listens to the cube zones only. (It would spawn
//!   another Radin for each player walking in.)
//! - The page's event names are crossed with their destinations
//!   (`Garden_of_Eva_tele` goes to the Primeval Garden), and so are the
//!   button labels, so each button lands where its label says.
//! - The kill does not cancel the hour: when it runs out it removes Radin's
//!   body, if it is still there, and turns the cubes off again.
//! - The 23:00 start keeps the milliseconds of the load time.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PHON: i32 = 34405;
const BOSS: i32 = 25984;
const PHON_LOCATION: (i32, i32, i32, i32) = (-50394, 883279, -5131, 0);
const BOSS_LOCATION: (i32, i32, i32, i32) = (-50584, 83224, -5133, 0);
const COMBAT_DURATION_MS: u64 = 3_600_000;
const DESPAWN_TIME_PHON_MS: u64 = 5 * 60 * 1000;
const DAY_MS: i64 = 86_400_000;
const START_HOUR: i64 = 23;
const TELEPORT_STAGE_CUBES: [i32; 14] = [
    18202104, 18201704, 22250134, 18201504, 18201104, 18201406, 18201602, 18200106, 18201106,
    18200202, 18202002, 18202406, 18202206, 18201306,
];
const PRIMEVAL_GARDEN: (i32, i32, i32) = (219172, 92596, 269);
const GARDEN_OF_EVA: (i32, i32, i32) = (205204, 80084, -387);
const CUBE_EXIT: (i32, i32, i32) = (-51348, 83629, -5089);
const TELEPORT_FEE: i64 = 1_000_000;
const ZONE_NAMES: [&str; 5] = [
    "Garden Authority Cube1",
    "Garden Authority Cube2",
    "Garden Authority Cube3",
    "Garden Authority Cube4",
    "Garden Authority Cube5",
];
const ZONE_GENERAL: &str = "fg_authority_thz";

/// `ExShowScreenMessage.TOP_CENTER` / `BOTTOM_RIGHT`.
const TOP_CENTER: i32 = 2;
const BOTTOM_RIGHT: i32 = 8;
/// `EMPRESS_OF_JUDGMENT_RADIN_HAS_APPEARED`.
const RADIN_APPEARED: i32 = 1_805_082;
/// `S1_HAS_OBTAINED_SCROLL_ENCHANT_WEAPON`.
const OBTAINED_WEAPON_SCROLL: i32 = 1_804_489;
/// `S1_HAS_OBTAINED_SCROLL_ENCHANT_ARMOR`.
const OBTAINED_ARMOR_SCROLL: i32 = 1_804_490;
/// Improved Scroll: Enchant A-grade Weapon, Scroll: Enchant A-grade Weapon,
/// Scroll: Enchant A-grade Armor.
const IMPROVED_WEAPON_SCROLL: i32 = 33809;
const WEAPON_SCROLL: i32 = 729;
const ARMOR_SCROLL: i32 = 730;

/// The script's fields.
#[derive(Default)]
pub struct GardenOfAuthorityState {
    /// `_inProgress`.
    pub in_progress: bool,
    /// `_boss`, 0 for none.
    pub boss: i32,
}

/// The constructor's first run: today at 23:00 with the milliseconds of
/// `now`, or tomorrow if that has passed.
fn first_start_at(now: i64) -> i64 {
    let at = now - now.rem_euclid(DAY_MS) + START_HOUR * 3_600_000 + now.rem_euclid(1000);
    if at < now { at + DAY_MS } else { at }
}

fn to_zone(ctx: &mut QuestCtx, pkt: &[u8]) {
    let world = &mut *ctx.world;
    for oid in crate::game_loop::space::zones::players_in_zone_named(world, ZONE_GENERAL) {
        crate::game_loop::helpers::send_to_player(world, oid, pkt.to_vec());
    }
}

/// The fourteen `OnEventTrigger`s to the zone.
fn cubes(ctx: &mut QuestCtx, on: bool) {
    for id in TELEPORT_STAGE_CUBES {
        to_zone(ctx, &crate::network::enter_world::event_trigger(id, on));
    }
}

/// `handleEffects`.
fn handle_effects(ctx: &mut QuestCtx) {
    let banner = crate::network::server_packets::ex_show_screen_message_npc_string_effect(
        RADIN_APPEARED,
        TOP_CENTER,
        17_000,
        true,
        &[],
    );
    to_zone(ctx, &banner);
    cubes(ctx, true);
    // `sendEarthquake`: each player shakes where they stand.
    let world = &mut *ctx.world;
    for oid in crate::game_loop::space::zones::players_in_zone_named(world, ZONE_GENERAL) {
        let Some(pos) = crate::game_loop::space::position::maybe_position(world, oid) else {
            continue;
        };
        let pkt = crate::network::server_packets::earthquake(pos.x, pos.y, pos.z, 20, 7);
        crate::game_loop::helpers::send_to_player(world, oid, pkt);
    }
    ctx.world.garden_of_authority.boss =
        ctx.add_spawn(BOSS, BOSS_LOCATION, false, 0, 0).unwrap_or(0);
    ctx.add_timer("DESPAWN_BOSS", COMBAT_DURATION_MS, 0, 0);
}

/// `despawnBoss`.
fn despawn_boss(ctx: &mut QuestCtx) {
    ctx.world.garden_of_authority.in_progress = false;
    let boss = ctx.world.garden_of_authority.boss;
    if boss != 0 && ctx.npc_location(boss).is_some() {
        ctx.delete_npc_of(boss);
    }
    cubes(ctx, false);
}

/// `lastHitRewardMonsters`.
fn reward_killer(ctx: &mut QuestCtx) {
    let rnd = ctx.roll(100);
    let (item, message) = if rnd < 5 {
        (IMPROVED_WEAPON_SCROLL, OBTAINED_WEAPON_SCROLL)
    } else if rnd < 15 {
        (WEAPON_SCROLL, OBTAINED_WEAPON_SCROLL)
    } else {
        (ARMOR_SCROLL, OBTAINED_ARMOR_SCROLL)
    };
    let name = ctx.player_name();
    let pkt = crate::network::server_packets::ex_show_screen_message_npc_string_effect(
        message,
        BOTTOM_RIGHT,
        10_000,
        false,
        &[&name],
    );
    to_zone(ctx, &pkt);
    ctx.give_items(item, 1);
}

/// `teleportCheck`.
fn teleport_check(ctx: &mut QuestCtx, to: (i32, i32, i32)) {
    let (client_id, player) = (ctx.client_id, ctx.player);
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        ctx.world,
        client_id,
        player,
        57,
        TELEPORT_FEE,
        true,
    ) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            ctx.world,
            client_id,
            crate::network::server_packets::sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    crate::game_loop::combat::death::teleport_player(ctx.world, player, to.0, to.1, to.2);
}

pub struct GardenOfAuthority;

impl QuestScript for GardenOfAuthority {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GardenOfAuthority"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfAuthority"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BOSS]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[PHON]
    }
    fn enter_zone_names(&self) -> &[&'static str] {
        &ZONE_NAMES
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        ctx.add_timer("START", (first_start_at(now) - now).max(0) as u64, 0, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            // `scheduleAtFixedRate(this::start, …, 1 day)`.
            "START" => {
                ctx.add_timer("START", DAY_MS as u64, 0, 0);
                ctx.world.garden_of_authority.in_progress = true;
                handle_effects(ctx);
            }
            "DESPAWN_BOSS" => despawn_boss(ctx),
            _ => {}
        }
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc) != Some(PHON) {
            return None;
        }
        match event {
            "Garden_of_Eva_tele" => teleport_check(ctx, PRIMEVAL_GARDEN),
            "Primeval_Garden_tele" => teleport_check(ctx, GARDEN_OF_EVA),
            _ => {}
        }
        None
    }
    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player == 0 || !ctx.world.garden_of_authority.in_progress {
            return;
        }
        let (x, y, z) = CUBE_EXIT;
        let player = ctx.player;
        crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(ctx.get_htm("34405.htm"))
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.world.garden_of_authority.in_progress = false;
        reward_killer(ctx);
        ctx.add_spawn(PHON, PHON_LOCATION, false, DESPAWN_TIME_PHON_MS, 0);
        cubes(ctx, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-04 00:00 UTC.
    const MIDNIGHT: i64 = 1_793_750_400_000;

    #[test]
    fn the_first_start_is_the_next_23_00() {
        assert_eq!(
            first_start_at(MIDNIGHT + 1234),
            MIDNIGHT + 23 * 3_600_000 + 234
        );
        let late = MIDNIGHT + 23 * 3_600_000 + 60_000;
        assert_eq!(first_start_at(late), MIDNIGHT + DAY_MS + 23 * 3_600_000);
    }
}
