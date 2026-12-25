//! The logic shared by Vorbos' two Magic Chain Key quests for the Ertheia:
//! "Marionette Spirit" (10762) and "Terrifying Chertuba" (10763).
//!
//! An Ertheia of 34 who has done the quest before kills for a Magic Chain
//! Key and brings it to Vorbos. The two differ in the monsters, in the key,
//! in whether the key always drops, in the experience and in the quest that
//! comes before.

use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const VORBOS: i32 = 33966;
const MIN_LEVEL: i32 = 34;

/// What differs between the two quests.
pub(super) struct ChainKeyQuest {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub monsters: &'static [i32],
    /// The Magic Chain Key: the quest item, given at the kill.
    pub magic_chain_key: i32,
    /// The key's chance in a hundred; `None` is a key at every kill, with no
    /// roll made.
    pub drop_rate: Option<i32>,
    /// The quest that has to be completed first.
    pub previous_quest: &'static str,
    pub exp: i64,
}

impl QuestScript for ChainKeyQuest {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VORBOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        self.monsters
    }
    fn quest_items(&self) -> &[i32] {
        std::slice::from_ref(&self.magic_chain_key)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(self.previous_quest)
        {
            return Some("33966-00.htm".to_string());
        }
        None
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33966-02.htm" => {}
            "33966-03.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33966-06.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(self.exp, 215);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) && self.drop_rate.is_none_or(|rate| rate > ctx.roll(100))
        {
            ctx.give_items(self.magic_chain_key, 1);
            ctx.set_cond(2, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            "33966-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33966-04.html"
            } else {
                "33966-05.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        };
        Some(html)
    }
}
