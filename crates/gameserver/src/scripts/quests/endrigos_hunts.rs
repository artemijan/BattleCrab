//! Endrigo's two hunts in the Guillotine Fortress (10379, 10380) — port of
//! `Q10379_AnUninvitedGuest` and `Q10380_TheExecutionersExecution` in
//! `dist/game/data/scripts/quests/`: one of the executed in twenty calls
//! Scaldisect the Furious, then the Guillotine of Death himself.
//!
//! F176 on the start buttons. F222: 10380 paid at any step; both counts were
//! always sent as none; and the line at Scaldisect's coming lacked the name.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::ai::areas::guillotine_fortress::{EXECUTED, SCALDISECT};
use crate::scripts::quests::q10377_the_invaded_execution_grounds::QUEST_NAME as EXECUTION_GROUNDS;
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use network::server_packets::ex_show_screen_message_npc_string;

const ENDRIGO: i32 = 30632;
const GUILLOTINE_OF_DEATH: i32 = 25892;
const SCROLL_GUILLOTINE_FORTRESS: i32 = 35292;
const GLORIOUS_T_SHIRT: i32 = 35291;
const MIN_LEVEL: i32 = 95;

const GUEST: &str = "Q10379_AnUninvitedGuest";

const BE_PREPARED_FOR_ITS_ATTACK: i32 = 537952;
const YOU_OBTAINED_AN_IMPORTANT_RESULT: i32 = 537953;
const S1_S_PROOF_OF_SURVIVAL_DISAPPEARS: i32 = 1801774;
const TIME_TO_PUT_THIS_TO_AN_END: i32 = 538051;
const THAT_WAS_TRULY_AMAZING: i32 = 538052;
const HOW_AMAZING: i32 = 538053;

pub struct EndrigosHunt {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    after: &'static str,
    prey: i32,
    prey_stays_ms: u64,
    /// The cond its death brings; the one before is when it counts.
    done: i32,
    /// What the kills that count are: the executed, and the prey.
    kills: [i32; 12],
    /// The page of the start button's, the reward's, and the ones between.
    start: &'static str,
    reward: &'static str,
    pages: &'static [&'static str],
    lines: (i32, i32, i32),
}

const fn with_executed(prey: i32) -> [i32; 12] {
    let mut all = [prey; 12];
    let mut i = 0;
    while i < EXECUTED.len() {
        all[i] = EXECUTED[i];
        i += 1;
    }
    all
}

pub const Q10379: EndrigosHunt = EndrigosHunt {
    id: 10379,
    name: GUEST,
    html_dir: "quests/Q10379_AnUninvitedGuest",
    after: EXECUTION_GROUNDS,
    prey: SCALDISECT,
    prey_stays_ms: 150_000,
    done: 3,
    kills: with_executed(SCALDISECT),
    start: "06.htm",
    reward: "09.html",
    pages: &["04.htm", "05.htm"],
    lines: (
        BE_PREPARED_FOR_ITS_ATTACK,
        S1_S_PROOF_OF_SURVIVAL_DISAPPEARS,
        YOU_OBTAINED_AN_IMPORTANT_RESULT,
    ),
};

pub const Q10380: EndrigosHunt = EndrigosHunt {
    id: 10380,
    name: "Q10380_TheExecutionersExecution",
    html_dir: "quests/Q10380_TheExecutionersExecution",
    after: GUEST,
    prey: GUILLOTINE_OF_DEATH,
    prey_stays_ms: 180_000,
    done: 2,
    kills: with_executed(GUILLOTINE_OF_DEATH),
    start: "06.htm",
    reward: "10.html",
    pages: &["04.htm", "05.htm", "09.html"],
    lines: (
        TIME_TO_PUT_THIS_TO_AN_END,
        HOW_AMAZING,
        THAT_WAS_TRULY_AMAZING,
    ),
};

impl EndrigosHunt {
    fn page(&self, page: &str) -> String {
        format!("warden_endrigo_q{}_{page}", self.id)
    }
}

impl QuestScript for EndrigosHunt {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENDRIGO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENDRIGO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &self.kills
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some(ctx.no_quest_html());
        }
        (!ctx.other_quest_completed(self.after)).then(|| self.page("02.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // 10380's answer is the no-quest page unless an event names another;
        // 10379's is none.
        let refused = |ctx: &QuestCtx| (self.id == Q10380.id).then(|| ctx.no_quest_html());
        if !ctx.has_qs() {
            return refused(ctx);
        }
        let Some(page) = event.strip_prefix(&self.page("")) else {
            return refused(ctx);
        };
        if page == self.start {
            if ctx.is_created() {
                if self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            let npc = ctx.npc;
            ctx.npc_say_known_of(npc, self.lines.0);
        } else if page == self.reward {
            if !ctx.is_cond(self.done) {
                return refused(ctx);
            }
            let npc = ctx.npc;
            ctx.npc_say_known_of(npc, self.lines.2);
            if self.prey == SCALDISECT {
                ctx.give_adena(3_441_680, false);
                ctx.give_items(SCROLL_GUILLOTINE_FORTRESS, 2);
                ctx.add_exp_and_sp(934_013_430, 224_163);
            } else {
                ctx.give_items(GLORIOUS_T_SHIRT, 1);
                ctx.add_exp_and_sp(1_022_967_090, 245_512);
            }
            ctx.exit_quest(false, true);
        } else if !self.pages.contains(&page) {
            return refused(ctx);
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(self.page(if ctx.is_created() {
            "01.htm"
        } else if ctx.is_completed() {
            "03.html"
        } else if ctx.is_cond(self.done) {
            "08.html"
        } else {
            "07.html"
        }))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        for member in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(member, range, false) {
                continue;
            }
            ctx.retarget(member);
            if ctx.npc_id == self.prey {
                // Scaldisect has to have been called; the Guillotine not.
                if ctx.is_cond(self.done - 1) {
                    ctx.set_var(&self.prey.to_string(), "1");
                    ctx.send_npc_log_list();
                    ctx.set_cond(self.done, true);
                }
            } else if ctx.is_cond(1) && ctx.roll(100) < 5 {
                let name = ctx.player_name();
                let params: &[&str] = if self.prey == SCALDISECT {
                    &[&name]
                } else {
                    &[]
                };
                let line =
                    ex_show_screen_message_npc_string(self.lines.1, TOP_CENTER, 8000, params);
                crate::game_loop::helpers::send_to_player(ctx.world, member, line);
                let at = (x + 500, y + 500, z, 0);
                ctx.add_spawn(self.prey, at, false, self.prey_stays_ms, 0);
                if self.done == 3 {
                    ctx.set_cond(2, false);
                }
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(self.done - 1) {
            return Vec::new();
        }
        vec![(self.prey, false, ctx.get_int(&self.prey.to_string()))]
    }
}
