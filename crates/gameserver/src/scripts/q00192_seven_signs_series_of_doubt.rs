//! Seven Signs, Series of Doubt (192) — port of
//! `dist/game/data/scripts/quests/Q00192_SevenSignsSeriesOfDoubt/`: Croop's
//! inquiry into the suspicious deaths, from 79: the movie, Hector, Stan,
//! Jacob's body, and Croop's letter to Hollint. F176: the start button
//! checks nothing; the port checks level and state. F203: the `back`
//! teleport that ends the movie was also a plain event, so a hand-made
//! bypass sent the player to Giran from anywhere at any time; the port runs
//! it only as the movie's timer. Round 9: under level 79 the body answers
//! its own page, not Croop's.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00192_SevenSignsSeriesOfDoubt";

const HOLLINT: i32 = 30191;
const HECTOR: i32 = 30197;
const STAN: i32 = 30200;
const CROOP: i32 = 30676;
const UNIDENTIFIED_BODY: i32 = 32568;
const CROOPS_INTRODUCTION: i32 = 13813;
const JACOBS_NECKLACE: i32 = 13814;
const CROOPS_LETTER: i32 = 13815;
const MIN_LEVEL: i32 = 79;
const SSQ_SUSPICIOUS_DEATHS: i32 = 8;
const BACK: (i32, i32, i32) = (81654, 54851, -1513);

pub struct Q00192SevenSignsSeriesOfDoubt;

impl QuestScript for Q00192SevenSignsSeriesOfDoubt {
    fn id(&self) -> i32 {
        192
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00192_SevenSignsSeriesOfDoubt"
    }
    fn start_npcs(&self) -> &[i32] {
        &[CROOP, UNIDENTIFIED_BODY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[CROOP, STAN, UNIDENTIFIED_BODY, HECTOR, HOLLINT]
    }
    fn quest_items(&self) -> &[i32] {
        &[CROOPS_INTRODUCTION, JACOBS_NECKLACE, CROOPS_LETTER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        // Round 9 (J): Java's one `addCondMinLevel` page is Croop's, so the
        // body answered with Croop's words; the body has its own.
        let page = if ctx.npc_id == UNIDENTIFIED_BODY {
            "32568-04.html"
        } else {
            "30676-04.html"
        };
        (ctx.player_level() < MIN_LEVEL).then(|| page.to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name == "back" {
            ctx.teleport_to(BACK.0, BACK.1, BACK.2);
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let shown = match event {
            "30676-02.htm" => true,
            "30676-03.html" => {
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
            "video" => {
                if ctx.is_started() && ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                    let player = ctx.player;
                    ctx.play_movie(player, SSQ_SUSPICIOUS_DEATHS);
                    ctx.start_quest_timer("back", 32000);
                }
                false
            }
            "30676-10.html" | "30676-11.html" | "30676-12.html" | "30676-13.html" => {
                ctx.is_cond(6) && has(ctx, JACOBS_NECKLACE)
            }
            "30676-14.html" if ctx.is_cond(6) && has(ctx, JACOBS_NECKLACE) => {
                ctx.give_items(CROOPS_LETTER, 1);
                ctx.take_items(JACOBS_NECKLACE, -1);
                ctx.set_cond(7, true);
                true
            }
            "30200-02.html" | "30200-03.html" => ctx.is_cond(4),
            "30200-04.html" if ctx.is_cond(4) => {
                ctx.set_cond(5, true);
                true
            }
            "32568-02.html" if ctx.is_cond(5) => {
                ctx.give_items(JACOBS_NECKLACE, 1);
                ctx.set_cond(6, true);
                true
            }
            "30197-02.html" => ctx.is_cond(3) && has(ctx, CROOPS_INTRODUCTION),
            "30197-03.html" if ctx.is_cond(3) && has(ctx, CROOPS_INTRODUCTION) => {
                ctx.take_items(CROOPS_INTRODUCTION, -1);
                ctx.set_cond(4, true);
                true
            }
            "30191-02.html" => ctx.is_cond(7) && has(ctx, CROOPS_LETTER),
            "reward" if ctx.is_cond(7) && has(ctx, CROOPS_LETTER) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some("level_check.html".to_string());
                }
                ctx.add_exp_and_sp(52518015, 5817677);
                ctx.exit_quest(false, true);
                return Some("30191-03.html".to_string());
            }
            _ => false,
        };
        shown.then(|| event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let has = |ctx: &QuestCtx, item| ctx.quest_items_count(item) > 0;
        let page = if !ctx.is_started() {
            match npc {
                CROOP if ctx.is_completed() => Some("30676-05.html"),
                CROOP => Some("30676-01.htm"),
                UNIDENTIFIED_BODY => Some("32568-04.html"),
                _ => None,
            }
        } else {
            let cond = ctx.cond();
            match npc {
                CROOP => match cond {
                    1 => Some("30676-06.html"),
                    2 => {
                        ctx.give_items(CROOPS_INTRODUCTION, 1);
                        ctx.set_cond(3, true);
                        Some("30676-07.html")
                    }
                    3..=5 => Some("30676-08.html"),
                    6 if has(ctx, JACOBS_NECKLACE) => Some("30676-09.html"),
                    _ => None,
                },
                HECTOR if cond == 3 => has(ctx, CROOPS_INTRODUCTION).then_some("30197-01.html"),
                HECTOR if cond > 3 => Some("30197-04.html"),
                STAN if cond == 4 => Some("30200-01.html"),
                STAN if cond > 4 => Some("30200-05.html"),
                UNIDENTIFIED_BODY if cond == 5 => Some("32568-01.html"),
                UNIDENTIFIED_BODY if cond < 5 => Some("32568-03.html"),
                HOLLINT if cond == 7 && has(ctx, CROOPS_LETTER) => Some("30191-01.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
