use crate::game_loop::quests::tables::{
    ANY,
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

const SIZRAK: i32 = 33669;
const MONSTERS: [i32; 25] = [
    23213, 23214, 23227, 23228, 23215, 23216, 23229, 23230, 23217, 23218, 23231, 23232, 23219,
    23233, 23234, 23237, 23220, 23221, 23222, 23223, 23224, 23225, 23226, 23235, 23236,
];
const DISABLED_PETRA: i32 = 34976;
const PETRA: i32 = 34959;
const MIN_LEVEL: i32 = 97;
const MIN_COUNT: i64 = 50;
const MAX_COUNT: i64 = 500;
const RANGE: i32 = 1000;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "sofa_sizraku_q0782_02.htm")];

const TALK: &[TalkPage] = &[
    (ANY, Created, "sofa_sizraku_q0782_01.htm"),
    (ANY, At(1), "sofa_sizraku_q0782_05.htm"),
    (ANY, At(2), "sofa_sizraku_q0782_06.htm"),
    (ANY, Started, "sofa_sizraku_q0782_07.htm"),
    (ANY, Completed, "sofa_sizraku_q0782_01.htm"),
];

pub struct Q00782UtilizeTheDarknessSeedOfHellfire;

impl QuestScript for Q00782UtilizeTheDarknessSeedOfHellfire {
    fn id(&self) -> i32 {
        782
    }
    fn name(&self) -> &'static str {
        "Q00782_UtilizeTheDarknessSeedOfHellfire"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00782_UtilizeTheDarknessSeedOfHellfire"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[DISABLED_PETRA]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "sofa_sizraku_q0782_03.htm" | "sofa_sizraku_q0782_09.htm" => {}
            "sofa_sizraku_q0782_04.htm" => {
                ctx.accept_quest()?;
            }
            // The reward button shows its page even when it does not pay.
            "sofa_sizraku_q0782_08.htm" if !(ctx.is_cond(2) || ctx.is_cond(3)) => {}
            "sofa_sizraku_q0782_08.htm" => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let petras = ctx.quest_items_count(DISABLED_PETRA) / 5;
                ctx.take_items(DISABLED_PETRA, -1);
                ctx.give_items(PETRA, petras);
                ctx.add_exp_and_sp(1_637_472_704, 0);
                ctx.exit_quest(true, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            if !(ctx.is_cond(1) || ctx.is_cond(2)) || !ctx.in_range_of_npc(member, RANGE, true) {
                continue;
            }
            ctx.give_item_randomly(DISABLED_PETRA, 1, MAX_COUNT, 0.25, true);
            let petras = ctx.quest_items_count(DISABLED_PETRA);
            if ctx.is_cond(1) && petras >= MIN_COUNT {
                ctx.set_cond(2, true);
            }
            if ctx.is_cond(2) && petras >= MAX_COUNT {
                ctx.set_cond(3, true);
            }
        }
    }
}
