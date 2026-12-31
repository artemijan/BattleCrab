//! Egg Delivery (621) — port of
//! `dist/game/data/scripts/quests/Q00621_EggDelivery/`: Jeremy's five boiled
//! eggs go to Pulin, Naff, Crocus, Kuber and Boelin in turn, the five egg
//! prices back to Jeremy, and Valentine pays out. Repeatable. F176: the
//! start button checks nothing; the port checks level 68.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::util::lookup;

pub const QUEST_NAME: &str = "Q00621_EggDelivery";

// NPCs
const JEREMY: i32 = 31521;
const PULIN: i32 = 31543;
const VALENTINE: i32 = 31584;
/// Naff, Crocus, Kuber and Boelin: the n-th takes an egg at cond n + 2.
const TALK_NPCS: [i32; 7] = [JEREMY, PULIN, VALENTINE, 31544, 31545, 31546, 31547];
// Items
const BOILED_EGG: i32 = 7195;
const EGG_PRICE: i32 = 7196;
const MIN_LEVEL: i32 = 68;
// Rewards
const QUICK_STEP_POTION: i32 = 734;
const SEALED_RING_OF_AURAKYRA: i32 = 6849;
const SEALED_SANDDRAGONS_EARING: i32 = 6847;
const SEALED_DRAGON_NECKLACE: i32 = 6851;

/// The cond at which `npc_id` is the talker due an egg.
const TALKER_CONDS: [(i32, i32); 4] = [(31544, 2), (31545, 3), (31546, 4), (31547, 5)];

/// The end of a delivery of Jeremy's, this one or that of his drinks (622): the
/// quest is over, for a prize drawn out of 1,000.
pub(in crate::scripts) fn pay_courier(ctx: &mut QuestCtx) {
    let rnd = ctx.roll(1000);
    if rnd < 800 {
        ctx.reward_items(QUICK_STEP_POTION, 1);
        ctx.give_adena(18800, true);
    } else if rnd < 880 {
        ctx.reward_items(SEALED_RING_OF_AURAKYRA, 1);
    } else if rnd < 960 {
        ctx.reward_items(SEALED_SANDDRAGONS_EARING, 1);
    } else {
        ctx.reward_items(SEALED_DRAGON_NECKLACE, 1);
    }
    ctx.exit_quest(true, true);
}

pub struct Q00621EggDelivery;

impl Q00621EggDelivery {
    /// Hand over one boiled egg for its price and move on, or show `missing`.
    fn deliver(ctx: &mut QuestCtx, event: &str, missing: String) -> Option<String> {
        if ctx.quest_items_count(BOILED_EGG) == 0 {
            return Some(missing);
        }
        let next = ctx.cond() + 1;
        ctx.set_cond(next, true);
        ctx.take_items(BOILED_EGG, 1);
        ctx.give_items(EGG_PRICE, 1);
        Some(event.to_string())
    }
}

impl QuestScript for Q00621EggDelivery {
    fn id(&self) -> i32 {
        621
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00621_EggDelivery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JEREMY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[BOILED_EGG, EGG_PRICE]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31521-03.htm" if ctx.is_created() && ctx.player_level() >= MIN_LEVEL => {
                ctx.start_quest();
                ctx.give_items(BOILED_EGG, 5);
            }
            "31521-06.html" if ctx.is_started() && ctx.is_cond(6) => {
                if ctx.quest_items_count(EGG_PRICE) < 5 {
                    return Some("31521-07.html".to_string());
                }
                ctx.set_cond(7, true);
                ctx.take_items(EGG_PRICE, -1);
            }
            "31543-02.html" if ctx.is_started() && ctx.is_cond(1) => {
                return Self::deliver(ctx, event, "31543-03.html".to_string());
            }
            "31544-02.html" | "31545-02.html" | "31546-02.html" | "31547-02.html"
                if ctx.is_started()
                    && lookup(&TALKER_CONDS, ctx.npc_id).is_some_and(|cond| ctx.is_cond(cond)) =>
            {
                let missing = format!("{}-03.html", ctx.npc_id);
                return Self::deliver(ctx, event, missing);
            }
            "31584-02.html" if ctx.is_started() && ctx.is_cond(7) => {
                pay_courier(ctx);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let started = ctx.is_started();
        let page = match ctx.npc_id {
            JEREMY if ctx.is_created() => Some(if ctx.player_level() >= MIN_LEVEL {
                "31521-01.htm"
            } else {
                "31521-02.htm"
            }),
            JEREMY if ctx.is_completed() => return Some(ctx.already_completed_html()),
            JEREMY => match ctx.cond() {
                1 => Some("31521-04.html"),
                6 if ctx.quest_items_count(EGG_PRICE) > 0 => Some("31521-05.html"),
                7 if ctx.quest_items_count(BOILED_EGG) == 0 => Some("31521-08.html"),
                _ => None,
            },
            PULIN if started && ctx.is_cond(1) && ctx.quest_items_count(BOILED_EGG) >= 5 => {
                Some("31543-01.html")
            }
            PULIN if started && ctx.is_cond(2) => Some("31543-04.html"),
            VALENTINE if started && ctx.is_cond(7) => Some("31584-01.html"),
            talker if started => {
                return Some(
                    lookup(&TALKER_CONDS, talker)
                        .and_then(|cond| {
                            if ctx.is_cond(cond) && ctx.quest_items_count(EGG_PRICE) > 0 {
                                Some(format!("{talker}-01.html"))
                            } else if ctx.is_cond(cond + 1) {
                                Some(format!("{talker}-04.html"))
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| ctx.no_quest_html()),
                );
            }
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
