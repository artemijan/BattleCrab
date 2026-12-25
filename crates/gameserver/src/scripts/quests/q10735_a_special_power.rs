//! A Special Power (10735 for wizards, 10736 for fighters) — port of
//! `dist/game/data/scripts/quests/Q10735_ASpecialPower/` and
//! `Q10736_ASpecialPower/`, two copies that differ in NPC, class and shots.
//! Ayanthe (or Katalin) sends the player into the Faeron Training Grounds
//! ([`crate::scripts::instances::faeron_training_grounds`]), which runs conds 1–7; back at the
//! teacher for the reward.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// The memo-state-ex slot the training grounds count kills in.
pub const KILL_COUNT: i32 = 0;
const FLOATO: i32 = 27526;
const FLOATO2: i32 = 27531;
const RATEL: i32 = 27527;

const MIN_LEVEL: i32 = 4;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const EXP_REWARD: i64 = 3154;
const ADENA_REWARD: i64 = 900;

pub struct ASpecialPower {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    /// Ayanthe or Katalin.
    teacher: [i32; 1],
    /// `ERTHEIA_WIZARD` or `ERTHEIA_FIGHTER`.
    class_id: i32,
    /// No-grade spiritshots or soulshots.
    shots: i32,
}

pub const Q10735: ASpecialPower = ASpecialPower {
    id: 10735,
    name: "Q10735_ASpecialPower",
    html_dir: "quests/Q10735_ASpecialPower",
    teacher: [33942],
    class_id: 183,
    shots: 2509,
};

pub const Q10736: ASpecialPower = ASpecialPower {
    id: 10736,
    name: "Q10736_ASpecialPower",
    html_dir: "quests/Q10736_ASpecialPower",
    teacher: [33943],
    class_id: 182,
    shots: 1835,
};

impl ASpecialPower {
    fn page(&self, suffix: &str) -> String {
        format!("{}-{suffix}", self.teacher[0])
    }
}

impl QuestScript for ASpecialPower {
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
        &self.teacher
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.teacher
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA || ctx.player_class_id() != self.class_id {
            return Some(String::new());
        }
        let page = self.page("00.htm");
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, &page) {
            return Some(html);
        }
        if !ctx.other_quest_completed(crate::scripts::quests::q10734_do_or_die::QUEST_NAME) {
            return Some(page);
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.has_qs() && event == self.page("02.htm") {
            if ctx.is_created() {
                if self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            return Some(event.to_string());
        }
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            self.page("01.htm")
        } else if ctx.is_completed() {
            ctx.already_completed_html()
        } else {
            match ctx.cond() {
                1 => self.page("03.html"),
                2..=6 => self.page("04.html"),
                7 => {
                    ctx.give_adena(ADENA_REWARD, true);
                    ctx.give_items(self.shots, 500);
                    ctx.add_exp_and_sp(EXP_REWARD, 0);
                    ctx.exit_quest(false, true);
                    self.page("05.html")
                }
                _ => ctx.no_quest_html(),
            }
        };
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let npc = match ctx.cond() {
            2 => FLOATO,
            4 => FLOATO2,
            6 => RATEL,
            _ => return Vec::new(),
        };
        vec![(npc, false, ctx.memo_state_ex(KILL_COUNT))]
    }
}
