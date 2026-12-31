//! A wizard runs conds 1, 2, 4, 6, 7; a fighter 1, 3, 5, 6, 8.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10734_DoOrDie";

const KATALIN: i32 = 33943;
const AYANTHE: i32 = 33942;
const ADVENTURERS_GUIDE_APPRENTICE: i32 = 33950;
const TRAINING_DUMMY: i32 = 19546;

const COMMON_BUFFS: [i32; 7] = [15642, 15645, 15643, 15644, 15651, 15652, 15653];
const WARRIOR_HARMONY: i32 = 15649;
const WIZARD_HARMONY: i32 = 15650;

const MAX_LEVEL: i32 = 20;
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const ATTACK_THE_TRAINING_DUMMY: i32 = 1_802_511;
const TALK_TO_THE_APPRENTICE_ADVENTURERS_GUIDE: i32 = 1_802_513;

pub struct Q10734DoOrDie;

impl Q10734DoOrDie {
    fn meets_start_restrictions(ctx: &QuestCtx) -> bool {
        ctx.player_level() < MAX_LEVEL
            && ctx.other_quest_completed(
                crate::scripts::quests::q10733_the_test_for_survival::QUEST_NAME,
            )
    }

    fn cast_buffs(ctx: &mut QuestCtx, mage: &str, fighter: &str) -> String {
        let (npc, player) = (ctx.npc, ctx.player);
        for id in COMMON_BUFFS {
            ctx.apply_skill_effects(id, 1, npc, player);
        }
        if ctx.is_mage_class() {
            ctx.apply_skill_effects(WIZARD_HARMONY, 1, npc, player);
            mage.to_string()
        } else {
            ctx.apply_skill_effects(WARRIOR_HARMONY, 1, npc, player);
            fighter.to_string()
        }
    }

    fn screen(ctx: &QuestCtx, id: i32) {
        ctx.send_screen_message_npc_string(id, TOP_CENTER, 10000);
    }
}

impl QuestScript for Q10734DoOrDie {
    fn id(&self) -> i32 {
        10734
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10734_DoOrDie"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE, ADVENTURERS_GUIDE_APPRENTICE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[TRAINING_DUMMY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_race() != ERTHEIA).then(String::new)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33942-02.htm" | "33943-02.htm" | "33950-02.html" => Some(event.to_string()),
            "33942-03.htm" | "33943-03.htm"
                if ctx.is_created()
                    && self.start_condition_html(ctx).is_none()
                    && Self::meets_start_restrictions(ctx) =>
            {
                ctx.start_quest();
                Self::screen(ctx, ATTACK_THE_TRAINING_DUMMY);
                Some(event.to_string())
            }
            "other_buffs" if ctx.is_cond(4) || ctx.is_cond(5) => {
                Self::cast_buffs(ctx, "33950-06.html", "33950-04.html");
                ctx.tutorial_show_id(25);
                Some(
                    if ctx.is_mage_class() {
                        "33950-03.html"
                    } else {
                        "33950-05.html"
                    }
                    .to_string(),
                )
            }
            "buffs" => {
                if ctx.is_cond(4) || ctx.is_cond(5) {
                    ctx.set_cond(6, true);
                    Self::screen(ctx, ATTACK_THE_TRAINING_DUMMY);
                    Some(Self::cast_buffs(ctx, "33950-06.html", "33950-04.html"))
                } else {
                    Some(event.to_string())
                }
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        let mage = ctx.is_mage_class();
        match ctx.npc_id {
            npc @ (KATALIN | AYANTHE) if (npc == AYANTHE) == mage => {
                let p = npc;
                if ctx.is_created() {
                    let ok = Self::meets_start_restrictions(ctx);
                    html = format!("{p}-{}", if ok { "01.htm" } else { "08.htm" });
                } else if ctx.is_completed() {
                    html = ctx.already_completed_html();
                } else {
                    let (back, guide, done) = if mage { (2, 4, 7) } else { (3, 5, 8) };
                    match ctx.cond() {
                        1 => {
                            Self::screen(ctx, ATTACK_THE_TRAINING_DUMMY);
                            html = format!("{p}-04.html");
                        }
                        c if c == back => {
                            Self::screen(ctx, TALK_TO_THE_APPRENTICE_ADVENTURERS_GUIDE);
                            ctx.set_cond(guide, true);
                            html = format!("{p}-05.html");
                        }
                        c if c == guide => {
                            Self::screen(ctx, TALK_TO_THE_APPRENTICE_ADVENTURERS_GUIDE);
                            html = format!("{p}-06.html");
                        }
                        c if c == done => {
                            ctx.add_exp_and_sp(966, 2);
                            ctx.exit_quest(false, true);
                            html = format!("{p}-07.html");
                        }
                        _ => {}
                    }
                }
            }
            ADVENTURERS_GUIDE_APPRENTICE if ctx.is_started() => match ctx.cond() {
                4 | 5 => html = "33950-01.html".to_string(),
                6 => {
                    Self::screen(ctx, ATTACK_THE_TRAINING_DUMMY);
                    html = Self::cast_buffs(ctx, "33950-07.html", "33950-08.html");
                }
                _ => {}
            },
            _ => {}
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && (ctx.is_cond(1) || ctx.is_cond(6)) {
            let step = if ctx.is_mage_class() { 1 } else { 2 };
            let next = ctx.cond() + step;
            ctx.set_cond(next, true);
        }
    }
}
