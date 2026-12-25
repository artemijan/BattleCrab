//! Searching For New Power (10542) — port of
//! `dist/game/data/scripts/quests/Q10542_SearchingForNewPower/`.
//!
//! Shannon hands out shots and sends the player into the Museum
//! ([`crate::scripts::instances::museum_dungeon`]), which moves the quest along: entering makes
//! cond 2; Toyron's talk makes 3; the right desk's book makes 4 and sets the
//! thieves on; their deaths make 5. Back at Shannon for the reward.
//!
//! F76: Java's `check` (the accept button) hands out 100 shots each time it
//! is pressed, whatever the quest's state. Here it answers only while the
//! quest is new.
//! F77: Toyron's "Let's search" button (`33004-02.html`) answers with
//! Shannon's reward page, `32974-08.html`. Here it shows Toyron's own.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10542_SearchingForNewPower";

// NPCs
const SHANNON: i32 = 32974;
const TOYRON: i32 = 33004;
const THIEF: i32 = 23121;

// Items
pub const THE_WAR_OF_GODS_AND_GIANTS: i32 = 17575;
const SOULSHOTS: i32 = 5789;
const SPIRITSHOTS: i32 = 5790;

/// Java `KILL_COUNT_VAR`: the memo-state-ex slot counting thieves.
pub const KILL_COUNT_VAR: i32 = 0;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;

// NpcStringIds
const AUTOMATE_SPIRITSHOT_AS_SHOWN_IN_THE_TUTORIAL: i32 = 1032352;
const AUTOMATE_SOULSHOT_AS_SHOWN_IN_THE_TUTORIAL: i32 = 1032350;
pub const AMONG_THE_4_BOOKSHELVES: i32 = 532731;
const PREPARE_POWER_STRIKE_OR_MORTAL_BLOW: i32 = 554210;
const PREPARE_WIND_STRIKE: i32 = 554211;
const PREPARE_POWER_STRIKE_OR_IRON_PUNCH: i32 = 554212;
const PREPARE_CHILL_FLAME: i32 = 554213;
const PREPARE_SPOIL: i32 = 554214;
const PREPARE_FALLEN_ATTACK_OR_FALLEN_ARROW: i32 = 554215;

/// `player.getPlayerClass()` → the skill hint Toyron puts on screen.
fn skill_hint(class_id: i32) -> Option<i32> {
    match class_id {
        0 | 18 | 31 => Some(PREPARE_POWER_STRIKE_OR_MORTAL_BLOW), // FIGHTER, ELVEN_FIGHTER, DARK_FIGHTER
        10 | 25 | 38 => Some(PREPARE_WIND_STRIKE),                // MAGE, ELVEN_MAGE, DARK_MAGE
        44 => Some(PREPARE_POWER_STRIKE_OR_IRON_PUNCH),           // ORC_FIGHTER
        49 => Some(PREPARE_CHILL_FLAME),                          // ORC_MAGE
        53 => Some(PREPARE_SPOIL),                                // DWARVEN_FIGHTER
        123 | 124 => Some(PREPARE_FALLEN_ATTACK_OR_FALLEN_ARROW), // MALE/FEMALE_SOLDIER
        _ => None,
    }
}

pub struct Q10542SearchingForNewPower;

impl QuestScript for Q10542SearchingForNewPower {
    fn id(&self) -> i32 {
        10542
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10542_SearchingForNewPower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHANNON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHANNON, TOYRON]
    }
    fn quest_items(&self) -> &[i32] {
        &[THE_WAR_OF_GODS_AND_GIANTS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("noRace.html".to_string());
        }
        if ctx.player_level() > MAX_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10541_train_like_the_real_thing::QUEST_NAME,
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
            "32974-02.htm" => Some(event.to_string()),
            "check" if ctx.is_created() && self.start_condition_html(ctx).is_none() => {
                ctx.start_quest();
                if ctx.is_in_category("MAGE_GROUP") {
                    ctx.give_items(SPIRITSHOTS, 100);
                    ctx.send_screen_message_npc_string(
                        AUTOMATE_SPIRITSHOT_AS_SHOWN_IN_THE_TUTORIAL,
                        TOP_CENTER,
                        4500,
                    );
                    Some("32974-04.htm".to_string())
                } else {
                    ctx.give_items(SOULSHOTS, 100);
                    ctx.send_screen_message_npc_string(
                        AUTOMATE_SOULSHOT_AS_SHOWN_IN_THE_TUTORIAL,
                        TOP_CENTER,
                        4500,
                    );
                    Some("32974-03.htm".to_string())
                }
            }
            "33004-02.html" if ctx.is_cond(3) => {
                ctx.send_screen_message_npc_string(AMONG_THE_4_BOOKSHELVES, TOP_CENTER, 4500);
                Some(event.to_string())
            }
            "32974-08.html" if ctx.is_cond(5) => {
                let shots = if ctx.is_in_category("MAGE_GROUP") {
                    SPIRITSHOTS
                } else {
                    SOULSHOTS
                };
                ctx.give_items(shots, 100);
                ctx.add_exp_and_sp(3200, 8);
                ctx.exit_quest(false, true);
                Some(event.to_string())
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
                (SHANNON, 1..=3) => html = "32974-05.html".to_string(),
                (SHANNON, 4) => html = "32974-06.html".to_string(),
                (SHANNON, 5) => html = "32974-07.html".to_string(),
                (TOYRON, 2) => {
                    ctx.set_cond(3, true);
                    ctx.tutorial_show_id(15);
                    html = "33004-01.html".to_string();
                    if let Some(hint) = skill_hint(ctx.player_class_id()) {
                        ctx.send_screen_message_npc_string(hint, TOP_CENTER, 4500);
                    }
                }
                (TOYRON, 5) => html = "33004-03.html".to_string(),
                _ => {}
            }
        } else {
            html = ctx.already_completed_html();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_cond(4) {
            return vec![(THIEF, false, ctx.memo_state_ex(KILL_COUNT_VAR))];
        }
        Vec::new()
    }
}
