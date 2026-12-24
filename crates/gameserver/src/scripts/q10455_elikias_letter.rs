//! Elikia's Letter (10455) — port of
//! `dist/game/data/scripts/quests/Q10455_ElikiasLetter/`: from 99, Elikia in
//! Heine sends for help in Hellbound. F176 on the start button. F232:
//! Devianne's button set the quest on at any time, and one who had finished it
//! was told that Elikia has no quest.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10455_ElikiasLetter";

const ELIKIA: i32 = 31620;
const DEVIANNE: i32 = 31590;
const LEONA_BLACKBIRD: i32 = 31595;
const LETTER: i32 = 37765;
const MIN_LEVEL: i32 = 99;
const NPC_GENERAL: i32 = 0;
/// 545521.
const YOU_MUST_ACTIVATE_THE_WARP_GATE: i32 = 545_521;
/// 545522.
const HAVE_YOU_MADE_PREPARATIONS: i32 = 545_522;

pub struct Q10455ElikiasLetter;

impl QuestScript for Q10455ElikiasLetter {
    fn id(&self) -> i32 {
        10455
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10455_ElikiasLetter"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ELIKIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ELIKIA, DEVIANNE, LEONA_BLACKBIRD]
    }
    fn quest_items(&self) -> &[i32] {
        &[LETTER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31620-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let npc = ctx.npc;
        match event {
            "31620-02.htm" | "31620-03.htm" | "31595-02.html" => {}
            "31620-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(LETTER, 1);
                }
                ctx.npc_say_typed(npc, NPC_GENERAL, YOU_MUST_ACTIVATE_THE_WARP_GATE);
            }
            "31590-02.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "31595-03.html" if ctx.is_cond(2) => {
                ctx.give_adena(32_962, true);
                ctx.add_exp_and_sp(3_859_143, 14_816);
                ctx.npc_say_typed(npc, NPC_GENERAL, HAVE_YOU_MADE_PREPARATIONS);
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
        let cond = if ctx.is_created() { 0 } else { ctx.cond() };
        let page = match (ctx.npc_id, cond) {
            (ELIKIA, 0) => {
                let name = ctx.player_name();
                return Some(ctx.get_htm("31620-01.htm").replace("%name%", &name));
            }
            (ELIKIA, 1) => "31620-05.html",
            (DEVIANNE, 1) => "31590-01.html",
            (DEVIANNE, 2) => "31590-03.html",
            (LEONA_BLACKBIRD, 2) => "31595-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
