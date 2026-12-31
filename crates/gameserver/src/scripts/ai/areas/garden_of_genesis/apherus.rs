//! Apherus' prison in the Garden of Genesis — port of
//! `dist/game/data/scripts/ai/areas/GardenOfGenesis/Apherus/` and
//! `ApherusLookout/`.
//!
//! A slain Lookout leaves three packages, and one in fourteen or so has a
//! key. At any of the four gates a key opens the prison four times in ten,
//! else it breaks and four guards come. Apherus cannot be hurt until the gates
//! open, recovers while outside, and calls subordinates when struck.
//!
//! F218: Java never noted that the gates were open, so whoever went in was
//! sent to town, and each click on a gate took another key.

use crate::game_loop::helpers::{is_gm, is_playable, player_name, send_to_client};
use crate::game_loop::net::broadcast::broadcast_from;
use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use network::server_packets::ex_show_screen_message_npc_string_effect;

const APHERUS: i32 = 25775;
const SUBORDINATE: i32 = 25865;
const GATES: [i32; 4] = [33133, 33134, 33135, 33136];
const DOORS: [i32; 4] = [26_210_041, 26_210_042, 26_210_043, 26_210_044];
const GUARDS: [i32; 3] = [25776, 25777, 25778];
const KEY: i32 = 17373;
const PRISON_ZONE: i32 = 60060;
const RECOVERY: i32 = 14088;
const INVINCIBILITY: i32 = 14201;

const LOOKOUT: i32 = 22964;
const PACKAGES: [i32; 3] = [19001, 19002, 19003];

const BREAK_INVINCIBILITY: &str = "buff";
/// Java's zone enter and exit for the boss (`isRaid`): he looks each second
/// where he is, which also catches him being put inside without moving.
const WHERE_AM_I: &str = "where";
/// Between the zone's floor and ceiling, -877 and -857.
const PRISON_Z: i32 = -867;

const TOP_CENTER: i32 = 2;
// NpcStringIds
const GARDEN_DOOR_WAS_OPENED: i32 = 1_811_740;
const S1_THE_KEY_DOES_NOT_MATCH: i32 = 1_811_202;
const MOVED_TO_APHERUS_DIMENSION: i32 = 1_811_790;

pub struct Apherus;

/// The gates themselves say whether the prison is open.
fn is_open(ctx: &QuestCtx) -> bool {
    ctx.world.geo.doors.is_open(DOORS[0])
}

fn set_doors(ctx: &mut QuestCtx, open: bool) {
    for door in DOORS {
        set_door_by_id(ctx.world, door, open);
    }
}

/// Outside his prison Apherus recovers.
fn recover_outside(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    let Some((x, y, _)) = pos_of(ctx.world, npc) else {
        return;
    };
    if ctx.is_oid_dead(npc) {
        return;
    }
    let inside = ctx
        .world
        .data
        .zone_data
        .zones_at(x, y, PRISON_Z)
        .any(|z| z.id == PRISON_ZONE);
    let recovering = ctx.is_affected_by_skill(npc, RECOVERY);
    if inside && recovering {
        ctx.stop_skill_effects(npc, RECOVERY);
    } else if !inside && !recovering {
        ctx.apply_skill_effects(RECOVERY, 1, npc, npc);
    }
}

