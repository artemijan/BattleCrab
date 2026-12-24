//! Looking For The Blackbird Clan Member (10837) — port of
//! `dist/game/data/scripts/quests/Q10837_LookingForTheBlackbirdClanMember/`: a
//! captain and two kinds of soldiers of Atelia Fortress, for Glenkinchie's
//! report, once, from 101 with the Blackbird seal in the bag. F176 on the
//! start button. F237: the last button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ADOLF: i32 = 34058;
const GLENKINCHIE: i32 = 34063;
const FORTRESS_GUARDIAN_CAPTAIN: i32 = 23506;
const FORTRESS_RAIDER: i32 = 23505;
const ATELIA_PASSIONATE_SOLDIER: i32 = 23507;
const BLACKBIRD_REPORT_GLENKINCHIE: i32 = 46134;
const BLACKBIRD_SEAL: i32 = 46132;
const MIN_LEVEL: i32 = 101;

const HUNT: [(i32, i32); 3] = [
    (FORTRESS_GUARDIAN_CAPTAIN, 40),
    (FORTRESS_RAIDER, 60),
    (ATELIA_PASSIONATE_SOLDIER, 60),
];
pub struct Q10837LookingForTheBlackbirdClanMember;

impl QuestScript for Q10837LookingForTheBlackbirdClanMember {
    fn id(&self) -> i32 {
        10837
    }

    fn name(&self) -> &'static str {
        "Q10837_LookingForTheBlackbirdClanMember"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10837_LookingForTheBlackbirdClanMember"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ADOLF]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ADOLF, GLENKINCHIE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            FORTRESS_GUARDIAN_CAPTAIN,
            FORTRESS_RAIDER,
            ATELIA_PASSIONATE_SOLDIER,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("34058-00.htm".to_string())
        } else if !(ctx.quest_items_count(BLACKBIRD_SEAL) > 0) {
            Some("34058-06.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34058-02.htm" | "34058-03.htm" => {}
            "34058-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34063-02.html" if ctx.is_cond(2) => {
                ctx.give_items(BLACKBIRD_REPORT_GLENKINCHIE, 1);
                ctx.add_exp_and_sp(9_683_068_920, 23_239_200);
                ctx.exit_quest(false, true);
                ctx.forward_script_event("Q10836_DisappearedClanMember", "REPORT");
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
            (ADOLF, _) if ctx.is_created() => "34058-01.htm",
            (ADOLF, _) if ctx.is_started() => "34058-05.html",
            (GLENKINCHIE, 1) if ctx.is_started() => "34063-00.html",
            (GLENKINCHIE, 2) if ctx.is_started() => "34063-01.html",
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
        let Some(&(mob, needed)) = HUNT.iter().find(|(mob, _)| *mob == ctx.npc_id) else {
            return;
        };
        let killed = ctx.get_int(&mob.to_string());
        if killed >= needed {
            return;
        }
        ctx.set_var(&mob.to_string(), (killed + 1).to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.send_npc_log_list();
        if HUNT
            .iter()
            .all(|&(mob, needed)| ctx.get_int(&mob.to_string()) >= needed)
        {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        HUNT.iter()
            .map(|&(mob, _)| (mob, false, ctx.get_int(&mob.to_string())))
            .collect()
    }
}
