//! To Seize The Fortress (10854) — port of
//! `dist/game/data/scripts/quests/Q10854_ToSeizeTheFortress/`: the reports of
//! the four strongholds of Atelia Fortress, then Geork and Hummel, then
//! Burnstein, for Logart Van Dyke's spellbook, once, from 101 for those the
//! Royal Guards trust most. F176 on the start button. F237: one player's
//! report closed the stronghold to all the others; Hummel's kill was written
//! to Geork; Burnstein's was never heard; the last button paid at any step.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const VAN_DYKE: i32 = 34235;
const BARTON: i32 = 34059;
const HAYUK: i32 = 34060;
const ELISE: i32 = 34061;
const ELIYAH: i32 = 34062;
const GEORK: i32 = 23586;
const QUARTERMASTER: i32 = 23588;
const BURNSTEIN: i32 = 26136;
const REPORT_BARTON: i32 = 47193;
const REPORT_HAYUK: i32 = 47194;
const REPORT_ELISE: i32 = 47195;
const REPORT_ELIYAH: i32 = 47196;
const RUNE_STONE: i32 = 39738;
const SPELLBOOK_WAR_HORSE: i32 = 47149;
const MIN_LEVEL: i32 = 101;

/// Who keeps a report, the report, and the name of their pages.
const KEEPERS: [(i32, i32, &str); 4] = [
    (BARTON, REPORT_BARTON, "barton"),
    (HAYUK, REPORT_HAYUK, "hayuk"),
    (ELISE, REPORT_ELISE, "alice"),
    (ELIYAH, REPORT_ELIYAH, "elliyah"),
];
fn killed(ctx: &QuestCtx, mob: i32) -> i32 {
    ctx.get_int(&format!("killed_{mob}"))
}
pub struct Q10854ToSeizeTheFortress;

impl QuestScript for Q10854ToSeizeTheFortress {
    fn id(&self) -> i32 {
        10854
    }

    fn name(&self) -> &'static str {
        "Q10854_ToSeizeTheFortress"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10854_ToSeizeTheFortress"
    }

    fn start_npcs(&self) -> &[i32] {
        &[VAN_DYKE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[VAN_DYKE, BARTON, HAYUK, ELISE, ELIYAH]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[GEORK, QUARTERMASTER, BURNSTEIN]
    }

    fn quest_items(&self) -> &[i32] {
        &[REPORT_BARTON, REPORT_HAYUK, REPORT_ELISE, REPORT_ELIYAH]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[VAN_DYKE, BARTON, HAYUK, ELISE, ELIYAH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("royal_maestre_q10854_02.htm".to_string())
        } else if ctx.faction_level(Faction::KingdomRoyalGuards) < 10 {
            Some("royal_maestre_q10854_03.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some("royal_maestre_q10854_06.htm".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (VAN_DYKE, _) if ctx.is_created() => "royal_maestre_q10854_01.htm",
            (VAN_DYKE, 1)
                if ctx.is_started()
                    && KEEPERS
                        .iter()
                        .all(|&(_, report, _)| ctx.quest_items_count(report) > 0) =>
            {
                ctx.set_cond(2, true);
                "royal_maestre_q10854_08.htm"
            }
            (VAN_DYKE, 1) if ctx.is_started() => "royal_maestre_q10854_07.htm",
            (VAN_DYKE, 2) if ctx.is_started() => "royal_maestre_q10854_08.htm",
            (VAN_DYKE, 3) if ctx.is_started() => {
                ctx.set_cond(4, true);
                "royal_maestre_q10854_09.htm"
            }
            (VAN_DYKE, 4) if ctx.is_started() => "royal_maestre_q10854_12.htm",
            (VAN_DYKE, 5) if ctx.is_started() => "royal_maestre_q10854_10.htm",
            (_, 1) if ctx.is_started() => {
                let Some(&(_, report, name)) = KEEPERS.iter().find(|(npc, ..)| *npc == ctx.npc_id)
                else {
                    return Some(ctx.no_quest_html());
                };
                let page = if ctx.quest_items_count(report) > 0 {
                    "04"
                } else if ctx.get_int(name) > 0 {
                    ctx.give_items(report, 1);
                    "03"
                } else {
                    "01"
                };
                return Some(format!("member_{name}_q10854_{page}.htm"));
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(4) && ctx.npc_id == BURNSTEIN {
            ctx.set_cond(5, true);
            return;
        }
        if !ctx.is_cond(2) || ctx.npc_id == BURNSTEIN {
            return;
        }
        if killed(ctx, ctx.npc_id) == 0 {
            ctx.set_var(&format!("killed_{}", ctx.npc_id), "1".to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        if killed(ctx, GEORK) > 0 && killed(ctx, QUARTERMASTER) > 0 {
            ctx.set_cond(3, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(2) {
            return Vec::new();
        }
        vec![
            (GEORK, false, killed(ctx, GEORK)),
            (QUARTERMASTER, false, killed(ctx, QUARTERMASTER)),
        ]
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        if ctx.npc_id == VAN_DYKE {
            match reply {
                1 => ctx.show_html_file("royal_maestre_q10854_04.htm"),
                2 => ctx.show_html_file("royal_maestre_q10854_05.htm"),
                10 if ctx.is_cond(5) => {
                    ctx.exit_quest(false, true);
                    ctx.add_exp_and_sp(203_344_446_600, 488_025_000);
                    ctx.give_items(RUNE_STONE, 1);
                    ctx.give_items(SPELLBOOK_WAR_HORSE, 1);
                    ctx.show_html_file("royal_maestre_q10854_11.htm");
                }
                _ => {}
            }
            return;
        }
        let Some(&(_, report, name)) = KEEPERS.iter().find(|(npc, ..)| *npc == ctx.npc_id) else {
            return;
        };
        if reply == 1 && ctx.is_cond(1) && !(ctx.quest_items_count(report) > 0) {
            ctx.give_items(report, 1);
            ctx.set_var(name, "1".to_string());
            ctx.show_html_file(&format!("member_{name}_q10854_02.htm"));
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() {
            ctx.send_npc_log_list();
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
