//! Pailaka - Devil's Legacy (129) — port of
//! `dist/game/data/scripts/quests/Q00129_PailakaDevilsLegacy/`: Lematan's
//! death on Devil's Isle for its survivor, with a sword his crew's scrolls
//! make stronger; once, between 61 and 67. F237: the quest could be started at
//! any level through its button, and the last adventurer paid before Lematan
//! was dead.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KAMS: i32 = 18629;
const ALKASO: i32 = 18631;
const LEMATAN: i32 = 18633;
const SURVIVOR: i32 = 32498;
const SUPPORTER: i32 = 32501;
const ADVENTURER1: i32 = 32508;
const ADVENTURER2: i32 = 32511;
const SWORD: i32 = 13042;
const ENH_SWORD1: i32 = 13043;
const ENH_SWORD2: i32 = 13044;
const SCROLL_1: i32 = 13046;
const SCROLL_2: i32 = 13047;
const SHIELD: i32 = 13032;
const HEALING_POTION: i32 = 13033;
const ANTIDOTE_POTION: i32 = 13048;
const DIVINE_POTION: i32 = 13049;
const DEFENCE_POTION: i32 = 13059;
const PAILAKA_KEY: i32 = 13150;
const BRACELET: i32 = 13295;
const ESCAPE: i32 = 736;
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 67;

/// `Instance.finishInstance()`: the configured time to leave.
const FINISH_MIN: i32 = 5;
pub struct Q00129PailakaDevilsLegacy;

impl QuestScript for Q00129PailakaDevilsLegacy {
    fn id(&self) -> i32 {
        129
    }

    fn name(&self) -> &'static str {
        "Q00129_PailakaDevilsLegacy"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00129_PailakaDevilsLegacy"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SURVIVOR]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SURVIVOR, SUPPORTER, ADVENTURER1, ADVENTURER2]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[KAMS, ALKASO, LEMATAN]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[SURVIVOR, SUPPORTER, ADVENTURER1, ADVENTURER2]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            SWORD,
            ENH_SWORD1,
            ENH_SWORD2,
            SCROLL_1,
            SCROLL_2,
            SHIELD,
            HEALING_POTION,
            ANTIDOTE_POTION,
            DIVINE_POTION,
            DEFENCE_POTION,
            PAILAKA_KEY,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("32498-11.htm".to_string())
        } else if ctx.player_level() > MAX_LEVEL {
            Some("32498-12.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32498-02.htm" | "32498-03.htm" | "32498-04.htm" | "32501-02.htm" | "32501-04.htm" => {}
            "32498-05.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            "32501-03.htm" if ctx.is_cond(2) => {
                ctx.give_items(SWORD, 1);
                ctx.set_cond(3, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == SURVIVOR {
            return Some("32498-10.htm".to_string());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (SURVIVOR, _) if ctx.is_created() => "32498-01.htm",
            (SURVIVOR, 1) if ctx.is_started() => "32498-06.htm",
            (SURVIVOR, _) if ctx.is_started() => "32498-08.htm",
            (SUPPORTER, 1) if ctx.is_started() => "32501-01.htm",
            (SUPPORTER, 2) if ctx.is_started() => "32501-01.htm",
            (SUPPORTER, _) if ctx.is_started() => "32501-04.htm",
            (ADVENTURER1, _) if ctx.is_started() && ctx.has_summon() => "32508-07.htm",
            (ADVENTURER1, _) if ctx.is_started() && (ctx.quest_items_count(SWORD) > 0) => {
                if ctx.quest_items_count(SCROLL_1) > 0 {
                    ctx.take_items(SWORD, -1);
                    ctx.take_items(SCROLL_1, -1);
                    ctx.give_items(ENH_SWORD1, 1);
                    "32508-03.htm"
                } else {
                    "32508-02.htm"
                }
            }
            (ADVENTURER1, _) if ctx.is_started() && (ctx.quest_items_count(ENH_SWORD1) > 0) => {
                if ctx.quest_items_count(SCROLL_2) > 0 {
                    ctx.take_items(ENH_SWORD1, -1);
                    ctx.take_items(SCROLL_2, -1);
                    ctx.give_items(ENH_SWORD2, 1);
                }
                "32508-04.htm"
            }
            (ADVENTURER1, _) if ctx.is_started() && (ctx.quest_items_count(ENH_SWORD2) > 0) => {
                "32508-06.htm"
            }
            (ADVENTURER1, _) if ctx.is_started() => "32508-00.htm",
            (ADVENTURER2, _) if ctx.is_started() && ctx.has_summon() => "32511-02.htm",
            (ADVENTURER2, 4) if ctx.is_started() => {
                let instance = ctx.npc_instance();
                if instance > 0 {
                    ctx.finish_instance(instance, FINISH_MIN);
                }
                ctx.add_exp_and_sp(4_010_000, 962);
                ctx.give_adena(411_500, true);
                ctx.reward_items(BRACELET, 1);
                ctx.give_items(ESCAPE, 1);
                ctx.exit_quest(false, true);
                "32511-01.htm"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started() {
            return;
        }
        match ctx.npc_id {
            KAMS if (ctx.quest_items_count(SWORD) > 0) => {
                ctx.give_items(SCROLL_1, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            ALKASO if (ctx.quest_items_count(ENH_SWORD1) > 0) => {
                ctx.give_items(SCROLL_2, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            LEMATAN if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            _ => {}
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == ADVENTURER2 && ctx.has_qs() && ctx.is_completed() {
            return Some("32511-03.htm".to_string());
        }
        Some(format!("{}.htm", ctx.npc_id))
    }
}
