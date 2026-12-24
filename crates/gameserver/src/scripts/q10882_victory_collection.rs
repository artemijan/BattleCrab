//! Victory Collection (10882) — port of
//! `dist/game/data/scripts/quests/Q10882_VictoryCollection/`: the four
//! storybooks of the Mystic Tavern for Settlen's certificate, once, from 104
//! while Lionel's fifth test is on. F176 on the start button. F237: the start
//! button names a page that does not exist, so the quest could not be taken;
//! the pages that count the stories are an item (48930) that does not exist,
//! so they are counted here; the last button paid without the books.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const SETTLEN: i32 = 34180;
const MONSTERS: [i32; 8] = [23680, 23709, 23683, 23685, 23686, 23687, 23703, 23689];
const SETTLEN_CERTIFICATE: i32 = 47837;
const LIONEL_HUNTERS_LIST_PART_5: (i32, i64) = (47834, 1);
const STORY_BOOK_OF_TAUTI: i32 = 47847;
const STORY_BOOK_OF_KELBIM: i32 = 47848;
const STORY_BOOK_OF_FREYA: i32 = 47849;
const STORY_BOOK_OF_KAIN_VAN_HALTER: i32 = 47850;
const MIN_LEVEL: i32 = 104;

const PAGES: i32 = 24;
const PAGE_COUNT: &str = "covered_pages";
fn books(ctx: &QuestCtx) -> bool {
    [
        STORY_BOOK_OF_TAUTI,
        STORY_BOOK_OF_KELBIM,
        STORY_BOOK_OF_FREYA,
        STORY_BOOK_OF_KAIN_VAN_HALTER,
    ]
    .iter()
    .all(|&item| ctx.quest_items_count(item) > 0)
}
pub struct Q10882VictoryCollection;

impl QuestScript for Q10882VictoryCollection {
    fn id(&self) -> i32 {
        10882
    }

    fn name(&self) -> &'static str {
        "Q10882_VictoryCollection"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10882_VictoryCollection"
    }

    fn start_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL || ctx.other_quest_cond("Q10879_ExaltedGuideToPower") == 0
        {
            Some("34180-00.htm".to_string())
        } else if !(ctx.quest_items_count(LIONEL_HUNTERS_LIST_PART_5.0) > 0) {
            Some("noItem.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34180-02.htm" | "34180-04.html" => {}
            "34180-03.htm" if ctx.is_created() && self.start_condition_html(ctx).is_none() => {
                ctx.start_quest();
                return Some("34180-03.html".to_string());
            }
            "34180-06.html" if ctx.is_cond(2) && books(ctx) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(SETTLEN_CERTIFICATE, 1);
                ctx.add_exp_and_sp(69_661_122_560, 709_661_122);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34180-01.htm",
            (_, 2) if ctx.is_started() && books(ctx) => "34180-05.htm",
            (_, _) if ctx.is_started() => "34180-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            let pages = ctx.get_int(PAGE_COUNT) + 1;
            ctx.set_var(PAGE_COUNT, pages.to_string());
            // Java plays the item sound for every one, and the step's on top
            // at the last.
            ctx.play_sound(quest_sounds::ITEMGET);
            if pages >= PAGES {
                ctx.set_cond(2, true);
            }
        }
    }
}
