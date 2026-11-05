//! `ai/bosses/SevenSignsRBs`: the sanctums of Anakim (25286) and Lilith
//! (25283).
//!
//! - The Gatekeeper Spirits take a player into the sanctum while its boss is
//!   up (status ALIVE): the player's party or command channel, all within
//!   1000 of the spirit and within the sanctum's 300-player cap, a GM alone,
//!   or a lone player within 1000.
//! - A boss's death puts the other boss under five minutes of invulnerability
//!   (with the INVINCIBILITY look) a second later, and leaves an exit spirit
//!   (31088) by the body for ten minutes. The exit spirit sends players in
//!   Anakim's sanctum to the Dark Elven village and those in Lilith's to
//!   Aden.
//!
//! The spirits' events check the NPC the bypass came from, standing in for
//! Java's `validateHtmlAction`, which the port lacks: each works only from
//! the spirit whose page offers it. The two `REMOVE_PLAYERS_FROM_ZONE_*`
//! events are on no page and nothing schedules them.
//!
//! # Java quirks kept
//!
//! - A party is teleported member by member; the first member out of range
//!   stops the loop with a message, after the earlier members have gone.
//! - The GM entry to Lilith says "You have entered as GM/Admin to Anakim
//!   Instance".
//! - The invulnerability ends on whichever NPC the manager holds, even a
//!   corpse or a boss that has respawned since.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ANAKIM_GATEKEEPER_SPIRIT: i32 = 31089;
const LILITH_GATEKEEPER_SPIRIT: i32 = 31087;
const GATEKEEPER_SPIRIT_OUT_TELEPORT: i32 = 31088;
const ANAKIM: i32 = 25286;
const LILITH: i32 = 25283;

const MAX_PLAYERS_IN_ZONE: usize = 300;
const ANAKIM_ZONE: i32 = 70052;
const LILITH_ZONE: i32 = 70053;

const TELEPORT_TO_LILITH: (i32, i32, i32) = (185657, -10112, -5496);
const TELEPORT_TO_ANAKIM: (i32, i32, i32) = (-7283, 19086, -5496);
const TELEPORT_TO_DARK_ELVEN: [(i32, i32, i32); 4] = [
    (12168, 17149, -4575),
    (11688, 18219, -4585),
    (10502, 17112, -4588),
    (11169, 15922, -4585),
];
const TELEPORT_TO_ADEN: [(i32, i32, i32); 4] = [
    (148053, 26935, -2206),
    (148053, 28017, -2269),
    (146558, 28017, -2269),
    (146558, 26935, -2206),
];
const INVUL_MS: u64 = 300_000;
const OUT_SPIRIT_DESPAWN_MS: u64 = 600_000;

/// `DatabaseSpawnManager.getNpcs().get(id)`: the boss NPC the manager holds,
/// a living one first.
fn boss_npc(ctx: &QuestCtx, id: i32) -> Option<i32> {
    let npcs = ctx.world.npcs_with_id(id);
    npcs.iter()
        .copied()
        .find(|&o| !ctx.is_oid_dead(o))
        .or_else(|| npcs.first().copied())
}

/// `getStatus(id) == ALIVE`.
fn alive(ctx: &QuestCtx, id: i32) -> bool {
    boss_npc(ctx, id).is_some_and(|o| !ctx.is_oid_dead(o))
}

