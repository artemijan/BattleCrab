//! Port of `instances/TrainingZone/TrainingZone.java` — the Essence Training
//! Zone (template 228): Toka's and Eri's buffs, Grown's choice of hunting
//! ground, Tind's teleports, the boss 50 minutes after the instance opens,
//! and the training buff and timer on entering and leaving.
//!
//! The window's `ENTER` reaches the instance through the `TimedHunting`
//! script, so this one's own `ENTER` event is never raised.
//!
//! Java quirks kept:
//! - `choose_zone` despawns `Mobs_1` to `Mobs_20` only, so a `Mobs_21` pick
//!   stays up when another ground is chosen.
//! - `onInstanceLeave` is registered twice and runs twice.
//! - `onInstanceDestroy` cancels a `SPAWN_BOSS` timer with no player, which
//!   is never the one `onInstanceCreated` started, so it cancels nothing. The
//!   boss timer outlives the instance and then finds the player outside.
//! - `teleport_to_farm_zone` and `SPAWN_BOSS` read the chosen ground without
//!   a default: with none chosen, Java throws and nothing happens.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const TOKA: i32 = 34305;
const ERI: i32 = 34306;
const ARBANA: i32 = 34309;
const GROWN: i32 = 34307;
const TIND: i32 = 34308;
const NPCS: &[i32] = &[TOKA, ERI, GROWN, TIND, ARBANA];

const START_LOCATION: (i32, i32, i32) = (-49375, 17352, -3016);
const FARM_COMMON_LOCATION: (i32, i32, i32) = (-56318, 13566, -3336);
const FARM_TOI_LOCATION: (i32, i32, i32) = (-52432, 5415, -240);
const FARM_CRUMA_LOCATION: (i32, i32, i32) = (-43474, 9254, 1136);

const TEMPLATE_ID: i32 = 228;
const HUNTING_ZONE_ID: i32 = 108;
/// "50 mins".
const BOSS_SPAWN_DELAY_MS: u64 = 5 * 600_000;
const SELECTED_ZONE_VAR: &str = "EndTime";

/// Kept by `removeBuffs` along with the stay-after-death skills.
const NO_DELETE_BUFFS: [i32; 5] = [48200, 48233, 48235, 48236, 48483];

/// Sayha Sustentation.
const TRAINING_TIME_BUFF: i32 = 48489;
/// `BUFFS[1..=21]`: 1–12 Toka's attack buffs, 13–21 Eri's defence buffs.
const fn buff(index: i32) -> i32 {
    48489 + index
}

/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;
const NPC_SHOUT: i32 = 23;

/// `BOSS_SPAWN_ANNOUNCEMENT[1..=21]`.
const BOSS_SPAWN_ANNOUNCEMENT: [i32; 21] = [
    1804458, // Tanta Lizardman Chief Boojudu appears
    1804459, // Sel Mahum Chieftain Petron appears
    1804460, // Mighty Turek Orc Warrior Kerion appears
    1804461, // Mighty Turek Orc Warrior Furious Tukhak appears
    1804511, 1804511, 1804511, 1804511, // Insolence's Horror Rilva appears
    1804512, 1804512, // Insolence's Abyss Ryun appears
    1804513, 1804513, 1804513, 1804513, 1804513, 1804513, // Insolence's Guardian Chel appears
    1805106, // Cruma Guardian Susceptor Prime has appeared.
    1805105, // Cruma Manager Susceptor Primo has appeared.
    1805107, // Mutated Watchman Lakarta has appeared.
    1805108, // Evolution Manager Bykant has appeared.
    1805109, // Ancient Giant Queen Hacepsute has appeared.
];

pub struct TrainingZone;

/// `getParameters().getInt(SELECTED_ZONE_VAR)`, `None` where Java throws.
fn selected_zone(ctx: &QuestCtx, instance_id: i32) -> Option<i64> {
    ctx.world
        .instances
        .get(instance_id)?
        .vars
        .get(SELECTED_ZONE_VAR)
        .copied()
}

/// The `[i]` of an `event i` bypass.
fn index_arg(event: &str) -> Option<i32> {
    event.split(' ').nth(1)?.parse().ok()
}

/// `ExSendUIEvent(player, hide, false, remaining seconds, 0, TIME_LEFT)`.
fn send_timer(ctx: &mut QuestCtx, instance_id: i32, hide: bool) {
    let secs =
        (crate::game_loop::space::instances::remaining_ms(ctx.world, instance_id) / 1000) as i32;
    ctx.send_ui_event(hide, false, secs, 0, TIME_LEFT);
}

/// `removeBuffs`: every active effect but the stay-after-death skills and
/// [`NO_DELETE_BUFFS`].
fn remove_buffs(ctx: &mut QuestCtx) {
    let player = ctx.player;
    crate::game_loop::skills::effects::expire_buffs_where(ctx.world, player, |world, b| {
        !b.passive
            && !NO_DELETE_BUFFS.contains(&b.skill_id)
            && !world
                .data
                .skill_data
                .get(b.skill_id, b.skill_level)
                .is_some_and(|s| s.stay_after_death)
    });
}

