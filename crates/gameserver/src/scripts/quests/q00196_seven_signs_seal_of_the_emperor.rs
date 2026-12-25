//! Seven Signs, Seal of the Emperor (196) — port of
//! `dist/game/data/scripts/quests/Q00196_SevenSignsSealOfTheEmperor/`: after
//! 195, Iason Heine summons the Merchant of Mammon, who sends the player to
//! Shunaiman in the Disciples' Necropolis for the four Seals of Binding;
//! Wood pays. F176: the start button checks nothing; the port checks level,
//! 195 and state. F203: the merchant's buttons worked from any NPC, so
//! `32584-05.html` pressed at Iason deleted Iason; they also worked for any
//! player on the step, not just the one the merchant spoke to, and
//! `DESPAWN` was a plain event. The Court Magician handed out another staff
//! on every press. The port takes the merchant's buttons from the merchant
//! and the player he claimed only, runs `DESPAWN` only as his timer, and
//! gives one staff at a time. Java's script-wide busy flag is Iason's: he
//! is busy while the merchant he summoned stands.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::sm_ids;

pub const QUEST_NAME: &str = "Q00196_SevenSignsSealOfTheEmperor";

const IASON_HEINE: i32 = 30969;
const MERCHANT_OF_MAMMON: i32 = 32584;
const SHUNAIMAN: i32 = 32586;
const WOOD: i32 = 32593;
const COURT_MAGICIAN: i32 = 32598;
const ELMOREDEN_HOLY_WATER: i32 = 13808;
const COURT_MAGICIANS_MAGIC_STAFF: i32 = 13809;
const SEAL_OF_BINDING: i32 = 13846;
const SACRED_SWORD_OF_EINHASAD: i32 = 15310;
const MIN_LEVEL: i32 = 79;
const MERCHANT_AT: (i32, i32, i32, i32) = (109743, 219975, -3512, 0);
const THE_ANCIENT_PROMISE_HAS_BEEN_FULFILLED: i32 = 19605;
const WHO_DARES_SUMMON_THE_MERCHANT: i32 = 19624;
/// Iason's var: the merchant he summoned.
const MERCHANT: &str = "merchant";

/// Whether `npc` is still in the world.
fn present(ctx: &QuestCtx, npc: i32) -> bool {
    npc != 0 && ctx.npc_location(npc).is_some()
}

/// The two lines Shunaiman's weapons come with.
fn einhasad_lines(ctx: &QuestCtx) {
    ctx.send_sm(sm_ids::BY_USING_THE_SKILL_OF_EINHASAD_S_HOLY_SWORD_DEFEAT_THE_EVIL_LILIMS);
    ctx.send_sm(
        sm_ids::BY_USING_THE_HOLY_WATER_OF_EINHASAD_OPEN_THE_DOOR_POSSESSED_BY_THE_CURSE_OF_FLAMES,
    );
}

pub struct Q00196SevenSignsSealOfTheEmperor;

