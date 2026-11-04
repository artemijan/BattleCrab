//! `ai/areas/FrostCastleZone/FrostLordCastleZone`: Frost Lord's Castle.
//!
//! - Tuesdays and Thursdays at 21:30 Reggiesys (or, 7% of the time,
//!   Slicing) appears for 16 hours; at 22:00 Tiron does. Each is rescheduled
//!   for the next such day when it despawns (dead or timed out).
//! - Killing Reggiesys or Slicing brings out one of its two Glakias and
//!   restarts the `glakias_mobs_pretorian` spawn; killing a Glakias takes
//!   those mobs away again. Killing Tiron leaves a Charged Crystal (34232)
//!   for 16 hours, whose spawn brings out the
//!   `mobs_Enhanced_with_Crystal_Energy` spawn and whose chat teleports to
//!   Glakias' residence.
//! - The Undercover Agent (34230) sells passages: the two inner spots for
//!   100 000 adena while no crystal is out, the four entrances for 500 000
//!   while one is.
//!
//! Java fires the teleport events from a global `ON_PLAYER_BYPASS` listener
//! with no NPC, before the bypass is routed; the `Script` link then fires the
//! same event again through the last folk NPC if the player is still in
//! range. Both are kept, so a teleport fires once (the player has left) and
//! a refused one fires twice.
//!
//! Java only lets a bypass through when the page the player was shown held
//! it, and the page's NPC is in range (`validateHtmlAction`). The port has
//! no such registry (see `client/bypass.rs`), so both routes here require
//! the player's last folk NPC to be in range and to be the NPC whose page
//! offers the button: the crystal for its teleport, the agent for the
//! passages of the page it would show now. The raid spawns are timer events
//! only and cannot be reached by a bypass.
//!
//! Times are UTC here (the server's zone in Java).
//!
//! Java quirks kept:
//! - A refused passage sends "not enough adena" and "not enough money to use
//!   the function", both twice (see above).
//! - Reggiesys and Slicing spawn at (14859, 142621, -11861), far from the
//!   castle's other points (x near 145 000–150 000).
//! - The north-western and south-western entrances are the same point.
//! - Tiron's arrival banner goes to `frost_castle_zone` and `Glakias_castle`
//!   only, not `frost_castle_zone2`.
//! - The Undercover Agent in the Ancient Ruins (34230 has a spawn there too)
//!   offers the same passages.
//! - The agent's "crystal is out" check reads the last crystal Tiron's death
//!   left; here it is any live 34232, which is the same NPC on this dist
//!   (34232 has no spawn of its own).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const REGGIESYS: i32 = 25942;
const SLICING: i32 = 25943;
const TIRON: i32 = 29135;
const CHARGED_CRYSTAL: i32 = 34232;
const REGGIESYS_GLAKIAS: [i32; 2] = [29136, 29137];
const SLICING_GLAKIAS: [i32; 2] = [29138, 29139];
const UNDERCOVER_AGENT: i32 = 34230;

const REGGIESYS_SLICING_SPAWN_LOC: (i32, i32, i32, i32) = (14859, 142621, -11861, 20525);
const TIRON_SPAWN_LOC: (i32, i32, i32, i32) = (149943, 144657, -12211, 28725);
const CHARGED_CRYSTAL_SPAWN_LOC: (i32, i32, i32, i32) = (149216, 143823, -12200, 48000);
const GLAKIAS_SPAWN_LOC: (i32, i32, i32, i32) = (114713, -114799, -11209, 33289);

const NORTH_EASTERN_ENTRANCE: (i32, i32, i32) = (-56255, 13537, -3336);
const SOUTH_EASTERN_ENTRANCE: (i32, i32, i32) = (-49550, 17189, -3016);
const NORTH_WESTERN_ENTRANCE: (i32, i32, i32) = (-52849, 5272, -240);
const SOUTH_WESTERN_ENTRANCE: (i32, i32, i32) = (-52849, 5272, -240);
const CROSSROAD: (i32, i32, i32) = (145598, 144091, -11789);
const NORTHERN_SECRET_PASSAGE: (i32, i32, i32) = (149478, 147145, -12339);
const GLAKIAS_RESIDENCE: (i32, i32, i32) = (113479, -114804, -11076);

const ZONES: [&str; 2] = ["frost_castle_zone", "Glakias_castle"];
const BATTLE_MOBS: &str = "glakias_mobs_pretorian";
const ENHANCED_MOBS: &str = "mobs_Enhanced_with_Crystal_Energy";

/// `Calendar.TUESDAY`, `Calendar.THURSDAY`.
const DAYS_OF_WEEK: [i64; 2] = [3, 5];
const FIRST_RAID_TIME: (i64, i64) = (21, 30);
const SECOND_RAID_TIME: (i64, i64) = (22, 0);
const DESPAWN_DELAY_MS: u64 = 16 * 60 * 60 * 1000;
const DAY_MS: i64 = 86_400_000;

const SCRIPT_BYPASS: &str = "Script FrostLordCastleZone ";