impl QuestScript for TrainingZone {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TrainingZone"
    }
    fn html_dir(&self) -> &'static str {
        "instances/TrainingZone"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        NPCS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        NPCS
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[GROWN]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event.starts_with("npc_talk") && ctx.npc_instance() != 0 {
            ctx.npc_say_text_typed(NPC_SHOUT, "I can summon mobs for the training!");
            let npc = ctx.npc;
            ctx.add_timer(event, 11_000, npc, 0);
        }
        if ctx.npc == 0 {
            if event == "SPAWN_BOSS" {
                spawn_boss(ctx);
            }
            return None;
        }
        let instance_id = ctx.npc_instance();
        match ctx.npc_id {
            TOKA | ERI if event == format!("{}-1.html", ctx.npc_id) => {
                return Some(event.to_string());
            }
            TOKA | ERI if event.starts_with("get_buff") => {
                let range = if ctx.npc_id == TOKA { 1..=12 } else { 13..=21 };
                let index = index_arg(event)?;
                if range.contains(&index) {
                    let (npc, player) = (ctx.npc, ctx.player);
                    ctx.apply_skill_effects(buff(index), 1, npc, player);
                }
            }
            GROWN
                if event == "34307-tower_of_insolence.html" || event == "34307-giant_cave.html" =>
            {
                return Some(event.to_string());
            }
            GROWN if event.starts_with("choose_zone") => {
                let index = index_arg(event)?;
                if !(1..=21).contains(&index) {
                    return None;
                }
                ctx.set_instance_param(instance_id, SELECTED_ZONE_VAR, i64::from(index));
                for i in 1..21 {
                    ctx.despawn_instance_group(instance_id, &format!("Mobs_{i}"));
                }
                ctx.spawn_instance_group(instance_id, &format!("Mobs_{index}"));
                return Some("34307-1.html".to_string());
            }
            TIND if event == "teleport_to_farm_zone" => {
                let index = selected_zone(ctx, instance_id)?;
                if index < 0 {
                    return None;
                }
                let (x, y, z) = match index {
                    5..=16 => FARM_TOI_LOCATION,
                    17..=21 => FARM_CRUMA_LOCATION,
                    _ => FARM_COMMON_LOCATION,
                };
                ctx.teleport_to(x, y, z);
            }
            TIND if event == "teleport_to_start_zone" => {
                let (x, y, z) = START_LOCATION;
                ctx.teleport_to(x, y, z);
            }
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let _ = self.on_event(ctx, event);
    }

    fn on_instance_created(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        // `startQuestTimer` refuses a second live timer of the same key.
        let player = ctx.player;
        if !ctx.has_timer("SPAWN_BOSS", 0, player) {
            ctx.add_timer("SPAWN_BOSS", BOSS_SPAWN_DELAY_MS, 0, player);
        }
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32) {
        let player = ctx.player;
        ctx.apply_skill_effects(TRAINING_TIME_BUFF, 1, player, player);
        send_timer(ctx, instance_id, false);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, instance_id: i32) {
        for _ in 0..2 {
            send_timer(ctx, instance_id, true);
            remove_buffs(ctx);
            ctx.send_timed_hunting_zone_exit(HUNTING_ZONE_ID);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if creature != ctx.player || creature == 0 {
            return;
        }
        let instance_id = ctx.player_instance();
        let Some(grown) = ctx.instance_npc(instance_id, GROWN) else {
            return;
        };
        if !ctx.has_timer("npc_talk", grown, 0) {
            ctx.add_timer("npc_talk", 2000, grown, 0);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == TIND {
            let instance_id = ctx.npc_instance();
            if selected_zone(ctx, instance_id).unwrap_or(-1) < 0 {
                return Some("34308-no_zone.html".to_string());
            }
            let near_start = crate::game_loop::space::position::pos_of(ctx.world, ctx.npc)
                .is_some_and(|(x, y, z)| {
                    let (sx, sy, sz) = START_LOCATION;
                    let (dx, dy, dz) = (f64::from(x - sx), f64::from(y - sy), f64::from(z - sz));
                    (dx * dx + dy * dy + dz * dz).sqrt() < 500.0
                });
            return Some(
                if near_start {
                    "34308-outside.html"
                } else {
                    "34308-inside.html"
                }
                .to_string(),
            );
        }
        Some(format!("{}.html", ctx.npc_id))
    }
}

/// `onEvent("SPAWN_BOSS", null, player)`: the chosen ground's raid, without
/// respawn, announced to the instance.
fn spawn_boss(ctx: &mut QuestCtx) {
    if ctx.player == 0 || ctx.client_id == 0 {
        return;
    }
    let instance_id = ctx.player_instance();
    if instance_id == 0 {
        return;
    }
    let Some(index) = selected_zone(ctx, instance_id) else {
        return;
    };
    if !(1..=21).contains(&index) {
        return;
    }
    for npc in ctx.spawn_instance_group(instance_id, &format!("Raid_{index}")) {
        crate::game_loop::space::instances::stop_respawn(ctx.world, npc);
    }
    ctx.instance_screen_message_npc_string(
        instance_id,
        BOSS_SPAWN_ANNOUNCEMENT[index as usize - 1],
        2,
        10000,
        true,
    );
}