fn message(ctx: &QuestCtx, player: i32, text: &str) {
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

fn teleport(ctx: &mut QuestCtx, player: i32, (x, y, z): (i32, i32, i32)) {
    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
}

fn within_1000(ctx: &QuestCtx, player: i32, npc: i32) -> bool {
    crate::geo::distance::distance_3d(ctx.world, player, npc).is_some_and(|d| d <= 1000.0)
}

fn zone_has(ctx: &QuestCtx, zone_id: i32, oid: i32) -> bool {
    ctx.world
        .data
        .zone_data
        .by_id(zone_id)
        .is_some_and(|z| crate::game_loop::helpers::in_zone(ctx.world, oid, z))
}

/// `ANAKIM_ENTER` / `LILITH_ENTER`.
fn enter(ctx: &mut QuestCtx, boss: i32, zone: i32, to: (i32, i32, i32)) {
    let (player, npc) = (ctx.player, ctx.npc);
    let (absent, full) = if boss == ANAKIM {
        ("Anakim is not present at the moment", "Anakims Sanctum")
    } else {
        ("Lilith is not present at the moment", "Lilith Sanctum")
    };
    if !alive(ctx, boss) {
        message(ctx, player, absent);
        return;
    }
    if let Some(party_members) = ctx.party_members() {
        let members = ctx.command_channel().map_or(party_members, |(_, cc)| cc);
        let inside = crate::game_loop::space::zones::players_in_zone(ctx.world, zone).len();
        if members.len() > MAX_PLAYERS_IN_ZONE.saturating_sub(inside) {
            message(
                ctx,
                player,
                &format!("{full} reached {MAX_PLAYERS_IN_ZONE} players. You cannot enter now."),
            );
            return;
        }
        for member in members {
            if !within_1000(ctx, member, npc) {
                let name =
                    crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
                message(
                    ctx,
                    player,
                    &format!("Player {name} must go closer to Gatekeeper Spirit."),
                );
                break;
            }
            teleport(ctx, member, to);
        }
    } else if crate::game_loop::helpers::is_gm(ctx.world, player) {
        teleport(ctx, player, to);
        message(
            ctx,
            player,
            "SYS: You have entered as GM/Admin to Anakim Instance",
        );
    } else {
        if !within_1000(ctx, player, npc) {
            message(ctx, player, "You must go closer to Gatekeeper Spirit.");
            return;
        }
        teleport(ctx, player, to);
    }
}

/// `REMOVE_PLAYERS_FROM_ZONE_*`.
fn remove_players(ctx: &mut QuestCtx, zone: i32, (x, y, z): (i32, i32, i32)) {
    for player in crate::game_loop::space::zones::players_in_zone(ctx.world, zone) {
        let to = (x + ctx.world.roll(50), y + ctx.world.roll(50), z);
        teleport(ctx, player, to);
    }
}

/// `TELEPORT_OUT`.
fn teleport_out(ctx: &mut QuestCtx) {
    let player = ctx.player;
    let table = if zone_has(ctx, ANAKIM_ZONE, player) {
        &TELEPORT_TO_DARK_ELVEN
    } else if zone_has(ctx, LILITH_ZONE, player) {
        &TELEPORT_TO_ADEN
    } else {
        return;
    };
    let (x, y, z) = table[ctx.world.roll(table.len() as i32) as usize];
    let to = (x + ctx.world.roll(100), y + ctx.world.roll(100), z);
    teleport(ctx, player, to);
}

fn set_invul(ctx: &mut QuestCtx, boss: i32, on: bool) {
    let Some(npc) = boss_npc(ctx, boss) else {
        return;
    };
    crate::game_loop::helpers::update_admin_flags(ctx.world, npc, |f| f.invul = on);
    ctx.set_abnormal_visual(npc, "INVINCIBILITY", on);
}

/// The page that offers each spirit event.
fn page_offers(ctx: &QuestCtx, event: &str) -> bool {
    let origin = ctx.npc_id;
    match event {
        "ANAKIM_ENTER" => origin == ANAKIM_GATEKEEPER_SPIRIT,
        "LILITH_ENTER" => origin == LILITH_GATEKEEPER_SPIRIT,
        "TELEPORT_OUT" => origin == GATEKEEPER_SPIRIT_OUT_TELEPORT,
        _ => false,
    }
}

/// `onEvent`.
fn handle_event(ctx: &mut QuestCtx, event: &str) {
    match event {
        "ANAKIM_ENTER" => enter(ctx, ANAKIM, ANAKIM_ZONE, TELEPORT_TO_ANAKIM),
        "LILITH_ENTER" => enter(ctx, LILITH, LILITH_ZONE, TELEPORT_TO_LILITH),
        "REMOVE_PLAYERS_FROM_ZONE_ANAKIM" => {
            remove_players(ctx, ANAKIM_ZONE, (-20185, 13476, -4901))
        }
        "REMOVE_PLAYERS_FROM_ZONE_LILITH" => {
            remove_players(ctx, LILITH_ZONE, (171346, -17599, -4901))
        }
        "TELEPORT_OUT" => teleport_out(ctx),
        "ANAKIM_DEATH_CAST_LILITH_INVUL" if alive(ctx, LILITH) => {
            set_invul(ctx, LILITH, true);
            let player = ctx.player;
            ctx.start_quest_timer_for("LILITH_INVUL_END", INVUL_MS, 0, player, false);
        }
        "LILITH_DEATH_CAST_ANAKIM_INVUL" if alive(ctx, ANAKIM) => {
            set_invul(ctx, ANAKIM, true);
            let player = ctx.player;
            ctx.start_quest_timer_for("ANAKIM_INVUL_END", INVUL_MS, 0, player, false);
        }
        "LILITH_INVUL_END" => set_invul(ctx, LILITH, false),
        "ANAKIM_INVUL_END" => set_invul(ctx, ANAKIM, false),
        _ => {}
    }
}

/// `ai/bosses/SevenSignsRBs/SevenSignsRBs`.
pub struct SevenSignsRBs;

impl QuestScript for SevenSignsRBs {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SevenSignsRBs"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/SevenSignsRBs"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANAKIM_GATEKEEPER_SPIRIT, LILITH_GATEKEEPER_SPIRIT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            ANAKIM_GATEKEEPER_SPIRIT,
            LILITH_GATEKEEPER_SPIRIT,
            GATEKEEPER_SPIRIT_OUT_TELEPORT,
        ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ANAKIM, LILITH]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ANAKIM, LILITH]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if page_offers(ctx, event) {
            handle_event(ctx, event);
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        handle_event(ctx, event);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let instance = crate::game_loop::helpers::instance_of(ctx.world, npc);
        let (event, at) = match ctx.npc_id {
            ANAKIM => ("ANAKIM_DEATH_CAST_LILITH_INVUL", (-6664, 18501, -5495, 0)),
            _ => ("LILITH_DEATH_CAST_ANAKIM_INVUL", (185062, -9612, -5493, 0)),
        };
        ctx.start_quest_timer_for(event, 1000, 0, 0, false);
        ctx.add_spawn(
            GATEKEEPER_SPIRIT_OUT_TELEPORT,
            at,
            false,
            OUT_SPIRIT_DESPAWN_MS,
            instance,
        );
    }
}