impl QuestScript for Q00196SevenSignsSealOfTheEmperor {
    fn id(&self) -> i32 {
        196
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00196_SevenSignsSealOfTheEmperor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[IASON_HEINE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            IASON_HEINE,
            MERCHANT_OF_MAMMON,
            SHUNAIMAN,
            WOOD,
            COURT_MAGICIAN,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[MERCHANT_OF_MAMMON]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            ELMOREDEN_HOLY_WATER,
            COURT_MAGICIANS_MAGIC_STAFF,
            SEAL_OF_BINDING,
            SACRED_SWORD_OF_EINHASAD,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let refused = ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00195_seven_signs_secret_ritual_of_the_priests::QUEST_NAME,
            );
        refused.then(|| "30969-08.html".to_string())
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32584.htm".to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == "DESPAWN" {
            let merchant = ctx.npc;
            if present(ctx, merchant) {
                ctx.npc_say_of(merchant, THE_ANCIENT_PROMISE_HAS_BEEN_FULFILLED);
                ctx.delete_npc_of(merchant);
            }
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        let seals = ctx.quest_items_count(SEAL_OF_BINDING);
        // F203: the merchant's buttons, from him and for his player only.
        let at_merchant = ctx.npc_id == MERCHANT_OF_MAMMON
            && ctx.npc_script_value_of(ctx.npc) == ctx.player
            && cond == 1;
        let shown = match event {
            "30969-02.htm" | "30969-03.htm" | "30969-04.htm" => true,
            "30969-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                true
            }
            "ssq_mammon" if cond == 1 && ctx.npc_id == IASON_HEINE => {
                let iason = ctx.npc;
                if present(ctx, ctx.npc_var_int_of(iason, MERCHANT)) {
                    return Some("30969-07.html".to_string());
                }
                if let Some(merchant) = ctx.add_spawn(MERCHANT_OF_MAMMON, MERCHANT_AT, false, 0, 0)
                {
                    ctx.set_npc_var_int_of(iason, MERCHANT, merchant);
                    ctx.npc_say_of(merchant, WHO_DARES_SUMMON_THE_MERCHANT);
                    // `startQuestTimer("DESPAWN", 120000, merchant, null)`.
                    ctx.start_quest_timer_full("DESPAWN", 120_000, merchant, 0, false);
                }
                return Some("30969-06.html".to_string());
            }
            "30969-13.html" => cond == 5,
            "30969-14.html" if cond == 5 => {
                ctx.set_cond(6, true);
                true
            }
            "32584-02.html" | "32584-03.html" | "32584-04.html" => at_merchant,
            "32584-05.html" if at_merchant => {
                ctx.set_cond(2, true);
                ctx.cancel_quest_timers("DESPAWN");
                let merchant = ctx.npc;
                ctx.delete_npc_of(merchant);
                true
            }
            "32586-02.html" | "32586-03.html" | "32586-04.html" | "32586-06.html" => cond == 3,
            "32586-07.html" if cond == 3 => {
                ctx.give_items(ELMOREDEN_HOLY_WATER, 1);
                ctx.give_items(SACRED_SWORD_OF_EINHASAD, 1);
                ctx.set_cond(4, true);
                einhasad_lines(ctx);
                true
            }
            "32586-11.html" | "32586-12.html" | "32586-13.html" => cond == 4 && seals >= 4,
            "32586-14.html" if cond == 4 && seals >= 4 => {
                for item in self.quest_items() {
                    ctx.take_items(*item, -1);
                }
                ctx.set_cond(5, true);
                true
            }
            "finish" if cond == 6 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("level_check.html".to_string());
                }
                ctx.add_exp_and_sp(52518015, 5817677);
                ctx.exit_quest(false, true);
                return Some("32593-02.html".to_string());
            }
            "32598-02.html" if cond == 3 || cond == 4 => {
                // F203: one staff at a time.
                if ctx.quest_items_count(COURT_MAGICIANS_MAGIC_STAFF) == 0 {
                    ctx.give_items(COURT_MAGICIANS_MAGIC_STAFF, 1);
                }
                true
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let npc = ctx.npc_id;
        if ctx.is_created() {
            let page = (npc == IASON_HEINE).then_some("30969-01.htm");
            return Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string));
        }
        let cond = ctx.cond();
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let page = match npc {
            IASON_HEINE => match cond {
                1 => Some("30969-09.html"),
                2 => {
                    ctx.set_cond(3, true);
                    Some("30969-10.html")
                }
                3 | 4 => Some("30969-11.html"),
                5 => Some("30969-12.html"),
                6 => Some("30969-15.html"),
                _ => None,
            },
            MERCHANT_OF_MAMMON if cond == 1 => {
                let merchant = ctx.npc;
                if ctx.npc_script_value_of(merchant) == 0 {
                    let player = ctx.player;
                    ctx.set_npc_script_value_of(merchant, player);
                }
                Some(if ctx.npc_script_value_of(merchant) == ctx.player {
                    "32584-01.html"
                } else {
                    "32584-06.html"
                })
            }
            SHUNAIMAN => match cond {
                3 => Some("32586-01.html"),
                4 if ctx.quest_items_count(SEAL_OF_BINDING) < 4 => {
                    let water = has(ctx, ELMOREDEN_HOLY_WATER);
                    let sword = has(ctx, SACRED_SWORD_OF_EINHASAD);
                    let page = match (water, sword) {
                        (true, true) => Some("32586-08.html"),
                        (false, true) => {
                            ctx.give_items(ELMOREDEN_HOLY_WATER, 1);
                            Some("32586-09.html")
                        }
                        (true, false) => {
                            ctx.give_items(SACRED_SWORD_OF_EINHASAD, 1);
                            Some("32586-09.html")
                        }
                        (false, false) => None,
                    };
                    einhasad_lines(ctx);
                    page
                }
                4 => Some("32586-10.html"),
                5 => Some("32586-15.html"),
                _ => None,
            },
            WOOD => (cond == 6).then_some("32593-01.html"),
            COURT_MAGICIAN if cond == 3 || cond == 4 => {
                ctx.send_sm(
                    sm_ids::BY_USING_THE_COURT_WIZARD_S_MAGIC_STAFF_OPEN_THE_DOOR_ON_WHICH_THE_MAGICIAN_S_BARRIER_IS_PLACED,
                );
                Some(if has(ctx, COURT_MAGICIANS_MAGIC_STAFF) {
                    "32598-03.html"
                } else {
                    "32598-01.html"
                })
            }
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
