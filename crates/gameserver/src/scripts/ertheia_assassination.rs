//! The logic of the four Ertheia assassination quests of the Varka Silenos
//! Barracks and the Ketra Orc Outpost, which differ only in their data:
//! 10523 The Assassination of the Varka Silenos Commander and 10527 The
//! Assassination of the Ketra Orc Commander, then 10524 The Assassination
//! of the Varka Silenos Commander Chief and 10528 The Assassination of the
//! Ketra Orc Chief.
//!
//! The NPC sends an Ertheia of 76–80 of one class group, who has finished
//! the quest before, after one monster; the kill moves the quest to cond 2
//! and the NPC pays exp and SP. In the two chief quests the chief calls
//! Sakum's clone to avenge him as he falls.
//!
//! The pages are named `<npc id>-<page>`; the refusals are fields, as the
//! two camps' pages for them do not match.

use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const REWARD_SP: i64 = 1839;

/// What differs between the four quests.
pub(super) struct ErtheiaAssassination {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    /// The monster to kill.
    pub target: i32,
    /// The category the player's class must be in.
    pub class_group: &'static str,
    /// The refusals: not Ertheia; not of the class group; level or the
    /// previous quest.
    pub not_ertheia: &'static str,
    pub wrong_class: &'static str,
    pub not_yet: &'static str,
    /// The name of the quest that must be finished first.
    pub previous: &'static str,
    pub reward_exp: i64,
    /// The chief quests: who comes to avenge the target as it falls.
    pub avenger: Option<Avenger>,
}

/// Sakum's clone, called by a dying chief.
pub(super) struct Avenger {
    pub npc: i32,
    /// The NpcString the chief calls it with.
    pub call: i32,
}

impl ErtheiaAssassination {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }
}

impl QuestScript for ErtheiaAssassination {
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
        std::slice::from_ref(&self.npc)
    }
    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.npc)
    }
    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.target)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_race() != ERTHEIA {
            self.not_ertheia
        } else if !ctx.is_in_category(self.class_group) {
            self.wrong_class
        } else if ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(self.previous)
        {
            self.not_yet
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page(""))? {
            "02.htm" | "03.htm" => {}
            "04.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "07.html" if ctx.is_started() && ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(self.reward_exp, REWARD_SP);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            Some("01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("05.html"),
                2 => Some("06.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), |page| self.page(page)))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if let Some(avenger) = &self.avenger {
            let (chief, player) = (ctx.npc, ctx.player);
            ctx.npc_say_of(chief, avenger.call);
            if let Some(at) = ctx.npc_location(chief)
                && let Some(clone) = ctx.add_spawn(avenger.npc, at, false, 120_000, 0)
            {
                ctx.npc_attack_player_desire(clone, player);
            }
        }
        ctx.set_cond(2, true);
    }
}
