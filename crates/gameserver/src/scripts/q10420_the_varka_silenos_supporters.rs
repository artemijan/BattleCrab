//! The Varka Silenos Supporters (10420) — port of
//! `dist/game/data/scripts/quests/Q10420_TheVarkaSilenosSupporters/`: after
//! 10419, Hansen has a non-Ertheia fighter kill a hundred each of Embryo's
//! backup shooters and wizards at the Varka Silenos Barracks. Each Varka
//! killed calls one up to avenge it, a wizard for the casters and a shooter
//! for the rest, until that hundred is done. F176: the start button checks
//! nothing; the port checks race, class group and level.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10420_TheVarkaSilenosSupporters";

const HANSEN: i32 = 33853;
const EMBRYO_SHOOTER: i32 = 27514;
const EMBRYO_WIZARD: i32 = 27515;
/// The casters: each calls up a backup wizard.
const WIZARD_MONSTERS: [i32; 3] = [
    21355, // Varka Silenos Shaman
    21357, // Varka Silenos Priest
    EMBRYO_WIZARD,
];
/// Every kill the quest counts: the rest call up a backup shooter.
const KILL_NPCS: [i32; 11] = [
    21350, // Varka Silenos Recruit
    21351, // Varka Silenos Footman
    21353, // Varka Silenos Scout
    21354, // Varka Silenos Hunter
    21356, // Grazing Nepenthes
    21358, // Varka Silenos Warrior
    21369, // Varka's Commander
    EMBRYO_SHOOTER,
    21355, // Varka Silenos Shaman
    21357, // Varka Silenos Priest
    EMBRYO_WIZARD,
];
const MIN_LEVEL: i32 = 76;
const ERTHEIA: i32 = 6;
const NEEDED: i32 = 100;
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1802372;

fn counter(embryo: i32) -> String {
    format!("KillCount_{embryo}")
}

pub struct Q10420TheVarkaSilenosSupporters;

impl QuestScript for Q10420TheVarkaSilenosSupporters {
    fn id(&self) -> i32 {
        10420
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10420_TheVarkaSilenosSupporters"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33853-09.html".to_string());
        }
        let refused = !ctx.is_in_category("FIGHTER_GROUP") || ctx.player_level() < MIN_LEVEL;
        refused.then(|| "33853-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33853-02.htm" | "33853-03.htm" => {}
            "33853-04.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "33853-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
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
            "33853-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33853-05.html"
            } else {
                "33853-06.html"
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
