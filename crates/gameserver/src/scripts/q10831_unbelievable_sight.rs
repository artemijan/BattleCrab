//! Unbelievable Sight (10831) — port of
//! `dist/game/data/scripts/quests/Q10831_UnbelievableSight/`: a hundred
//! charges of unbalanced energy from El Floato, whom the falling spirits call,
//! for Belas, once, from 100 after "The Lost Garden of Spirits", with a mark
//! of trust in the bag. F176 on the start button. F237: the last button paid
//! at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const BELAS: i32 = 34056;
const EL_FLOATO: i32 = 23559;
const KERBEROS_LAGER: i32 = 23550;
const KERBEROS_FORT: i32 = 23551;
const KERBEROS_NERO: i32 = 23552;
const FURY_SYLPH_BARRENA: i32 = 23553;
const FURY_SYLPH_TEMPTRESS: i32 = 23555;
const FURY_SYLPH_PURKA: i32 = 23556;
const FURY_KERBEROS_LEGER: i32 = 23557;
const FURY_KERBEROS_NERO: i32 = 23558;
const UNBALANCED_ENERGY: i32 = 45822;
const MARK_OF_TRUST_LOW_GRADE: i32 = 45840;
const SPIRIT_EVIL_TOUGHT_PIACE: i32 = 46130;
const SOE: i32 = 46158;
const MIN_LEVEL: i32 = 100;

pub struct Q10831UnbelievableSight;

impl QuestScript for Q10831UnbelievableSight {
    fn id(&self) -> i32 {
        10831
    }

    fn name(&self) -> &'static str {
        "Q10831_UnbelievableSight"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10831_UnbelievableSight"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BELAS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            EL_FLOATO,
            KERBEROS_LAGER,
            KERBEROS_FORT,
            KERBEROS_NERO,
            FURY_SYLPH_BARRENA,
            FURY_SYLPH_TEMPTRESS,
            FURY_SYLPH_PURKA,
            FURY_KERBEROS_LEGER,
            FURY_KERBEROS_NERO,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &[UNBALANCED_ENERGY]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed("Q10830_TheLostGardenOfSpirits")
        {
            Some("34056-00.htm".to_string())
        } else if !(ctx.quest_items_count(MARK_OF_TRUST_LOW_GRADE) > 0) {
            Some("noItem.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34056-02.htm" | "34056-03.htm" => {}
            "34056-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34056-07.html" if ctx.is_cond(2) => {
                ctx.give_items(SOE, 1);
                ctx.give_items(SPIRIT_EVIL_TOUGHT_PIACE, 1);
                ctx.add_exp_and_sp(1_637_472_704, 14_237_820);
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
            (_, _) if ctx.is_created() => "34056-01.htm",
            (_, 1) if ctx.is_started() => "34056-05.html",
            (_, _) if ctx.is_started() => "34056-06.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        if ctx.npc_id == EL_FLOATO {
            if ctx.give_item_randomly(UNBALANCED_ENERGY, 1, 100, 0.5, true) {
                ctx.set_cond(2, true);
            }
            return;
        }
        let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if let Some(mob) = ctx.add_spawn(EL_FLOATO, (x, y, z, 0), true, 120_000, 0) {
            let player = ctx.player;
            ctx.npc_attack_player_desire(mob, player);
        }
    }
}
