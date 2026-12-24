//! Building Up Strength (846) — port of
//! `dist/game/data/scripts/quests/Q00846_BuildingUpStrength/`: The Embryo's
//! captives of the Raiders' Crossroads set free for Dinford: two to six of
//! each of the five kinds, daily, from 101 after "Bloody Battle - Rescue the
//! Smiths", with the Kingdom's Royal Guards' trust; an amity token doubles the
//! pay. F176 on the start button. F237: the captives have no page in the
//! datapack, so nobody could free them: talking to one does it now; the count
//! was read under other names than it was written; and the boxes were the
//! Giant Trackers'. The weekly request (840) it reports to is an empty shell
//! in Java.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const DINFORD: i32 = 34236;
const CAPTIVE_MINER: i32 = 34247;
const CAPTIVE_SCOUT: i32 = 34249;
const CAPTIVE_CHEF: i32 = 34251;
const CAPTIVE_WIZARD: i32 = 34253;
const CAPTIVE_CITIZEN: i32 = 34255;
const FACTION_AMITY_TOKEN: i32 = 48030;
const MIN_LEVEL: i32 = 101;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::KingdomRoyalGuards)
}
fn page(number: &str) -> String {
    format!("roayl_quartermaster_q0846_{number}.htm")
}
/// The choice of missions on page `number`, by what the player may take.
fn missions(ctx: &QuestCtx, number: &str) -> String {
    let tier = match trust(ctx) {
        ..7 => "",
        7..9 => "a",
        _ => "b",
    };
    page(&format!("{number}{tier}"))
}
/// The captives, and their lines in the quest window.
const CAPTIVES: [(i32, i32); 5] = [
    (CAPTIVE_MINER, 84605),
    (CAPTIVE_SCOUT, 84606),
    (CAPTIVE_CHEF, 84607),
    (CAPTIVE_WIZARD, 84608),
    (CAPTIVE_CITIZEN, 84609),
];
const SUPPLY_BOX_BASIC: i32 = 47175;
const SUPPLY_BOX_INTERMEDIATE: i32 = 47176;
const SUPPLY_BOX_ADVANCED: i32 = 47177;
const FREED_MS: u64 = 180_000;
pub struct Q00846BuildingUpStrength;

impl QuestScript for Q00846BuildingUpStrength {
    fn id(&self) -> i32 {
        846
    }

    fn name(&self) -> &'static str {
        "Q00846_BuildingUpStrength"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00846_BuildingUpStrength"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[
            CAPTIVE_MINER,
            CAPTIVE_SCOUT,
            CAPTIVE_CHEF,
            CAPTIVE_WIZARD,
            CAPTIVE_CITIZEN,
        ]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[DINFORD]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("roayl_quartermaster_q0846_02.htm".to_string())
        } else if ctx.faction_level(Faction::KingdomRoyalGuards) < 3 {
            Some("roayl_quartermaster_q0846_02a.htm".to_string())
        } else if !ctx.other_quest_completed("Q10845_BloodyBattleRescueTheSmiths") {
            Some("roayl_quartermaster_q0846_02.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "roayl_quartermaster_q0846_07.htm" | "roayl_quartermaster_q0846_07a.htm" => {}
            "quest_accept" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(missions(ctx, "05"));
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "roayl_quartermaster_q0846_01.htm",
            (_, 1) if ctx.is_started() => {
                return Some(missions(ctx, "06"));
            }
            (_, 2) if ctx.is_started() => "roayl_quartermaster_q0846_11.htm",
            (_, 3) if ctx.is_started() => "roayl_quartermaster_q0846_11a.htm",
            (_, 4) if ctx.is_started() => "roayl_quartermaster_q0846_11b.htm",
            (_, 5) if ctx.is_started() => "roayl_quartermaster_q0846_12.htm",
            (_, 6) if ctx.is_started() => "roayl_quartermaster_q0846_12a.htm",
            (_, _) if ctx.is_started() => "roayl_quartermaster_q0846_12b.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !(2..=4).contains(&ctx.cond()) {
            return Vec::new();
        }
        CAPTIVES
            .iter()
            .map(|&(captive, line)| (line, true, ctx.get_int(&captive.to_string())))
            .collect()
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        let page = match reply {
            1 if ctx.is_created() => page("03"),
            2 if ctx.is_created() => page("04"),
            10 if ctx.is_cond(1) => missions(ctx, "08"),
            11 if ctx.is_cond(1) => page("09"),
            12 if ctx.is_cond(1) && trust(ctx) >= 7 => page("09a"),
            13 if ctx.is_cond(1) && trust(ctx) >= 9 => page("09b"),
            21 if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                page("10")
            }
            22 if ctx.is_cond(1) && trust(ctx) >= 7 => {
                ctx.set_cond(3, true);
                page("10a")
            }
            23 if ctx.is_cond(1) && trust(ctx) >= 9 => {
                ctx.set_cond(4, true);
                page("10b")
            }
            // Java pays at the cond alone, with no level check.
            3101 | 3102 | 3201 | 3202 | 3301 | 3302 if ctx.cond() == reply / 100 - 30 + 4 => {
                let size = reply / 100 - 30;
                let tier = ["", "a", "b"][size as usize - 1];
                let doubled = reply % 100 == 2;
                if doubled && !ctx.take_items(FACTION_AMITY_TOKEN, 1) {
                    page(&format!("14{tier}"))
                } else {
                    ctx.exit_quest_type(QuestType::Daily, true);
                    let times = if doubled { 2 } else { 1 };
                    let prize = match size {
                        1 => SUPPLY_BOX_BASIC,
                        2 => SUPPLY_BOX_INTERMEDIATE,
                        _ => SUPPLY_BOX_ADVANCED,
                    };
                    ctx.give_items(prize, 1);
                    ctx.add_exp_and_sp(
                        7_262_301_690 * i64::from(size * times),
                        17_429_400 * i64::from(size * times),
                    );
                    ctx.add_faction_points(Faction::KingdomRoyalGuards, 100 * size * times);
                    page(&format!("13{tier}"))
                }
            }
            _ => return,
        };
        ctx.show_html_file(&page);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let cond = ctx.cond();
        if !ctx.has_qs() || !(2..=4).contains(&cond) {
            return None;
        }
        let needed = (cond - 1) * 2;
        let captive = ctx.npc_id.to_string();
        let freed = ctx.get_int(&captive);
        if freed >= needed {
            return None;
        }
        ctx.set_var(&captive, (freed + 1).to_string());
        if CAPTIVES
            .iter()
            .all(|(id, _)| ctx.get_int(&id.to_string()) >= needed)
        {
            ctx.set_cond(cond + 3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        let (npc, free_id) = (ctx.npc, ctx.npc_id + 1);
        let spot = ctx.npc_location(npc);
        let player = ctx.player;
        ctx.npc_do_die(npc, player);
        if let Some(spot) = spot {
            ctx.add_spawn(free_id, spot, false, FREED_MS, 0);
        }
        None
    }
}
