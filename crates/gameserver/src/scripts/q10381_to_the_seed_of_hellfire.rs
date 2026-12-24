//! To the Seed of Hellfire (10381) — port of
//! `dist/game/data/scripts/quests/Q10381_ToTheSeedOfHellfire/`: Keucereus,
//! Kbaldir's letter, Sizrak. F176 on the start button. F226: Kbaldir's and
//! Sizrak's first buttons did nothing, so the quest could not go on, and two
//! pages were never shown.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10381_ToTheSeedOfHellfire";

const KEUCEREUS: i32 = 32548;
const KBALDIR: i32 = 32733;
const SIZRAK: i32 = 33669;
const KBALDIR_LETTER: i32 = 34957;
const MIN_LEVEL: i32 = 97;

const HURRY_AND_GO_FIND_COMMANDER_KBALDIR: i32 = 538150;
const YOU_CAN_REACH_THE_SEED_OF_HELLFIRE: i32 = 538151;
const I_WILL_LOOK_FORWARD_TO_YOUR_ACTIVITY: i32 = 538152;

pub struct Q10381ToTheSeedOfHellfire;

impl QuestScript for Q10381ToTheSeedOfHellfire {
    fn id(&self) -> i32 {
        10381
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10381_ToTheSeedOfHellfire"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS, KBALDIR, SIZRAK]
    }
    fn quest_items(&self) -> &[i32] {
        &[KBALDIR_LETTER]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32548-06.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32548-02.htm" | "32733-02.html" | "33669-02.html" => {}
            "32548-03.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
                ctx.npc_say(HURRY_AND_GO_FIND_COMMANDER_KBALDIR);
            }
            "32733-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(KBALDIR_LETTER, 1);
                ctx.npc_say(YOU_CAN_REACH_THE_SEED_OF_HELLFIRE);
            }
            "33669-03.html" if ctx.is_cond(2) => {
                ctx.npc_say(I_WILL_LOOK_FORWARD_TO_YOUR_ACTIVITY);
                ctx.give_adena(3_256_740, true);
                ctx.add_exp_and_sp(951_127_800, 228_270);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (KEUCEREUS, _) if ctx.is_created() => "32548-01.htm",
            (KEUCEREUS, _) if ctx.is_completed() => "32548-05.html",
            _ if !ctx.is_started() => return Some(ctx.no_quest_html()),
            (KEUCEREUS, 1) => "32548-04.html",
            (KBALDIR, 1) => "32733-01.html",
            (KBALDIR, 2) => "32733-04.html",
            (SIZRAK, 2) => "33669-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
