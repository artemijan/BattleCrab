//! To Weaken The Giants (10853) — port of
//! `dist/game/data/scripts/quests/Q10853_ToWeakenTheGiants/`: the three
//! Mimillions, then Mimir, then two hundred of each delta, for Krenaht and
//! Kekropus' spellbook, once, from 100 for those the Giant Trackers trust.
//! F176 on the start button. F237: each kill was written to the next monster's
//! count, so the hunt could not be finished.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KRENAHT: i32 = 34237;
const KEKROPUS: i32 = 34222;
const MIMILLION_BATHUS: i32 = 26138;
const MIMILLION_CARCASS: i32 = 26139;
const MIMILLION_KSHANA: i32 = 26140;
const MIMIR: i32 = 26137;
const DELTA_BATHUS: i32 = 23774;
const DELTA_CARCASS: i32 = 23775;
const DELTA_KSHANA: i32 = 23776;
const SPELLBOOK_GRIFFIN: i32 = 47151;
const RUNE_STONE: i32 = 39738;
const MIN_LEVEL: i32 = 100;

const DELTAS_NEEDED: i32 = 200;
const MIMILLIONS: [i32; 3] = [MIMILLION_BATHUS, MIMILLION_CARCASS, MIMILLION_KSHANA];
const DELTAS: [i32; 3] = [DELTA_BATHUS, DELTA_CARCASS, DELTA_KSHANA];
/// What is hunted at the quest's step, how many of each, and the step after.
fn hunt(ctx: &QuestCtx) -> Option<(&'static [i32], i32, i32)> {
    match ctx.cond() {
        1 => Some((&MIMILLIONS, 1, 2)),
        3 => Some((&[MIMIR], 1, 4)),
        4 => Some((&DELTAS, DELTAS_NEEDED, 5)),
        _ => None,
    }
}
pub struct Q10853ToWeakenTheGiants;

impl QuestScript for Q10853ToWeakenTheGiants {
    fn id(&self) -> i32 {
        10853
    }

    fn name(&self) -> &'static str {
        "Q10853_ToWeakenTheGiants"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10853_ToWeakenTheGiants"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KRENAHT]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KRENAHT, KEKROPUS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            MIMILLION_BATHUS,
            MIMILLION_CARCASS,
            MIMILLION_KSHANA,
            MIMIR,
            DELTA_BATHUS,
            DELTA_CARCASS,
            DELTA_KSHANA,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.faction_level(Faction::GiantTrackers) < 6 {
            Some("giantchaser_officer_q10853_03.htm".to_string())
        } else if ctx.player_level() < MIN_LEVEL {
            Some("giantchaser_officer_q10853_02.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "giantchaser_officer_q10853_04.htm" | "giantchaser_officer_q10853_05.htm" => {}
            "giantchaser_officer_q10853_06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "leader_kekrops_q10853_02.htm" if ctx.is_cond(6) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest(false, true);
                ctx.give_items(SPELLBOOK_GRIFFIN, 1);
                ctx.give_items(RUNE_STONE, 25);
                ctx.add_exp_and_sp(3_364_697_600, 265_771_800);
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
            (KRENAHT, _) if ctx.is_created() => "giantchaser_officer_q10853_01.htm",
            (KRENAHT, 1) if ctx.is_started() => "giantchaser_officer_q10853_07.htm",
            (KRENAHT, 2) if ctx.is_started() => {
                ctx.set_cond(3, true);
                "giantchaser_officer_q10853_08.htm"
            }
            (KRENAHT, 3) if ctx.is_started() => "giantchaser_officer_q10853_09.htm",
            (KRENAHT, 4) if ctx.is_started() => "giantchaser_officer_q10853_10.htm",
            (KRENAHT, 5) if ctx.is_started() => {
                ctx.set_cond(6, true);
                "giantchaser_officer_q10853_11.htm"
            }
            (KRENAHT, 6) if ctx.is_started() => "giantchaser_officer_q10853_12.htm",
            (KEKROPUS, 6) if ctx.is_started() => "leader_kekrops_q10853_01.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        let Some((mobs, needed, next)) = hunt(ctx) else {
            return;
        };
        if !mobs.contains(&ctx.npc_id) {
            return;
        }
        let key = ctx.npc_id.to_string();
        let killed = ctx.get_int(&key);
        if killed >= needed {
            return;
        }
        ctx.set_var(&key, (killed + 1).to_string());
        // Java sends the list once a kill, from `onKill`. The kill dispatch's
        // tail sends it while the step lasts, so only the step's last kill
        // sends its own: after the `cond` write's (now empty) list, so the
        // full count is the one the tracker keeps, as in Java.
        if mobs
            .iter()
            .all(|mob| ctx.get_int(&mob.to_string()) >= needed)
        {
            let log = self.npc_log_list(ctx);
            ctx.set_cond(next, true);
            ctx.send_npc_log(&log);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        hunt(ctx).map_or_else(Vec::new, |(mobs, ..)| {
            mobs.iter()
                .map(|&mob| (mob, false, ctx.get_int(&mob.to_string())))
                .collect()
        })
    }
}