/// `NpcStringId.HEATHEN_BLASPHEMERS_OF_THIS_HOLY_PLACE_AND_OUR_LORD_YOU_WILL_BE_PUNISHED`.
const TIRON_BANNER: i32 = 1_804_336;
/// `ExShowScreenMessage.BOTTOM_CENTER`.
const BOTTOM_CENTER: i32 = 7;

/// `getNextDateMilis`: today at the time, then day by day for a week, the
/// first that is the weekday and still ahead (milliseconds of now kept).
fn next_date_millis(now: i64, day_of_week: i64, (hour, minute): (i64, i64)) -> i64 {
    let mut at =
        now - now.rem_euclid(DAY_MS) + (hour * 60 + minute) * 60_000 + now.rem_euclid(1000);
    for _ in 0..7 {
        if crate::game_loop::upkeep::restart::calendar_day_of_week(at) as i64 == day_of_week
            && at > now
        {
            return at;
        }
        at += DAY_MS;
    }
    at
}

/// `scheduleFirstRaid` / `scheduleSecondRaid`: the sooner of the two days,
/// as a `startQuestTimer` on no NPC and no player.
fn schedule_raid(ctx: &mut QuestCtx, event: &str, time: (i64, i64)) {
    let now = ctx.world.now_millis();
    let at = DAYS_OF_WEEK
        .iter()
        .map(|&day| next_date_millis(now, day, time))
        .min()
        .unwrap_or(now);
    if !ctx.has_timer(event, 0, 0) {
        ctx.add_timer(event, (at - now).max(0) as u64, 0, 0);
    }
}

