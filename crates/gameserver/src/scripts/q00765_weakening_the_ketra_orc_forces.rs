//! Weakening the Ketra Orc Forces (765) — port of
//! `dist/game/data/scripts/quests/Q00765_WeakeningTheKetraOrcForces/`:
//! Lugonnes' daily for mages of 76–80 who are not Ertheia. Fifty Soldier's
//! Badges, then as many of the 900 General's Badges as the player cares to
//! take; every hundred of those adds a tier, up to ten, to the exp and the
//! Steel Door Guild boxes. F176: the start button checks nothing; the port
//! checks level, race and class. F201: on the first talk after the daily
//! reset Lugonnes showed the no-quest page, and the quest could only be
//! taken on a second talk; the port offers it at once.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

pub const QUEST_NAME: &str = "Q00765_WeakeningTheKetraOrcForces";

const LUGONNES: i32 = 33852;
const MONSTERS: [i32; 15] = [
    21324, // Ketra Orc Footman
    21327, // Ketra Orc Raider
    21328, // Ketra Orc Scout
    21329, // Ketra Orc Shaman
    21331, // Ketra Orc Warrior
    21332, // Ketra Orc Lieutenant
    21334, // Ketra Orc Medium
    21336, // Ketra Orc White Captain
    21338, // Ketra Orc Seer
    21339, // Ketra Orc General
    21340, // Ketra Orc Battalion Commander
    21342, // Ketra Orc Grand Seer
    21343, // Ketra Commander
    21345, // Ketra's Head Shaman
    21347, // Ketra Prophet
];
const BADGE_SOLDIER: i32 = 36676;
const BADGE_GENERAL: i32 = 36677;
const GENERAL_CHANCE: f64 = 0.35;
/// Fighters are sent away; the Varka daily takes them instead.
const FOR_MAGES: bool = true;
const STEEL_DOOR_GUILD_BOX: i32 = 37393;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 80;
const ERTHEIA: i32 = 6;

pub struct Q00765WeakeningTheKetraOrcForces;

impl QuestScript for Q00765WeakeningTheKetraOrcForces {
    fn id(&self) -> i32 {
        765
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00765_WeakeningTheKetraOrcForces"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LUGONNES]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[BADGE_SOLDIER, BADGE_GENERAL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(page) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33852-00.htm") {
            return Some(page);
        }
        (ctx.player_race() == ERTHEIA).then(|| "33852-07.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33852-02.htm" | "33852-03.htm" | "33852-09.html" | "33852-09a.html"
            | "33852-10.html" => {}
            "33852-04.htm" => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || ctx.is_mage_class() != FOR_MAGES
                {
                    return None;
                }
                ctx.start_quest();
            }
            "33852-06a.html" => {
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
            return Some("33852-00.htm".to_string());
        }
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("33852-06.html".to_string());
            }
            ctx.set_state(state::CREATED);
        }
        let page = if ctx.is_created() {
            Some("33852-01.htm")
        } else {
            match ctx.cond() {
                1 => Some("33852-05.html"),
                2 => Some("33852-08.html"),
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
