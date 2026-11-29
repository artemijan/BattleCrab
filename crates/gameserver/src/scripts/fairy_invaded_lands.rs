//! `ai/areas/FairyInvadedLands/FairyInvadedLands`: kills in the Fairy
//! Invaded Lands count up a server-wide tally. From 500 on, each kill tries
//! to bring out Lycaria and Lyansus, the area's guardians, which come only
//! during one of three random hours of the day. Each stays an hour, then the
//! hours are drawn again.
//!
//! Java keeps the tally, the two "spawned" flags and the hours in statics;
//! here they live on `World::fairy_invaded_lands`. Java's quest timers on no
//! NPC and no player are script timers on neither, with `startQuestTimer`'s
//! "skip if one with this name is pending".
//!
//! Java quirks kept:
//! - The guardians' own kills count too, and every kill tells the killer
//!   "Killer count: N /500".
//! - The tally resets only when a guardian comes or goes, so past 500 every
//!   kill outside the hours arms another try.
//! - Killing a guardian asks for its despawn in a second, but the hour-long
//!   despawn of the same name is still pending, so the ask is dropped and the
//!   tally is not reset until the hour ends. The kill banner still goes out.
//! - The hour is the server clock's (UTC here).

use crate::game_loop::quests::{QuestCtx, QuestScript};

const LYCARIA: i32 = 22800;
const LYANSUS: i32 = 22802;
const MONSTERS: [i32; 14] = [
    22789, 22790, 22791, 22792, 22793, 22794, 22795, 22796, 22797, 22798, 22799, 22801, LYCARIA,
    LYANSUS,
];
const LYCARIA_SPAWN: &str = "Lycaria";
const LYANSUS_SPAWN: &str = "Lyansus";
const KILLS_NEEDED: i32 = 500;
const HOUR_MS: u64 = 3_600_000;

/// `NpcStringId.THE_FAIRY_MAGIC_HAS_ATTRACTED_LYCARIA`.
const ATTRACTED_LYCARIA: i32 = 1_805_220;
/// `NpcStringId.THE_FAIRY_MAGIC_HAS_ATTRACTED_LYANSUS`.
const ATTRACTED_LYANSUS: i32 = 1_805_221;
/// `NpcStringId.S1_DEFEATS_GUARDIAN_OF_THE_INVADED_LANDS`.
const DEFEATS_GUARDIAN: i32 = 1_805_222;

/// The script's statics.
#[derive(Default)]
pub struct FairyInvadedLandsState {
    /// `KILL_COUNTER`.
    pub kill_counter: i32,
    pub lycaria_spawned: bool,
    pub lyansus_spawned: bool,
    /// `_spawnHours`.
    pub spawn_hours: [i32; 3],
}

pub struct FairyInvadedLands;

/// `generateSpawnHours`.
fn generate_spawn_hours(ctx: &mut QuestCtx) {
    let hours = [ctx.world.roll(24), ctx.world.roll(24), ctx.world.roll(24)];
    tracing::info!(
        "Fairy Invaded Lands: Randomly spawns at {}:**, {}:** and {}:**",
        hours[0],
        hours[1],
        hours[2]
    );
    ctx.world.fairy_invaded_lands.spawn_hours = hours;
}

/// `shouldSpawnNow`.
fn should_spawn_now(ctx: &QuestCtx) -> bool {
    let hour = (ctx.world.now_millis().rem_euclid(86_400_000) / 3_600_000) as i32;
    ctx.world.fairy_invaded_lands.spawn_hours.contains(&hour)
}

/// `startQuestTimer(name, time, null, null)`.
fn start_timer(ctx: &mut QuestCtx, name: &str, delay_ms: u64) {
    if !ctx.has_timer(name, 0, 0) {
        ctx.add_timer(name, delay_ms, 0, 0);
    }
}

/// `World.broadcastToAllOnlinePlayers(new ExShowScreenMessage(npcString, 2,
/// 10000, true, params))`.
fn banner_to_all(ctx: &mut QuestCtx, npc_string: i32, params: &[&str]) {
    let pkt = crate::network::server_packets::ex_show_screen_message_npc_string_effect(
        npc_string, 2, 10_000, true, params,
    );
    ctx.world.broadcast_to_all_online(&pkt);
}

impl QuestScript for FairyInvadedLands {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FairyInvadedLands"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/FairyInvadedLands"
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
        &MONSTERS
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        generate_spawn_hours(ctx);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            "announce_lycaria" => banner_to_all(ctx, ATTRACTED_LYCARIA, &[]),
            "announce_lyansus" => banner_to_all(ctx, ATTRACTED_LYANSUS, &[]),
            "spawn" => {
                if !should_spawn_now(ctx) {
                    return;
                }
                if !ctx.world.fairy_invaded_lands.lycaria_spawned {
                    ctx.world.fairy_invaded_lands.lycaria_spawned = true;
                    ctx.world.fairy_invaded_lands.kill_counter = 0;
                    tracing::info!("Fairy Invaded Lands: Spawns Lycaria.");
                    crate::game_loop::npc::spawn_scripts::spawn_template_named(
                        ctx.world,
                        LYCARIA_SPAWN,
                    );
                    start_timer(ctx, "announce_lycaria", 1000);
                    start_timer(ctx, "despawn_lycaria", HOUR_MS);
                    start_timer(ctx, "lycaria_despawned", HOUR_MS + 1);
                }
                if !ctx.world.fairy_invaded_lands.lyansus_spawned {
                    ctx.world.fairy_invaded_lands.lyansus_spawned = true;
                    tracing::info!("Fairy Invaded Lands: Spawns Lyansus.");
                    start_timer(ctx, "announce_lyansus", 15_000);
                    crate::game_loop::npc::spawn_scripts::spawn_template_named(
                        ctx.world,
                        LYANSUS_SPAWN,
                    );
                    start_timer(ctx, "despawn_lyansus", HOUR_MS);
                    start_timer(ctx, "lyansus_despawned", HOUR_MS + 1);
                }
            }
            "despawn_lycaria" => {
                ctx.world.fairy_invaded_lands.kill_counter = 0;
                crate::game_loop::npc::spawn_scripts::despawn_template_named(
                    ctx.world,
                    LYCARIA_SPAWN,
                );
            }
            "despawn_lyansus" => {
                ctx.world.fairy_invaded_lands.kill_counter = 0;
                crate::game_loop::npc::spawn_scripts::despawn_template_named(
                    ctx.world,
                    LYANSUS_SPAWN,
                );
            }
            "lycaria_despawned" => {
                ctx.world.fairy_invaded_lands.lycaria_spawned = false;
                generate_spawn_hours(ctx);
            }
            "lyansus_despawned" => {
                ctx.world.fairy_invaded_lands.lyansus_spawned = false;
                generate_spawn_hours(ctx);
            }
            _ => {}
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.world.fairy_invaded_lands.kill_counter += 1;
        let count = ctx.world.fairy_invaded_lands.kill_counter;
        crate::game_loop::helpers::send_message(
            ctx.world,
            ctx.client_id,
            &format!("Killer count: {count} /{KILLS_NEEDED}"),
        );
        if count >= KILLS_NEEDED {
            start_timer(ctx, "spawn", 1000);
        }
        let despawn = match ctx.npc_id {
            LYCARIA => "despawn_lycaria",
            LYANSUS => "despawn_lyansus",
            _ => return,
        };
        let name = ctx.player_name();
        banner_to_all(ctx, DEFEATS_GUARDIAN, &[&name]);
        start_timer(ctx, despawn, 1000);
    }
}
