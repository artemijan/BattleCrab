//! `ai/areas/DwellingOfSpiritsResidence/ResidenceOfKingProcella`: King
//! Procella (29107), his three Guardians (29112-29114) and his Storms
//! (29115). Everything here runs only inside an instance; Procella lives in
//! the Dwelling of Spirits instance, which comes with the instances
//! milestone.
//!
//! - 5 seconds after Procella spawns, and every minute after that, he casts
//!   Hurricane Summon (50042) and a Storm appears within 500 of him, up to 16
//!   Storms in all.
//! - 285-315 seconds after he spawns, the three Guardians appear and a second
//!   later Procella turns invisible. When all three are dead he shows again a
//!   second later. Each time he hides, the next Guardian round is set
//!   285-315 seconds out.
//! - Every 100 ms each Storm looks for a player of the instance within 100 of
//!   itself. On one that knows Hurricane Bolt (50043) it casts Hurricane Bolt
//!   level 1, unless the player already carries level 1 of it.
//!
//! Java quirks kept:
//! - Players do not learn Hurricane Bolt, so the Storms never cast it: they
//!   only stop what they were doing when a player comes near.
//! - The Storm check looks at one player of the instance only
//!   (`findAny`; here the lowest object id), whoever is nearest.
//! - Procella's kill cancels his timers only for the killer, and they were
//!   started for no player, so nothing is cancelled: Storms keep spawning
//!   around his body, and a pending Guardian round still comes, until the
//!   body decays and takes its timers with it.
//! - If the three Guardians die within a second of appearing, the "show"
//!   they start is the pending "hide" itself: Procella hides anyway and stays
//!   hidden, with no Guardians, until the next round.
//! - The Guardians are fetched from the last round's slots: a Guardian kill
//!   with an older round's Guardians still standing counts only the newest.
//!
//! Not kept:
//! - `procellaStorm.setRandomWalking(true)` is the Storm template's default
//!   already, so nothing is set.
//! - The Storm's `setTarget(player)` before the Bolt branch has no port of
//!   its own: the cast aims at the player, and with no cast there is no
//!   target to show.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const PROCELLA: i32 = 29107;
const PROCELLA_GUARDIAN_1: i32 = 29112;
const PROCELLA_GUARDIAN_2: i32 = 29113;
const PROCELLA_GUARDIAN_3: i32 = 29114;
const PROCELLA_STORM: i32 = 29115;
const HURRICANE_SUMMON: i32 = 50042;
const HURRICANE_BOLT: i32 = 50043;
const STORM_MAX_COUNT: i64 = 16;
const STORM_HEADING: i32 = 31011;
const STORM_CHECK_MS: u64 = 100;
const STORM_RANGE: i32 = 100;
/// `minion1`..`minion3`: each Guardian and where it appears.
const GUARDIANS: [(&str, i32, (i32, i32, i32, i32)); 3] = [
    (
        "minion1",
        PROCELLA_GUARDIAN_1,
        (212663, 179421, -15486, 31011),
    ),
    (
        "minion2",
        PROCELLA_GUARDIAN_2,
        (213258, 179822, -15486, 12001),
    ),
    (
        "minion3",
        PROCELLA_GUARDIAN_3,
        (212558, 179974, -15486, 12311),
    ),
];

/// `startQuestTimer`: Java skips a name already pending for the same NPC and
/// player.
fn start_timer(ctx: &mut QuestCtx, event: &str, ms: u64, npc: i32, player: i32) {
    if !ctx.has_timer(event, npc, player) {
        ctx.add_timer(event, ms, npc, player);
    }
}

/// `300000 + getRandom(-15000, 15000)`.
fn guardian_round_delay(ctx: &mut QuestCtx) -> u64 {
    (300_000 + ctx.roll(30_001) - 15_000) as u64
}

fn spawn_minion(ctx: &mut QuestCtx, instance: i32) {
    if ctx.npc_id != PROCELLA {
        return;
    }
    for (key, npc_id, at) in GUARDIANS {
        let oid = ctx.add_spawn(npc_id, at, true, 0, instance).unwrap_or(0);
        ctx.set_instance_param(instance, key, i64::from(oid));
    }
    if let Some(procella) = ctx.instance_npc(instance, PROCELLA) {
        start_timer(ctx, "HIDE_PROCELLA", 1000, procella, 0);
    }
}

