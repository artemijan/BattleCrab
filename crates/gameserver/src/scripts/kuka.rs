//! `ai/bosses/Kuka`: Escort Captain Kuka and Jisra in the Sel Mahum camp.
//!
//! - Kuka spawns at 50 minutes past every even hour, as a
//!   `DatabaseSpawnManager` spawn with that pattern, so a killed Kuka also
//!   returns at the next one. The despawn tasks remove a standing Kuka and a
//!   standing Jisra (on their own beats, see the quirks).
//! - Khamin (34173) sends players down the secret pathway from :30 to :50 of
//!   every even hour, while Kuka is up, or to a holder of Proof of Courage.
//!   Anyone else entering the camp (`kuka_no_restart`) is sent back out.
//! - Kuka's death: "$s1! Only you can challenge Jisra!", Proof of Courage
//!   (48185) for the killer, everyone in the camp without the proof sent
//!   out, and Jisra spawned and set on the killer. Jisra's body is removed
//!   at once.
//!
//! # Java quirks kept
//!
//! - **The despawn beats follow the boot time**: the patterns are every hour
//!   (Kuka at :00, Jisra at :30), but the tasks repeat every two hours from
//!   the first match after boot. Booted in an even hour, Kuka is removed ten
//!   minutes after he comes; booted in an odd hour, an hour and ten minutes.
//! - A Kuka or Jisra spawn the manager already holds is handed back, so
//!   killing Kuka while Jisra stands sets the old Jisra on the new killer.
//! - Proof of Courage is added as a bare buff on the killer only, not the
//!   skill's pledge-wide area.
//! - Any other event name is returned as the page to show, which is how the
//!   "Ask about the fight" button reaches `34173-1.html`.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::cron::SchedulingPattern;

const KHAMIN: i32 = 34173;
const JISRA: i32 = 25925;
const KUKA: i32 = 25926;
const PROOF_OF_COURAGE: i32 = 48185;

const KUKA_LOC: (i32, i32, i32, i32) = (-58974, 135294, -2392, 0);
const JISRA_LOC: (i32, i32, i32, i32) = (-60496, 137347, -2392, 0);
const TELEPORT_START_LOC: (i32, i32, i32) = (-57406, 136429, -2396);
const TELEPORT_OUT_LOC: (i32, i32, i32) = (-48363, 140230, -2947);
const ZONE: &str = "kuka_no_restart";

const ENTER_ZONE_PATTERN: &str = "30-50 */2 * * *";
const KUKA_RESPAWN_PATTERN: &str = "50 */2 * * *";
const KUKA_DESPAWN_PATTERN: &str = "0 */1 * * *";
const JISRA_DESPAWN_PATTERN: &str = "30 */1 * * *";
const TWO_HOURS_MS: u64 = 2 * 3_600_000;

const SPAWN_KUKA: &str = "SPAWN_KUKA";
const DESPAWN_KUKA: &str = "DESPAWN_KUKA";
const DESPAWN_JISRA: &str = "DESPAWN_JISRA";
const RESPAWN_KUKA: &str = "RESPAWN_KUKA";

/// `S1_ONLY_YOU_CAN_CHALLENGE_JISRA`.
const ONLY_YOU_CAN_CHALLENGE_JISRA: i32 = 1804070;

/// `DatabaseSpawnManager`'s spawns of the two: the NPC each holds, dead or
/// alive, while the spawn is defined.
#[derive(Debug, Default)]
pub struct KukaState {
    pub kuka: Option<i32>,
    pub jisra: Option<i32>,
}

fn pattern(p: &str) -> SchedulingPattern {
    SchedulingPattern::parse(p).expect("a valid pattern")
}

fn delay_to_next(ctx: &QuestCtx, p: &str) -> u64 {
    pattern(p)
        .delay_from(ctx.world.now_millis())
        .unwrap_or(0)
        .max(0) as u64
}

fn slot<'a>(ctx: &'a mut QuestCtx<'_>, boss: i32) -> &'a mut Option<i32> {
    if boss == KUKA {
        &mut ctx.world.kuka.kuka
    } else {
        &mut ctx.world.kuka.jisra
    }
}

/// `onSpawn(id, loc, pattern)`: `addNewSpawn`, which hands back a spawn
/// already held.
fn spawn(ctx: &mut QuestCtx, boss: i32, loc: (i32, i32, i32, i32)) -> Option<i32> {
    if let Some(held) = *slot(ctx, boss) {
        return Some(held);
    }
    let oid = ctx.add_spawn(boss, loc, false, 0, 0)?;
    *slot(ctx, boss) = Some(oid);
    Some(oid)
}

