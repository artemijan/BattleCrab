//! Secret Teleport (10857) — port of
//! `dist/game/data/scripts/quests/Q10857_SecretTeleport/`: twenty pieces of
//! the Superion's map for Histy, once, from 102 after "Superion Appears" for
//! those the Giant Trackers trust. F176 on the start button. F237: as 10856, a
//! finished quest was wiped at the next visit.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const KEKROPUS: i32 = 34222;
const HISTIE: i32 = 34243;
const MONSTERS: [i32; 10] = [
    23774, 23775, 23776, 23777, 23778, 23779, 23780, 23781, 23782, 23783,
];
const MIN_LEVEL: i32 = 102;
const SUPERION_MAP_PIECE: i32 = 47191;
const GIANTS_ENERGY: i32 = 35563;

pub struct Q10857SecretTeleport;

impl QuestScript for Q10857SecretTeleport {
    fn id(&self) -> i32 {
        10857
    }

    fn name(&self) -> &'static str {
        "Q10857_SecretTeleport"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10857_SecretTeleport"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS, HISTIE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[SUPERION_MAP_PIECE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || ctx.faction_level(Faction::GiantTrackers) < 3
            || !ctx.other_quest_completed("Q10856_SuperionAppears"))
        .then(|| "34222-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34222-02.htm" | "34222-03.htm" | "34222-05.htm" | "34243-02.htm" => {}
            "34222-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34243-03.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "teleport" if ctx.is_started() => {
                ctx.teleport_to(79827, 152588, 2309);
                return None;
            }
            "34243-05.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(17_777_142_360, 42_664_860);
                ctx.give_items(GIANTS_ENERGY, 1);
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
            (KEKROPUS, _) if ctx.is_created() => "34222-01.htm",
            (KEKROPUS, 1) if ctx.is_started() => "34222-04.htm",
            (HISTIE, 1) if ctx.is_started() => "34243-01.htm",
            (HISTIE, 2) if ctx.is_started() => "34243-03.htm",
            (HISTIE, 3) if ctx.is_started() => "34243-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(2, 3) {
            return;
        }
        // Java's `giveItemRandomly(killer, …)` overload passes no NPC: a
        // champion brings no bonus. (Java hands the piece to the killer
        // whoever was picked; it goes to the member picked.)
        if ctx.give_item_randomly_without_npc(SUPERION_MAP_PIECE, 1, 20, 0.9, true) {
            ctx.set_cond(3, true);
        }
    }
}
