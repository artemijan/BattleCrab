//! The Ketra Orc Supporters (10425) — port of
//! `dist/game/data/scripts/quests/Q10425_TheKetraOrcSupporters/`: after
//! 10424, Lugonnes has a non-Ertheia wizard of 76–80 kill a hundred each of
//! Embryo's backup shooters and wizards at the Ketra Orc Outpost. Each Ketra
//! orc killed calls one up to avenge it, a wizard for the casters and a
//! shooter for the rest, until that hundred is done. F176: the start button
//! checks nothing; the port checks race, class group and level.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10425_TheKetraOrcSupporters";

const LUGONNES: i32 = 33852;
const EMBRYO_SHOOTER: i32 = 27511;
const EMBRYO_WIZARD: i32 = 27512;
/// The casters: each calls up a backup wizard.
const WIZARD_MONSTERS: [i32; 4] = [
    21334, // Ketra Orc Medium
    21338, // Ketra Orc Seer
    21342, // Ketra Orc Grand Priest
    EMBRYO_WIZARD,
];
/// Every kill the quest counts: the rest call up a backup shooter.
const KILL_NPCS: [i32; 12] = [
    21327, // Ketra Orc Raider
    21331, // Ketra Orc Warrior
    21332, // Ketra Orc Lieutenant
    21335, // Ketra Orc Elite Soldier
    21336, // Ketra Orc White Captain
    21339, // Ketra Orc Officer
    21340, // Ketra Orc Battalion Commander
    EMBRYO_SHOOTER,
    21334, // Ketra Orc Medium
    21338, // Ketra Orc Seer
    21342, // Ketra Orc Grand Priest
    EMBRYO_WIZARD,
];
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;
const NEEDED: i32 = 100;
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1802372;

fn counter(embryo: i32) -> String {
    format!("KillCount_{embryo}")
}

pub struct Q10425TheKetraOrcSupporters;

impl QuestScript for Q10425TheKetraOrcSupporters {
    fn id(&self) -> i32 {
        10425
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10425_TheKetraOrcSupporters"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33852-09.html".to_string());
        }
        let refused = !ctx.is_in_category("WIZARD_GROUP")
            || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some();
        refused.then(|| "33852-08.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33852-02.htm" | "33852-03.htm" => {}
            "33852-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33852-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_none() {
                    ctx.add_exp_and_sp(492760460, 5519);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33852-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33852-05.html"
            } else {
                "33852-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let npc_id = ctx.npc_id;
        if npc_id == EMBRYO_SHOOTER || npc_id == EMBRYO_WIZARD {
            let key = counter(npc_id);
            let killed = ctx.get_int(&key);
            if killed < NEEDED {
                ctx.set_var(&key, (killed + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.get_int(&counter(EMBRYO_SHOOTER)) >= NEEDED
                && ctx.get_int(&counter(EMBRYO_WIZARD)) >= NEEDED
            {
                ctx.set_cond(2, true);
            }
            return;
        }
        let embryo = if WIZARD_MONSTERS.contains(&npc_id) {
            EMBRYO_WIZARD
        } else {
            EMBRYO_SHOOTER
        };
        if ctx.get_int(&counter(embryo)) >= NEEDED {
            return;
        }
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let player = ctx.player;
        if let Some(spawned) = ctx.add_spawn(embryo, at, false, 60_000, 0) {
            ctx.npc_attack_player_desire(spawned, player);
            ctx.npc_say_of(spawned, YOU_DARE_INTERFERE_WITH_EMBRYO);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        [EMBRYO_SHOOTER, EMBRYO_WIZARD]
            .iter()
            .map(|&e| (e, false, ctx.get_int(&counter(e))))
            .collect()
    }
}