/// `onDespawn(id)`: a standing boss's spawn is deleted with it.
fn despawn(ctx: &mut QuestCtx, boss: i32) {
    for oid in ctx.world.npcs_with_id(boss).to_vec() {
        if !ctx.is_oid_dead(oid) {
            *slot(ctx, boss) = None;
            if boss == KUKA {
                ctx.cancel_quest_timers(RESPAWN_KUKA);
            }
            ctx.delete_npc_of(oid);
        }
    }
}

/// `isAlive(KUKA)`: the manager's Kuka is up.
fn kuka_alive(ctx: &QuestCtx) -> bool {
    ctx.world.kuka.kuka.is_some_and(|oid| !ctx.is_oid_dead(oid))
}

fn has_proof(ctx: &QuestCtx, player: i32) -> bool {
    ctx.buff_level(player, PROOF_OF_COURAGE).is_some()
}

/// `canMoveToZone`.
fn can_move_to_zone(ctx: &QuestCtx, player: i32) -> bool {
    pattern(ENTER_ZONE_PATTERN).matches(ctx.world.now_millis())
        || kuka_alive(ctx)
        || has_proof(ctx, player)
}

fn teleport(ctx: &mut QuestCtx, player: i32, (x, y, z): (i32, i32, i32)) {
    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
}

/// `ai/bosses/Kuka/Kuka`.
pub struct Kuka;

impl QuestScript for Kuka {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Kuka"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Kuka"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KHAMIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KUKA, JISRA]
    }
    fn enter_zone_names(&self) -> &[&'static str] {
        &[ZONE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_load(&self, ctx: &mut QuestCtx) {
        let spawn_in = delay_to_next(ctx, KUKA_RESPAWN_PATTERN);
        let kuka_out = delay_to_next(ctx, KUKA_DESPAWN_PATTERN);
        let jisra_out = delay_to_next(ctx, JISRA_DESPAWN_PATTERN);
        ctx.add_timer(SPAWN_KUKA, spawn_in, 0, 0);
        ctx.add_timer(DESPAWN_KUKA, kuka_out, 0, 0);
        ctx.add_timer(DESPAWN_JISRA, jisra_out, 0, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            SPAWN_KUKA => {
                ctx.add_timer(SPAWN_KUKA, TWO_HOURS_MS, 0, 0);
                spawn(ctx, KUKA, KUKA_LOC);
            }
            DESPAWN_KUKA => {
                ctx.add_timer(DESPAWN_KUKA, TWO_HOURS_MS, 0, 0);
                despawn(ctx, KUKA);
            }
            DESPAWN_JISRA => {
                ctx.add_timer(DESPAWN_JISRA, TWO_HOURS_MS, 0, 0);
                despawn(ctx, JISRA);
            }
            // `DatabaseSpawnManager.scheduleSpawn`.
            RESPAWN_KUKA => {
                if let Some(oid) = ctx.add_spawn(KUKA, KUKA_LOC, false, 0, 0) {
                    ctx.world.kuka.kuka = Some(oid);
                }
            }
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "teleport" {
            let player = ctx.player;
            if can_move_to_zone(ctx, player) {
                teleport(ctx, player, TELEPORT_START_LOC);
                return None;
            }
            return Some("34173-2.html".to_string());
        }
        Some(event.to_string())
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, killer) = (ctx.npc, ctx.player);
        if ctx.npc_id == KUKA {
            let name =
                crate::game_loop::helpers::player_name(ctx.world, killer).unwrap_or_default();
            let banner = crate::network::server_packets::ex_show_screen_message_npc_string_effect(
                ONLY_YOU_CAN_CHALLENGE_JISRA,
                2,
                5000,
                true,
                &[&name],
            );
            crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &banner);
            ctx.apply_skill_effects(PROOF_OF_COURAGE, 1, npc, killer);
            for player in crate::game_loop::space::zones::players_in_zone_named(ctx.world, ZONE) {
                if !has_proof(ctx, player) {
                    teleport(ctx, player, TELEPORT_OUT_LOC);
                }
            }
            if let Some(jisra) = spawn(ctx, JISRA, JISRA_LOC) {
                ctx.seed_npc_attack(jisra, killer);
            }
            // `updateStatus(npc, true)`: the spawn's pattern brings him back.
            if ctx.world.kuka.kuka == Some(npc) {
                let delay = delay_to_next(ctx, KUKA_RESPAWN_PATTERN);
                ctx.add_timer(RESPAWN_KUKA, delay, 0, 0);
            }
        } else if let Some(jisra) = ctx.world.kuka.jisra.take() {
            ctx.delete_npc_of(jisra);
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        let player = ctx.player;
        if player != 0 && !can_move_to_zone(ctx, player) {
            teleport(ctx, player, TELEPORT_OUT_LOC);
            if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
                crate::game_loop::helpers::send_message(
                    ctx.world,
                    client,
                    "Nobody can go through the secret pathway now.",
                );
            }
        }
    }
}