/// `teleportCheck`.
fn teleport_check(ctx: &mut QuestCtx, location_id: i32) {
    let (fee, to) = match location_id {
        1 => (100_000, CROSSROAD),
        2 => (100_000, NORTHERN_SECRET_PASSAGE),
        3 => (500_000, NORTH_EASTERN_ENTRANCE),
        4 => (500_000, SOUTH_EASTERN_ENTRANCE),
        5 => (500_000, NORTH_WESTERN_ENTRANCE),
        6 => (500_000, SOUTH_WESTERN_ENTRANCE),
        _ => return,
    };
    let (client_id, player) = (ctx.client_id, ctx.player);
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        ctx.world, client_id, player, 57, fee, true,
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

/// The `validateHtmlAction` stand-in: whether `origin`'s page offers
/// `event`. The agent offers the inner passages while no crystal is out and
/// the entrances while one is (`onFirstTalk`).
fn page_offers(ctx: &QuestCtx, origin: i32, event: &str) -> bool {
    let Some(origin_id) = crate::game_loop::npc::npc_id_of(ctx.world, origin) else {
        return false;
    };
    let crystal_out = !ctx.world.npcs_with_id(CHARGED_CRYSTAL).is_empty();
    match event {
        "Crystal_Energy_Teleport" => origin_id == CHARGED_CRYSTAL,
        "Crossroad" | "Northern_Secret_Passage" => origin_id == UNDERCOVER_AGENT && !crystal_out,
        "The_north_eastern_entrance"
        | "The_south_eastern_entrance"
        | "The_north_western_entrance"
        | "The_south_western_entrance" => origin_id == UNDERCOVER_AGENT && crystal_out,
        _ => false,
    }
}

/// `onEvent` for a bypass: the page check, then the event.
fn handle_bypass_event(ctx: &mut QuestCtx, origin: i32, event: &str) {
    if page_offers(ctx, origin, event) {
        handle_event(ctx, event);
    }
}

/// `onEvent`.
fn handle_event(ctx: &mut QuestCtx, event: &str) {
    match event {
        "Crossroad" => teleport_check(ctx, 1),
        "Northern_Secret_Passage" => teleport_check(ctx, 2),
        "The_north_eastern_entrance" => teleport_check(ctx, 3),
        "The_south_eastern_entrance" => teleport_check(ctx, 4),
        "The_north_western_entrance" => teleport_check(ctx, 5),
        "The_south_western_entrance" => teleport_check(ctx, 6),
        "Crystal_Energy_Teleport" => {
            let player = ctx.player;
            let (x, y, z) = GLAKIAS_RESIDENCE;
            crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
        }
        "FIRST_RAID_SPAWN" => {
            let id = if ctx.roll(100) < 7 {
                SLICING
            } else {
                REGGIESYS
            };
            ctx.add_spawn(id, REGGIESYS_SLICING_SPAWN_LOC, false, DESPAWN_DELAY_MS, 0);
        }
        "SECOND_RAID_SPAWN" => {
            ctx.add_spawn(TIRON, TIRON_SPAWN_LOC, false, DESPAWN_DELAY_MS, 0);
        }
        _ => {}
    }
}

/// `ZoneType.broadcastPacket` on the two zones.
fn banner_to_zones(ctx: &mut QuestCtx) {
    let pkt = crate::network::server_packets::ex_show_screen_message_npc_string_effect(
        TIRON_BANNER,
        BOTTOM_CENTER,
        17_000,
        true,
        &[],
    );
    let world = &mut *ctx.world;
    for name in ZONES {
        let Some(zone) = world.data.zone_data.zones.iter().find(|z| z.name == name) else {
            continue;
        };
        let players: Vec<i32> = world
            .in_game_player_oids()
            .filter(|&oid| crate::game_loop::helpers::in_zone(world, oid, zone))
            .collect();
        for oid in players {
            crate::game_loop::helpers::send_to_player(world, oid, pkt.clone());
        }
    }
}

/// Glakias for a first-raid boss, then the pretorians restarted.
fn call_glakias(ctx: &mut QuestCtx, glakias: [i32; 2]) {
    let id = glakias[ctx.roll(glakias.len() as i32) as usize];
    ctx.add_spawn(id, GLAKIAS_SPAWN_LOC, false, DESPAWN_DELAY_MS, 0);
    crate::game_loop::npc::spawn_scripts::despawn_template_named(ctx.world, BATTLE_MOBS);
    crate::game_loop::npc::spawn_scripts::spawn_template_named(ctx.world, BATTLE_MOBS);
}

pub struct FrostLordCastleZone;

const KILL_IDS: [i32; 7] = [REGGIESYS, SLICING, TIRON, 29136, 29137, 29138, 29139];

impl QuestScript for FrostLordCastleZone {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FrostLordCastleZone"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FrostCastleZone"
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
        &KILL_IDS
    }
    fn despawn_npcs(&self) -> &[i32] {
        &[REGGIESYS, SLICING, TIRON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[UNDERCOVER_AGENT, CHARGED_CRYSTAL]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[TIRON, CHARGED_CRYSTAL]
    }
    fn handles_global_events(&self) -> bool {
        true
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        schedule_raid(ctx, "FIRST_RAID_SPAWN", FIRST_RAID_TIME);
        schedule_raid(ctx, "SECOND_RAID_SPAWN", SECOND_RAID_TIME);
    }
    /// The `Script` link route: its NPC is the in-range last folk NPC.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let origin = ctx.npc;
        handle_bypass_event(ctx, origin, event);
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        handle_event(ctx, event);
    }
    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        if command.starts_with(SCRIPT_BYPASS) {
            let event = command.replace(SCRIPT_BYPASS, "");
            if let Some(origin) = ctx.last_folk_npc_in_range() {
                handle_bypass_event(ctx, origin, &event);
            }
        }
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        match ctx.npc_id {
            CHARGED_CRYSTAL => Some(ctx.get_htm("34232.htm")),
            UNDERCOVER_AGENT => {
                let crystal_out = !ctx.world.npcs_with_id(CHARGED_CRYSTAL).is_empty();
                Some(ctx.get_htm(if crystal_out {
                    "34230-full.htm"
                } else {
                    "34230.htm"
                }))
            }
            _ => None,
        }
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        match ctx.npc_id {
            TIRON => banner_to_zones(ctx),
            CHARGED_CRYSTAL => {
                crate::game_loop::npc::spawn_scripts::spawn_template_named(
                    ctx.world,
                    ENHANCED_MOBS,
                );
            }
            _ => {}
        }
    }
    fn on_npc_despawn(&self, ctx: &mut QuestCtx) {
        match ctx.npc_id {
            REGGIESYS | SLICING => schedule_raid(ctx, "FIRST_RAID_SPAWN", FIRST_RAID_TIME),
            TIRON => schedule_raid(ctx, "SECOND_RAID_SPAWN", SECOND_RAID_TIME),
            _ => {}
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        match ctx.npc_id {
            REGGIESYS => call_glakias(ctx, REGGIESYS_GLAKIAS),
            SLICING => call_glakias(ctx, SLICING_GLAKIAS),
            TIRON => {
                ctx.add_spawn(
                    CHARGED_CRYSTAL,
                    CHARGED_CRYSTAL_SPAWN_LOC,
                    false,
                    DESPAWN_DELAY_MS,
                    0,
                );
            }
            // `deleteGlakiasSpawns`.
            id if REGGIESYS_GLAKIAS.contains(&id) || SLICING_GLAKIAS.contains(&id) => {
                crate::game_loop::npc::spawn_scripts::despawn_template_named(
                    ctx.world,
                    BATTLE_MOBS,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-03, a Tuesday, 00:00 UTC.
    const TUESDAY: i64 = 1_793_664_000_000;
    const HOUR: i64 = 3_600_000;

    #[test]
    fn the_raid_is_the_next_tuesday_or_thursday_evening() {
        // Tuesday noon → Tuesday 21:30.
        assert_eq!(
            next_date_millis(TUESDAY + 12 * HOUR, 3, FIRST_RAID_TIME),
            TUESDAY + 21 * HOUR + 30 * 60_000
        );
        // Tuesday 23:00 → Thursday for 5, next Tuesday for 3.
        assert_eq!(
            next_date_millis(TUESDAY + 23 * HOUR, 5, FIRST_RAID_TIME),
            TUESDAY + 2 * DAY_MS + 21 * HOUR + 30 * 60_000
        );
        assert_eq!(
            next_date_millis(TUESDAY + 23 * HOUR, 3, FIRST_RAID_TIME),
            TUESDAY + 7 * DAY_MS + 21 * HOUR + 30 * 60_000
        );
    }
}