fn spawn_storm(ctx: &mut QuestCtx, instance: i32) {
    let count = ctx.instance_param(instance, "stormCount");
    if count >= STORM_MAX_COUNT {
        return;
    }
    let Some(procella) = ctx.instance_npc(instance, PROCELLA) else {
        return;
    };
    let Some((x, y, z, _)) = ctx.npc_location(procella) else {
        return;
    };
    ctx.npc_do_cast(procella, HURRICANE_SUMMON, 1);
    let dx = ctx.roll(1001) - 500;
    let dy = ctx.roll(1001) - 500;
    let storm = ctx.add_spawn(
        PROCELLA_STORM,
        (x + dx, y + dy, z, STORM_HEADING),
        true,
        0,
        instance,
    );
    ctx.set_instance_param(instance, "stormCount", count + 1);
    start_timer(ctx, "SPAWN_STORM", 60_000, procella, 0);
    if let Some(storm) = storm {
        let player = ctx.player;
        start_timer(
            ctx,
            "CHECK_CHAR_INSIDE_RADIUS_NPC",
            STORM_CHECK_MS,
            storm,
            player,
        );
    }
}

fn hide_procella(ctx: &mut QuestCtx, instance: i32) {
    let Some(procella) = ctx.instance_npc(instance, PROCELLA) else {
        return;
    };
    let hidden = ctx.is_invisible(procella);
    ctx.set_invisible(procella, !hidden);
    if !hidden {
        let (delay, player) = (guardian_round_delay(ctx), ctx.player);
        start_timer(ctx, "SPAWN_MINION", delay, procella, player);
    }
}

fn check_storm(ctx: &mut QuestCtx, instance: i32) {
    let (storm, player) = (ctx.npc, ctx.player);
    let near = ctx
        .instance_first_player(instance)
        .filter(|&plr| ctx.in_range_of_npc(plr, STORM_RANGE, true));
    if let Some(plr) = near {
        ctx.npc_abort_attack(storm);
        crate::game_loop::skills::cast::abort_cast(ctx.world, storm);
        if crate::game_loop::skills::cast::known_skill_level(ctx.world, plr, HURRICANE_BOLT)
            .is_some()
        {
            if ctx.buff_level(plr, HURRICANE_BOLT) == Some(1) {
                crate::game_loop::skills::cast::abort_cast(ctx.world, storm);
            } else {
                ctx.npc_cast(storm, plr, HURRICANE_BOLT, 1);
            }
        }
    }
    start_timer(
        ctx,
        "CHECK_CHAR_INSIDE_RADIUS_NPC",
        STORM_CHECK_MS,
        storm,
        player,
    );
}

pub struct ResidenceOfKingProcella;

impl QuestScript for ResidenceOfKingProcella {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ResidenceOfKingProcella"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DwellingOfSpiritsResidence"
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
    fn spawn_npcs(&self) -> &[i32] {
        &[PROCELLA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            PROCELLA,
            PROCELLA_GUARDIAN_1,
            PROCELLA_GUARDIAN_2,
            PROCELLA_GUARDIAN_3,
        ]
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let npc = ctx.npc;
        let delay = guardian_round_delay(ctx);
        start_timer(ctx, "SPAWN_MINION", delay, npc, 0);
        start_timer(ctx, "SPAWN_STORM", 5000, npc, 0);
        ctx.set_instance_param(instance, "stormCount", 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        match event {
            "SPAWN_MINION" => spawn_minion(ctx, instance),
            "SPAWN_STORM" => spawn_storm(ctx, instance),
            "HIDE_PROCELLA" => hide_procella(ctx, instance),
            "CHECK_CHAR_INSIDE_RADIUS_NPC" => check_storm(ctx, instance),
            _ => {}
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.npc_id == PROCELLA {
            for event in [
                "SPAWN_MINION",
                "SPAWN_STORM",
                "CHECK_CHAR_INSIDE_RADIUS_NPC",
            ] {
                ctx.cancel_timer(event, npc, player);
            }
            return;
        }
        // `getObject("minionN", Npc.class).isDead()` on all three; an unset
        // slot throws in Java.
        let guardians: Vec<i64> = GUARDIANS
            .iter()
            .map(|(key, _, _)| ctx.instance_param(instance, key))
            .collect();
        if guardians.contains(&0) {
            return;
        }
        if guardians.iter().all(|&oid| ctx.is_oid_dead(oid as i32))
            && let Some(procella) = ctx.instance_npc(instance, PROCELLA)
        {
            start_timer(ctx, "HIDE_PROCELLA", 1000, procella, 0);
        }
    }
}
