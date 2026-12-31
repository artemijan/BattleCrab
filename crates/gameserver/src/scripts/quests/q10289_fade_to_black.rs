use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const QUEST_NAME: &str = "Q10289_FadeToBlack";

const GREYMORE: i32 = 32757;
const ANAYS: i32 = 25701;
const MARK_OF_SPLENDOR: i32 = 15527;
const MARK_OF_DARKNESS: i32 = 15528;
const MIN_LEVEL: i32 = 82;

/// `(recipe, adena)` for the buttons `11`–`30`, in the order of 32757-08.html.
const REWARDS: [(i32, i64); 20] = [
    (15775, 420_920),
    (15776, 420_920),
    (15777, 420_920),
    (15778, 0),
    (15779, 168_360),
    (15780, 168_360),
    (15781, 252_540),
    (15782, 357_780),
    (15783, 357_780),
    (15784, 505_100),
    (15785, 505_100),
    (15786, 505_100),
    (15787, 505_100),
    (15788, 505_100),
    (15789, 505_100),
    (15790, 496_680),
    (15791, 496_680),
    (15812, 563_860),
    (15813, 509_040),
    (15814, 454_240),
];

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32757-00.htm"),
    (
        Finished(super::q10288_secret_mission::QUEST_NAME),
        "32757-00.htm",
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "32757-01.htm"),
    (ANY, At(1), "32757-04.html"),
    (ANY, Started, "32757-05.html"),
    (ANY, Completed, "32757-10.html"),
];

pub struct Q10289FadeToBlack;

fn give_mark(ctx: &mut QuestCtx, lucky: bool) {
    if !ctx.has_qs() || !ctx.is_started() || !(1..3).contains(&ctx.cond()) {
        return;
    }
    let (mark, cond) = if lucky {
        (MARK_OF_SPLENDOR, 3)
    } else {
        (MARK_OF_DARKNESS, 2)
    };
    ctx.give_items(mark, 1);
    ctx.set_cond(cond, true);
}

impl QuestScript for Q10289FadeToBlack {
    fn id(&self) -> i32 {
        10289
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10289_FadeToBlack"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GREYMORE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GREYMORE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ANAYS]
    }
    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_SPLENDOR, MARK_OF_DARKNESS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let splendor = ctx.is_cond(3) && ctx.quest_items_count(MARK_OF_SPLENDOR) > 0;
        match event {
            "32757-02.htm" => {}
            "32757-03.htm" => {
                ctx.accept_quest()?;
            }
            "32757-06.html" => {
                let page = if splendor {
                    "32757-08.html"
                } else if ctx.is_cond(2) && ctx.quest_items_count(MARK_OF_DARKNESS) > 0 {
                    "32757-07.html"
                } else {
                    event
                };
                return Some(page.to_string());
            }
            _ => {
                let choice = event.parse::<usize>().ok()?.checked_sub(11)?;
                let &(recipe, adena) = REWARDS.get(choice)?;
                if !splendor {
                    return None;
                }
                ctx.reward_items(recipe, 1);
                if adena > 0 {
                    ctx.give_adena(adena, true);
                }
                let marks = ctx.quest_items_count(MARK_OF_DARKNESS);
                if marks > 0 {
                    ctx.add_exp_and_sp(55_983 * marks, 136_500 * marks);
                }
                ctx.exit_quest(false, true);
                return Some("32757-09.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    /// One member still below cond 3 is drawn and must be in party range; then
    /// the whole party is rewarded.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        let party = ctx.party_members();
        let members = if party.is_empty() {
            vec![killer]
        } else {
            party
        };
        let mut pool = Vec::new();
        for &member in &members {
            let wants_mark = ctx
                .with_player_quest(member, QUEST_NAME, |qs| {
                    qs.has_qs() && qs.is_started() && qs.cond() < 3
                })
                .unwrap_or(false);
            if wants_mark {
                let weight = if member == killer { 3 } else { 1 };
                pool.extend(std::iter::repeat_n(member, weight));
            }
        }
        if pool.is_empty() {
            return;
        }
        let pick = *ctx.pick(&pool);
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.in_range_of_npc(pick, range, true) {
            return;
        }
        let lucky = ctx.world.roll_index(members.len());
        for (i, &member) in members.iter().enumerate() {
            ctx.with_player_quest(member, QUEST_NAME, |qs| give_mark(qs, i == lucky));
        }
    }
}
