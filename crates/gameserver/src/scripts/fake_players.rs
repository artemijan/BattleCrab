//! `custom/FakePlayers`: the fake players' PvP flag timer
//! (`PvpFlaggingStopTask`) and the town walkers' Adventurer buffs
//! (`RecieveAdventurerBuffs`). Both only ever see a fake player, which exists
//! only with `EnableFakePlayers` on (False on this dist).

use crate::game_loop::helpers;
use crate::game_loop::npc::fake_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `PvpFlaggingStopTask`'s script name, which the engine notifies
/// (`ScriptManager.getScript("PvpFlaggingStopTask")`).
pub(crate) const PVP_FLAGGING_STOP_TASK: &str = "PvpFlaggingStopTask";

/// `PvpFlaggingStopTask` ("TODO: Move it to Creature"): a fake player that
/// struck a playable stays flagged (script value 1) while its target is a
/// playable or a fake player, checked every 5 s; `PvPVsNormalTime` − 20 s
/// after the last such check it blinks (2) and 20 s later it is clean (0),
/// each change shown with a fresh `FakePlayerInfo`.
pub struct PvpFlaggingStopTask;

impl QuestScript for PvpFlaggingStopTask {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        PVP_FLAGGING_STOP_TASK
    }

    fn html_dir(&self) -> &'static str {
        "custom/FakePlayers"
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

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let _ = self.on_event(ctx, name);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        if npc == 0 {
            return None;
        }
        if helpers::is_dead(ctx.world, npc) {
            ctx.cancel_quest_timer_on("FLAG_CHECK", npc);
            ctx.cancel_quest_timer_on("FINISH_FLAG", npc);
            ctx.cancel_quest_timer_on("REMOVE_FLAG", npc);
            return None;
        }
        match event {
            "FLAG_CHECK" => {
                let target = fake_player::npc_target(ctx.world, npc);
                if target.is_some_and(|t| {
                    helpers::is_playable(ctx.world, t) || fake_player::is_fake(ctx.world, t)
                }) {
                    ctx.set_npc_script_value_of(npc, 1);
                    ctx.cancel_quest_timer_on("FINISH_FLAG", npc);
                    ctx.cancel_quest_timer_on("REMOVE_FLAG", npc);
                    let normal = i64::from(ctx.world.cfg.pvp.pvp_normal_time_ms) - 20_000;
                    ctx.start_quest_timer_full("FINISH_FLAG", normal.max(0) as u64, npc, 0, false);
                    ctx.start_quest_timer_full("FLAG_CHECK", 5000, npc, 0, false);
                }
            }
            "FINISH_FLAG" if ctx.npc_script_value_of(npc) == 1 => {
                ctx.set_npc_script_value_of(npc, 2);
                ctx.npc_broadcast_info(npc);
                ctx.start_quest_timer_full("REMOVE_FLAG", 20_000, npc, 0, false);
            }
            "REMOVE_FLAG" if ctx.npc_script_value_of(npc) == 2 => {
                ctx.set_npc_script_value_of(npc, 0);
                ctx.npc_broadcast_info(npc);
            }
            _ => {}
        }
        None
    }
}

/// `RecieveAdventurerBuffs`: the guides it looks for.
const ADVENTURERS_GUIDE: [i32; 2] = [32327, 33950];
/// `FAKE_PLAYER_IDS`, registered for `onSpawn` only with the system on.
const FAKE_PLAYER_IDS: [i32; 1] = [80000];
/// Warrior's / Wizard's Harmony (Adventurer).
const WARRIOR: (i32, i32) = (15649, 1);
const WIZARD: (i32, i32) = (15650, 1);
/// The melodies and sonatas every walker gets.
const GROUP_BUFFS: [(i32, i32); 7] = [
    (15642, 1),
    (15643, 1),
    (15644, 1),
    (15645, 1),
    (15651, 1),
    (15652, 1),
    (15653, 1),
];

/// `RecieveAdventurerBuffs`: a town fake player standing still within 100 of
/// an Adventurers' Guide is buffed by it — the group melodies and sonatas,
/// then Wizard's Harmony for a mage class or Warrior's for any other — a
/// second after it spawns and every 30 s after.
pub struct RecieveAdventurerBuffs;

impl QuestScript for RecieveAdventurerBuffs {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "RecieveAdventurerBuffs"
    }

    fn html_dir(&self) -> &'static str {
        "custom/FakePlayers"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &FAKE_PLAYER_IDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        // `if (FAKE_PLAYERS_ENABLED) addSpawnId(FAKE_PLAYER_IDS)`.
        if !ctx.world.cfg.custom_misc.fake_players_enabled {
            return;
        }
        ctx.start_quest_timer_full("AUTOBUFF", 1000, ctx.npc, 0, false);
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let _ = self.on_event(ctx, name);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        if !event.starts_with("AUTOBUFF") || npc == 0 || helpers::is_dead(ctx.world, npc) {
            return None;
        }
        if !crate::game_loop::space::position::is_moving(ctx.world, npc) {
            let guide = ctx.visible_npcs(npc, Some(100)).into_iter().find(|&n| {
                crate::game_loop::npc::npc_id_of(ctx.world, n)
                    .is_some_and(|id| ADVENTURERS_GUIDE.contains(&id))
            });
            if let Some(guide) = guide {
                let mage = fake_player::info(ctx.world, npc)
                    .is_some_and(|f| crate::model::class_names::is_mage(f.class_id));
                let harmony = if mage { WIZARD } else { WARRIOR };
                for (id, level) in GROUP_BUFFS.into_iter().chain([harmony]) {
                    if let Some(skill) = crate::game_loop::skills::skill_by_id(ctx.world, id, level)
                    {
                        crate::game_loop::skills::cast::trigger_cast(ctx.world, guide, npc, skill);
                    }
                }
            }
        }
        ctx.start_quest_timer_full("AUTOBUFF", 30_000, npc, 0, false);
        None
    }
}
