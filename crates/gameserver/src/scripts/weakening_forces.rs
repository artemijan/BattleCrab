//! The logic of 764 Weakening the Varka Silenos Forces and 765 Weakening
//! the Ketra Orc Forces, which differ only in their data.
//!
//! A daily for players of 76–80 who are not Ertheia, fighters at one camp
//! and mages at the other. Fifty Soldier's Badges, then as many of the 900
//! General's Badges as the player cares to take; every hundred of those
//! adds a tier, up to ten, to the exp and the Steel Door Guild boxes.
//!
//! The pages are named `<npc id>-<page>`.

use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::model::quest::state;

const STEEL_DOOR_GUILD_BOX: i32 = 37393;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;

/// What differs between the two quests.
pub(super) struct WeakeningForces {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    /// The camp's monsters, which drop the badges.
    pub monsters: &'static [i32],
    /// The quest items: the Soldier's Badge, then the General's Badge.
    pub badges: [i32; 2],
    /// The chance of a General's Badge on a kill.
    pub general_chance: f64,
    /// Whether the quest is the mages' one; the other half of the players
    /// is sent away.
    pub for_mages: bool,
}

impl WeakeningForces {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }
}

impl QuestScript for WeakeningForces {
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
        self.monsters
    }
    fn quest_items(&self) -> &[i32] {
        &self.badges
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(page) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, &self.page("00.htm")) {
            return Some(page);
        }
        (ctx.player_race() == ERTHEIA).then(|| self.page("07.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let [badge_soldier, badge_general] = self.badges;
        match event.strip_prefix(&self.page(""))? {
            "02.htm" | "03.htm" | "09.html" | "09a.html" | "10.html" => {}
            "04.htm" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.is_mage_class() != self.for_mages
                {
                    return None;
                }
                ctx.start_quest();
            }
            "06a.html" => {
                if ctx.quest_items_count(badge_soldier) < 50 {
                    return None;
                }
                let tier = 1 + (ctx.quest_items_count(badge_general) / 100).min(9);
                ctx.add_exp_and_sp(19164600 * tier, 191646 * tier);
                ctx.give_items(STEEL_DOOR_GUILD_BOX, tier);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.is_mage_class() != self.for_mages {
            return Some(self.page("00.htm"));
        }
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(self.page("06.html"));
            }
            ctx.set_state(state::CREATED);
            // F201 offers the quest on this talk, where Java showed the
            // no-quest page and checked the start conditions on the next
            // one; the offer still goes through them.
            if let Some(page) = self.start_condition_html(ctx) {
                return Some(page);
            }
        }
        let page = if ctx.is_created() {
            Some("01.htm")
        } else {
            match ctx.cond() {
                1 => Some("05.html"),
                2 => Some("08.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), |page| self.page(page)))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        let [badge_soldier, badge_general] = self.badges;
        if ctx.is_cond(1) && ctx.give_item_randomly(badge_soldier, 1, 50, 0.15, true) {
            ctx.set_cond(2, true);
        }
        if ctx.is_cond(2)
            && ctx.give_item_randomly(badge_general, 1, 900, self.general_chance, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
