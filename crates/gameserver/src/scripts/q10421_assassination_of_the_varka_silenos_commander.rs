//! Assassination of the Varka Silenos Commander (10421) — port of
//! `dist/game/data/scripts/quests/Q10421_AssassinationOfTheVarkaSilenosCommander/`:
//! after 10420, Hansen sends a non-Ertheia fighter after Commander Mos, and
//! pays fifteen of the attribute stone of the player's choice. F176: the
//! start button checks nothing; the port checks race, class group, level
//! and 10420.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10421_AssassinationOfTheVarkaSilenosCommander";

const HANSEN: i32 = 33853;
const COMMANDER_MOS: i32 = 27502;
const MIN_LEVEL: i32 = 76;
const ERTHEIA: i32 = 6;
/// The six attribute stones the reward buttons name (`reward_<id>`).
pub(super) const STONES: [i32; 6] = [9546, 9547, 9548, 9549, 9550, 9551];

/// The stone a `reward_<id>` button names, if it is one of the six.
pub(super) fn reward_stone(event: &str) -> Option<i32> {
    let id = event.strip_prefix("reward_")?.parse().ok()?;
    STONES.contains(&id).then_some(id)
}

pub struct Q10421AssassinationOfTheVarkaSilenosCommander;

impl QuestScript for Q10421AssassinationOfTheVarkaSilenosCommander {
    fn id(&self) -> i32 {
        10421
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10421_AssassinationOfTheVarkaSilenosCommander"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[COMMANDER_MOS]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33853-08.html".to_string());
        }
        let refused = !ctx.is_in_category("FIGHTER_GROUP")
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(super::q10420_the_varka_silenos_supporters::QUEST_NAME);
        refused.then(|| "33853-09.htm".to_string())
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
            _ => {
                let stone = reward_stone(event)?;
                if !ctx.is_started() || !ctx.is_cond(2) {
                    return None;
                }
                ctx.exit_quest(false, true);
                ctx.give_items(stone, 15);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(327446943, 1839);
                }
                return Some("33853-07.html".to_string());
            }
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
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
