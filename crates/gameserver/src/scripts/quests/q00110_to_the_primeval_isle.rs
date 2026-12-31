use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ANTON: i32 = 31338;
const MARQUEZ: i32 = 32113;
const ANCIENT_BOOK: i32 = 8777;
const MIN_LEVEL: i32 = 75;

const TALK: &[TalkPage] = &[
    (ANTON, Created, "31338-01.htm"),
    (ANTON, At(1), "31338-06.html"),
    (MARQUEZ, At(1), "32113-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q00110ToThePrimevalIsle;

impl QuestScript for Q00110ToThePrimevalIsle {
    fn id(&self) -> i32 {
        110
    }
    fn name(&self) -> &'static str {
        "Q00110_ToThePrimevalIsle"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00110_ToThePrimevalIsle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANTON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANTON, MARQUEZ]
    }
    fn quest_items(&self) -> &[i32] {
        &[ANCIENT_BOOK]
    }

    /// Below 75 the refusal is an empty page, which shows nothing.
    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(String::new)
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "31338-03.htm" | "31338-04.htm" | "32113-02.html" | "32113-03.html" => {
                Some(event.to_string())
            }
            "31338-05.html" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.give_items(ANCIENT_BOOK, 1);
                ctx.start_quest();
                Some(event.to_string())
            }
            "32113-04.html" | "32113-05.html" => {
                if !ctx.is_cond(1) {
                    return None;
                }
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.give_adena(189_208, true);
                    ctx.add_exp_and_sp(887_732, 213);
                    ctx.exit_quest(false, true);
                    Some(event.to_string())
                } else {
                    Some(ctx.no_quest_level_reward_html())
                }
            }
            _ => None,
        }
    }
}
