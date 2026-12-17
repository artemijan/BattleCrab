//! Weakening the Varka Silenos Forces (764) — port of
//! `dist/game/data/scripts/quests/Q00764_WeakeningTheVarkaSilenosForces/`:
//! Hansen's daily for fighters of 76–80 who are not Ertheia. Fifty Soldier's
//! Badges, then as many of the 900 General's Badges as the player cares to
//! take; every hundred of those adds a tier, up to ten, to the exp and the
//! Steel Door Guild boxes. F176: the start button checks nothing; the port
//! checks level, race and class. F201: on the first talk after the daily
//! reset Hansen showed the no-quest page, and the quest could only be taken
//! on a second talk; the port offers it at once.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00764_WeakeningTheVarkaSilenosForces";

const HANSEN: i32 = 33853;
const MONSTERS: [i32; 15] = [
    21350, // Varka Silenos Recruit
    21353, // Varka Silenos Scout
    21354, // Varka Silenos Hunter
    21355, // Varka Silenos Shaman
    21357, // Varka Silenos Priest
    21358, // Varka Silenos Warrior
    21360, // Varka Silenos Medium
    21362, // Varka Silenos Officer
    21364, // Varka Silenos Seer
    21365, // Varka Silenos Great Magus
    21366, // Varka Silenos General
    21368, // Varka Silenos Great Seer
    21369, // Varka's Commander
    21371, // Varka's Head Magus
    21373, // Varka's Prophet
];
const BADGE_SOLDIER: i32 = 36674;
const BADGE_GENERAL: i32 = 36675;
const GENERAL_CHANCE: f64 = 0.85;
/// Mages are sent away; the Ketra daily takes them instead.
const FOR_MAGES: bool = false;
const STEEL_DOOR_GUILD_BOX: i32 = 37393;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;

pub struct Q00764WeakeningTheVarkaSilenosForces;

impl QuestScript for Q00764WeakeningTheVarkaSilenosForces {
    fn id(&self) -> i32 {
        764
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00764_WeakeningTheVarkaSilenosForces"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HANSEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BADGE_SOLDIER, BADGE_GENERAL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(page) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33853-00.htm") {
            return Some(page);
        }
        (ctx.player_race() == ERTHEIA).then(|| "33853-07.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33853-02.htm" | "33853-03.htm" | "33853-09.html" | "33853-09a.html"
            | "33853-10.html" => {}
            "33853-04.htm" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.is_mage_class() != FOR_MAGES
                {
                    return None;
                }
                ctx.start_quest();
            }
            "33853-06a.html" => {
                if ctx.quest_items_count(BADGE_SOLDIER) < 50 {
                    return None;
                }
                let tier = 1 + (ctx.quest_items_count(BADGE_GENERAL) / 100).min(9);
                ctx.add_exp_and_sp(19164600 * tier, 191646 * tier);
                ctx.give_items(STEEL_DOOR_GUILD_BOX, tier);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.is_mage_class() != FOR_MAGES {
            return Some("33853-00.htm".to_string());
        }
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("33853-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            Some("33853-01.htm")
        } else {
            match ctx.cond() {
                1 => Some("33853-05.html"),
                2 => Some("33853-08.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        if ctx.is_cond(1) && ctx.give_item_randomly(BADGE_SOLDIER, 1, 50, 0.15, true) {
            ctx.set_cond(2, true);
        }
        if ctx.is_cond(2) && ctx.give_item_randomly(BADGE_GENERAL, 1, 900, GENERAL_CHANCE, true) {
            ctx.set_cond(2, true);
        }
    }
}
