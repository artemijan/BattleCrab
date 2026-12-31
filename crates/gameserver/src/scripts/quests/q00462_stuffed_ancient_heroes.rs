use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, DoneToday, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10317_orbis_witch::QUEST_NAME as ORBIS_WITCH;
use network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q00462_StuffedAncientHeroes";

const LYDIA: i32 = 32892;
const ANCIENT_HEROES: i32 = 33347;
const CHAMPIONS: [i32; 10] = [
    25760, 25761, 25762, 25763, 25764, 25766, 25767, 25768, 25769, 25770,
];
const CERTIFICATE_OF_HERO: i32 = 30386;
const MIN_LEVEL: i32 = 95;
const KILL_COUNT: &str = "KillCount";

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32892-00.htm"),
    (Finished(ORBIS_WITCH), "32892-00.htm"),
];

const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "32892-00a.html"),
    (ANY, Created, "32892-01.htm"),
    (ANY, At(1), "32892-06.html"),
    (ANY, Started, "32892-07.html"),
    // Keeps the quest on the list after the daily reset.
    (ANY, Completed, "32892-07.html"),
];

pub struct Q00462StuffedAncientHeroes;

impl QuestScript for Q00462StuffedAncientHeroes {
    fn id(&self) -> i32 {
        462
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00462_StuffedAncientHeroes"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LYDIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &CHAMPIONS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32892-02.htm" | "32892-03.htm" | "32892-04.htm" => {}
            "32892-09.html" if ctx.cond() > 1 => {}
            "32892-05.htm" => {
                ctx.accept_quest()?;
            }
            "32892-08.html" if ctx.cond() > 1 => {
                let certificates = if ctx.is_cond(2) {
                    2
                } else {
                    ctx.get_int(KILL_COUNT)
                };
                ctx.give_items(CERTIFICATE_OF_HERO, certificates.into());
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_started() {
            return;
        }
        let kills = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, kills.to_string());
        // The first kill plays the step sound, kills 2 to 10 are silent, later
        // ones play the item sound.
        match kills {
            1 => ctx.set_cond(2, true),
            2..=10 => ctx.set_cond(3, false),
            _ => ctx.play_sound(quest_sounds::ITEMGET),
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let kills = ctx.get_int(KILL_COUNT);
        if !ctx.is_started() || kills == 0 {
            return Vec::new();
        }
        vec![(ANCIENT_HEROES, false, kills)]
    }
}
