//! Train Like The Real Thing (10541) — port of
//! `dist/game/data/scripts/quests/Q10541_TrainLikeTheRealThing/`.
//!
//! Shannon has the player beat four Training Dummies, then sends them to the
//! Adventurers' Guide, whose buffs go with a second round of four.
//!
//! F75: Java's `buff` event checks no step, so a player who has finished the
//! quest or never reached the guide gets the guide's buffs from the button.
//! Here it answers only at cond 3.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10541_TrainLikeTheRealThing";

// NPCs
const SHANNON: i32 = 32974;
const ADVENTURERS_GUIDE: i32 = 32981;
const DUMMY: i32 = 27457;

const MAX_LEVEL: i32 = 20;
const KILL_COUNT_VAR: &str = "KillCount";
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;

// Buffs
/// Warrior's Harmony (Adventurer).
const WARRIOR: (i32, i32) = (15649, 1);
/// Wizard's Harmony (Adventurer).
const WIZARD: (i32, i32) = (15650, 1);
/// Horn, Guitar, Drum and Pipe Organ Melody; Prevailing, Daring and
/// Refreshing Sonata (Adventurer).
const GROUP_BUFFS: [(i32, i32); 7] = [
    (15642, 1),
    (15645, 1),
    (15643, 1),
    (15644, 1),
    (15651, 1),
    (15652, 1),
    (15653, 1),
];

// NpcStringIds
const ATTACK_THE_TRAINING_DUMMY: i32 = 1802511;
const SPEAK_WITH_THE_ADVENTURERS_GUIDE_FOR_TRAINING: i32 = 1803329;
const DEFEATING_THE_SCARECROW: i32 = 554107;

pub struct Q10541TrainLikeTheRealThing;

impl QuestScript for Q10541TrainLikeTheRealThing {
    fn id(&self) -> i32 {
        10541
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10541_TrainLikeTheRealThing"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHANNON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHANNON, ADVENTURERS_GUIDE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[DUMMY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("noRace.html".to_string());
        }
        if ctx.player_level() > MAX_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10321_qualifications_of_the_seeker::QUEST_NAME,
            )
        {
            return Some("noLevel.html".to_string());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32974-02.htm" | "32974-03.htm" | "32981-02.html" => Some(event.to_string()),
            "32981-03.html" => {
                ctx.tutorial_show_id(25);
                Some(event.to_string())
            }
            "32974-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                ctx.send_screen_message_npc_string(ATTACK_THE_TRAINING_DUMMY, TOP_CENTER, 8000);
                Some(event.to_string())
            }
            "buff" if ctx.is_cond(3) => {
                let (npc, player) = (ctx.npc, ctx.player);
                for (id, lvl) in GROUP_BUFFS {
                    ctx.apply_skill_effects(id, lvl, npc, player);
                }
                let (id, lvl) = if ctx.is_mage_class() { WIZARD } else { WARRIOR };
                ctx.apply_skill_effects(id, lvl, npc, player);
                ctx.send_screen_message_npc_string(ATTACK_THE_TRAINING_DUMMY, TOP_CENTER, 8000);
                ctx.set_cond(4, true);
                Some("32981-04.html".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == SHANNON {
                html = "32974-01.htm".to_string();
            }
        } else if ctx.is_started() {
            match (ctx.npc_id, ctx.cond()) {
                (SHANNON, 1) => html = "32974-05.html".to_string(),
                (SHANNON, 2) => {
                    ctx.set_cond(3, true);
                    ctx.unset(KILL_COUNT_VAR);
                    ctx.send_screen_message_npc_string(
                        SPEAK_WITH_THE_ADVENTURERS_GUIDE_FOR_TRAINING,
                        TOP_CENTER,
                        5000,
                    );
                    html = "32974-06.html".to_string();
                }
                (SHANNON, 3) => {
                    html = "32974-07.html".to_string();
                    ctx.send_screen_message_npc_string(
                        SPEAK_WITH_THE_ADVENTURERS_GUIDE_FOR_TRAINING,
                        TOP_CENTER,
                        5000,
                    );
                }
                (SHANNON, 5) => {
                    ctx.add_exp_and_sp(2550, 7);
                    ctx.exit_quest(false, true);
                    html = "32974-08.html".to_string();
                }
                (ADVENTURERS_GUIDE, 3) => html = "32981-01.html".to_string(),
                (ADVENTURERS_GUIDE, 4) => html = "32981-04.html".to_string(),
                _ => {}
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1) {
            let kills = ctx.get_int(KILL_COUNT_VAR) + 1;
            ctx.set_var(KILL_COUNT_VAR, kills.to_string());
            if kills >= 4 {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        } else if ctx.is_cond(4) {
            let key = DUMMY.to_string();
            let mut kills = ctx.get_int(&key);
            if kills < 4 {
                kills += 1;
                ctx.set_var(&key, kills.to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            ctx.send_npc_log(&[(DUMMY, false, kills)]);
            if kills >= 4 {
                ctx.set_cond(5, true);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let kills = ctx.get_int(KILL_COUNT_VAR);
        if ctx.is_cond(1) && kills > 0 {
            return vec![(DEFEATING_THE_SCARECROW, true, kills)];
        }
        Vec::new()
    }
}
