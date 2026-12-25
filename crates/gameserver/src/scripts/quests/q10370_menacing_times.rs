//! Menacing Times (10370) — port of
//! `dist/game/data/scripts/quests/Q10370_MenacingTimes/`: a fourth-class
//! player of 76–81 is sent by the master of their own race to Andrei in
//! Goddard, and on to Gerkenshtein, who wants thirty Remnant Ashes from the
//! scarabs, ants and shrine guards. F176: the start buttons check nothing;
//! the port checks level, race and class. F200: Andrei's and Gerkenshtein's
//! buttons moved the quest on from any step, so a player could go from the
//! master straight to the ashes; the port takes each from its own step.
//! Round 7b: Gerkenshtein's step goes through cond 0, as Java's does.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10370_MenacingTimes";

/// The six masters who start it, with the race each one takes.
const MASTERS: [(i32, i32); 6] = [
    (30857, 0), // Orven, Human
    (30856, 1), // Winonin, Elf
    (30862, 2), // Oltran, Dark Elf
    (30865, 3), // Ladanza, Orc
    (30847, 4), // Ferris, Dwarf
    (32221, 5), // Brome, Kamael
];
const START_NPCS: [i32; 6] = [30857, 30856, 30862, 30865, 30847, 32221];
const TALK_NPCS: [i32; 8] = [
    30857,
    30856,
    30862,
    30865,
    30847,
    32221,
    ANDREI,
    GERKENSHTEIN,
];
const ANDREI: i32 = 31292;
const GERKENSHTEIN: i32 = 33648;
const MONSTERS: [i32; 6] = [
    21646, // Grave Scarab
    21647, // Scavenger Scarab
    21648, // Grave Ant
    21649, // Scavenger Ant
    21650, // Shrine Knight
    21651, // Shrine Royal Guard
];
const REMNANT_ASHES: i32 = 34765;
const MIN_LEVEL: i32 = 76;
const MAX_LEVEL: i32 = 81;

/// Whether the player is of `master`'s race and in the fourth class.
fn welcome_at(ctx: &QuestCtx, master: i32) -> bool {
    MASTERS
        .iter()
        .any(|&(id, race)| id == master && ctx.player_race() == race)
        && ctx.is_in_category("FOURTH_CLASS_GROUP")
}

pub struct Q10370MenacingTimes;

impl QuestScript for Q10370MenacingTimes {
    fn id(&self) -> i32 {
        10370
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10370_MenacingTimes"
    }
    fn start_npcs(&self) -> &[i32] {
        &START_NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn quest_items(&self) -> &[i32] {
        &[REMNANT_ASHES]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "no_level.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let master = event
            .split_once('-')
            .and_then(|(npc, _)| npc.parse::<i32>().ok())
            .filter(|id| START_NPCS.contains(id));
        match event {
            "31292-02.html" => {}
            "31292-03.html" if ctx.is_started() && ctx.is_cond(1) => ctx.set_cond(2, true),
            "33648-02.html" if ctx.is_started() && ctx.is_cond(2) => {
                // Through 0, as Java does: the quest log's step flags
                // (`__compltdStateFlags`) come from that jump.
                ctx.set_cond(0, false);
                ctx.set_cond(3, true);
            }
            _ if master.is_some() && event.ends_with("-02.htm") => {}
            _ if master.is_some() && event.ends_with("-03.htm") => {
                if !ctx.is_created()
                    || self.start_condition_html(ctx).is_some()
                    || !welcome_at(ctx, master?)
                {
                    return None;
                }
                ctx.start_quest();
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let page = if ctx.is_created() {
            if START_NPCS.contains(&npc) {
                Some(if welcome_at(ctx, npc) {
                    format!("{npc}-01.htm")
                } else {
                    "noRace.htm".to_string()
                })
            } else {
                None
            }
        } else if ctx.is_started() {
            match npc {
                ANDREI if ctx.is_cond(1) => Some("31292-01.html".to_string()),
                ANDREI if ctx.cond() > 1 => Some("31292-04.html".to_string()),
                GERKENSHTEIN if ctx.is_cond(2) => Some("33648-01.html".to_string()),
                GERKENSHTEIN if ctx.is_cond(3) => Some("33648-03.html".to_string()),
                GERKENSHTEIN if ctx.is_cond(4) => {
                    ctx.take_items(REMNANT_ASHES, -1);
                    ctx.add_exp_and_sp(22451400, 5388);
                    ctx.give_items(57, 479620);
                    ctx.exit_quest(false, true);
                    Some("33648-04.html".to_string())
                }
                _ => None,
            }
        } else {
            match npc {
                ANDREI => Some("31292-05.html".to_string()),
                GERKENSHTEIN => Some("33648-05.html".to_string()),
                _ => None,
            }
        };
        Some(page.unwrap_or_else(|| ctx.no_quest_html()))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs()
            && ctx.is_started()
            && ctx.is_cond(3)
            && ctx.give_item_randomly(REMNANT_ASHES, 1, 30, 0.15, true)
        {
            ctx.set_cond(4, true);
        }
    }
}