impl QuestScript for Apherus {
    fn id(&self) -> i32 {
        // An AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Apherus"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfGenesis/Apherus"
    }
    fn start_npcs(&self) -> &[i32] {
        &GATES
    }
    fn talk_npcs(&self) -> &[i32] {
        &GATES
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &GATES
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[APHERUS]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[APHERUS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[APHERUS]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[PRISON_ZONE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if is_open(ctx) || !ctx.take_items(KEY, 1) {
            return Some("apherusDoor-no.html".to_string());
        }
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.roll(100) > 60 {
            set_doors(ctx, true);
            ctx.add_timer(BREAK_INVINCIBILITY, 500, npc, player);
            let opened = ex_show_screen_message_npc_string_effect(
                GARDEN_DOOR_WAS_OPENED,
                TOP_CENTER,
                3000,
                true,
                &[],
            );
            broadcast_from(ctx.world, npc, &opened);
            return None;
        }
        let (x, y, z) = pos_of(ctx.world, player)?;
        for _ in 0..4 {
            let guard = GUARDS[ctx.roll(3) as usize];
            let (dx, dy) = (ctx.roll(21) + 10, ctx.roll(21) + 10);
            if let Some(guard) = ctx.add_spawn(guard, (x + dx, y + dy, z, 0), false, 600_000, 0) {
                ctx.npc_set_running(guard);
                ctx.npc_attack_player_desire(guard, player);
            }
        }
        let name = player_name(ctx.world, player).unwrap_or_default();
        let broken = ex_show_screen_message_npc_string_effect(
            S1_THE_KEY_DOES_NOT_MATCH,
            TOP_CENTER,
            6000,
            true,
            &[&name],
        );
        send_to_client(ctx.world, ctx.client_id, broken);
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == WHERE_AM_I {
            return recover_outside(ctx);
        }
        for npc in ctx.visible_npcs(ctx.npc, Some(3000)) {
            if npc_id_of(ctx.world, npc) == Some(APHERUS) {
                ctx.stop_skill_effects(npc, INVINCIBILITY);
            }
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.apply_skill_effects(INVINCIBILITY, 1, ctx.npc, ctx.npc);
        set_doors(ctx, false);
        ctx.add_repeating_timer(WHERE_AM_I, 1000, ctx.npc, 0);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.roll(120) >= 2 || ctx.is_oid_dead(ctx.npc) {
            return;
        }
        let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let at = (x + ctx.roll(61) - 30, y + ctx.roll(61) - 30, z, heading);
        let player = ctx.player;
        if let Some(subordinate) = ctx.add_spawn(SUBORDINATE, at, true, 300_000, 0) {
            ctx.npc_attack_player_desire(subordinate, player);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for npc in ctx.visible_npcs(ctx.npc, Some(1500)) {
            if npc_id_of(ctx.world, npc) == Some(SUBORDINATE) {
                ctx.delete_npc_of(npc);
            }
        }
    }

    fn zone_hears_npcs(&self) -> bool {
        true
    }

    /// `onEnterZone`: a playable (a player, or a summon) walking into the shut
    /// prison goes to town. The boss's own enter/exit (`isRaid`) stays with
    /// the `WHERE_AM_I` poll.
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        if !is_playable(ctx.world, creature) || is_open(ctx) || is_gm(ctx.world, creature) {
            return;
        }
        if ctx.player != 0 {
            crate::game_loop::combat::death::teleport_to_town(ctx.world, creature, 0);
        } else if let Some((x, y, z)) =
            crate::game_loop::combat::death::restart::town_location(ctx.world, creature, 0)
        {
            // `Summon.teleToLocation(TOWN)`: `getNearestTownRespawn`.
            crate::game_loop::npc::relocate_npc(ctx.world, creature, x, y, z, 0);
        }
    }
}

pub struct ApherusLookout;

impl QuestScript for ApherusLookout {
    fn id(&self) -> i32 {
        // An AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "ApherusLookout"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfGenesis/ApherusLookout"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &PACKAGES
    }
    fn kill_npcs(&self) -> &[i32] {
        &[LOOKOUT]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("19001.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Java deletes whatever NPC the player last spoke to.
        if event != "open_bag" || !PACKAGES.contains(&ctx.npc_id) {
            return None;
        }
        if ctx.roll(100) < 7 {
            let found = ex_show_screen_message_npc_string_effect(
                MOVED_TO_APHERUS_DIMENSION,
                TOP_CENTER,
                3000,
                true,
                &[],
            );
            broadcast_from(ctx.world, ctx.npc, &found);
            ctx.give_items(KEY, 1);
        }
        ctx.delete_npc();
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        for package in PACKAGES {
            if let Some(package) = ctx.add_spawn(package, (x, y, z, 0), true, 120_000, 0) {
                ctx.npc_set_immobilized(package, true);
            }
        }
    }
}
