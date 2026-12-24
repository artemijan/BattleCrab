//! Weeding Work (10378) — port of
//! `dist/game/data/scripts/quests/Q10378_WeedingWork/`: Dadfena's, five stems
//! and five roots of the Guillotine Fortress' mandragoras.
//!
//! F176 on the start button. F222: it paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const DADFENA: i32 = 33697;
const MANDRAGORA_OF_JOY_AND_SORROW: i32 = 23210;
const MANDRAGORA_OF_PRAYER: i32 = 23211;
const MANDRAGORA_STEM: i32 = 34974;
const MANDRAGORA_ROOT: i32 = 34975;
const SCROLL_GUILLOTINE_FORTRESS: i32 = 35292;
const NEEDED: i64 = 5;
const MIN_LEVEL: i32 = 95;
const PLEASE_HELP_US: i32 = 537851;
const IT_WILL_HELP_THE_RESEARCH: i32 = 537852;

pub struct Q10378WeedingWork;

impl QuestScript for Q10378WeedingWork {
    fn id(&self) -> i32 {
        10378
    }
    fn name(&self) -> &'static str {
        "Q10378_WeedingWork"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10378_WeedingWork"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DADFENA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DADFENA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[MANDRAGORA_OF_JOY_AND_SORROW, MANDRAGORA_OF_PRAYER]
    }
    fn quest_items(&self) -> &[i32] {
        &[MANDRAGORA_ROOT, MANDRAGORA_STEM]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| ctx.no_quest_html())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "33697-01a.htm" | "33697-01b.htm" => {}
            "33697-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                let npc = ctx.npc;
                ctx.npc_say_known_of(npc, PLEASE_HELP_US);
            }
            "33697-05.html" if ctx.is_cond(2) => {
                ctx.give_adena(3_000_000, true);
                ctx.give_items(SCROLL_GUILLOTINE_FORTRESS, 2);
                ctx.add_exp_and_sp(845_059_770, 202_814);
                ctx.exit_quest(false, true);
                let npc = ctx.npc;
                ctx.npc_say_known_of(npc, IT_WILL_HELP_THE_RESEARCH);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.cond() {
            _ if ctx.is_created() => "33697-01.htm",
            1 => "33697-03.html",
            2 => "33697-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let item = if ctx.npc_id == MANDRAGORA_OF_PRAYER {
            MANDRAGORA_ROOT
        } else {
            MANDRAGORA_STEM
        };
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(member, range, false) {
                continue;
            }
            ctx.retarget(member);
            if !ctx.is_cond(1) {
                continue;
            }
            if ctx.quest_items_count(item) < NEEDED {
                ctx.give_items(item, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if [MANDRAGORA_ROOT, MANDRAGORA_STEM]
                .iter()
                .all(|&i| ctx.quest_items_count(i) >= NEEDED)
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
