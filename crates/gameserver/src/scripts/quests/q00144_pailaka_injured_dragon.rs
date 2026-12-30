//! Pailaka - Injured Dragon (144) — port of
//! `dist/game/data/scripts/quests/Q00144_PailakaInjuredDragon/`: Latana's
//! death for the shaman of the Ketra, with a spear his officer makes stronger
//! and five of his blessings; once, between 73 and 77. F176 on the start
//! button. F237: the officer gave his blessings by a number the client sends,
//! and the last of them crashed.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KETRA_ORC_SHAMAN: i32 = 32499;
const KETRA_ORC_SUPPORTER: i32 = 32502;
const KETRA_ORC_INTELLIGENCE_OFFICIER: i32 = 32509;
const KETRA_ORC_SUPPORTER_2: i32 = 32512;
const LATANA: i32 = 18660;
const SPEAR_OF_SILENOS: i32 = 13052;
const SPEAR_OF_SILENOS_REINFORCED: i32 = 13053;
const SPEAR_OF_SILENOS_COMPLETED: i32 = 13054;
const WEAPON_UPGRADE_STAGE_1: i32 = 13056;
const WEAPON_UPGRADE_STAGE_2: i32 = 13057;
const PAILAKA_INSTANT_SHIELD: i32 = 13032;
const QUICK_HEALING_POTION: i32 = 13033;
const SCROLL_OF_ESCAPE: i32 = 736;
const PAILAKA_SHIRT: (i32, i64) = (13296, 1);
const MIN_LEVEL: i32 = 73;
const MAX_LEVEL: i32 = 77;

/// `Instance.finishInstance()`: the configured time to leave.
const FINISH_MIN: i32 = 5;
/// The NPC versions (43xx) of the buffs this server made self-only.
const BUFFS: [(i32, i32); 12] = [
    (1086, 2),
    (4342, 2),
    (4356, 3),
    (1085, 3),
    (1078, 6),
    (4345, 3),
    (1240, 3),
    (4359, 3),
    (4360, 3),
    (1062, 2),
    (1268, 4),
    (4347, 6),
];
const MAX_BUFFS: i32 = 5;
/// Round 22: once the officer is spent (script value 1) a buff button does
/// nothing and shows no page, as in Java.
fn bless(ctx: &mut QuestCtx, event: &str) -> Option<&'static str> {
    if ctx.npc_script_value() != 0 {
        return None;
    }
    let given = ctx.npc_var_int("buff_count");
    if given >= MAX_BUFFS {
        ctx.set_npc_script_value(1);
        return Some("32509-07.html");
    }
    let wanted = event
        .split_whitespace()
        .nth(1)
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0);
    let (skill, level) = BUFFS[wanted.min(BUFFS.len() - 1)];
    let (npc, player) = (ctx.npc, ctx.player);
    ctx.npc_cast(npc, player, skill, level);
    ctx.set_npc_var_int("buff_count", given + 1);
    if given + 1 >= MAX_BUFFS {
        ctx.set_npc_script_value(1);
        Some("32509-09.html")
    } else {
        Some("32509-10.html")
    }
}
pub struct Q00144PailakaInjuredDragon;

impl QuestScript for Q00144PailakaInjuredDragon {
    fn id(&self) -> i32 {
        144
    }

    fn name(&self) -> &'static str {
        "Q00144_PailakaInjuredDragon"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00144_PailakaInjuredDragon"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KETRA_ORC_SHAMAN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[
            KETRA_ORC_SHAMAN,
            KETRA_ORC_SUPPORTER,
            KETRA_ORC_INTELLIGENCE_OFFICIER,
        ]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[LATANA]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[KETRA_ORC_INTELLIGENCE_OFFICIER, KETRA_ORC_SUPPORTER_2]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            SPEAR_OF_SILENOS,
            SPEAR_OF_SILENOS_REINFORCED,
            SPEAR_OF_SILENOS_COMPLETED,
            WEAPON_UPGRADE_STAGE_1,
            WEAPON_UPGRADE_STAGE_2,
            PAILAKA_INSTANT_SHIELD,
            QUICK_HEALING_POTION,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("32499-03.html".to_string())
        } else if ctx.player_level() > MAX_LEVEL {
            Some("32499-04.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32499-05.html" | "32499-06.html" | "32499-07.html" | "32499-11.html"
            | "32502-02.html" | "32502-03.html" | "32502-04.html" | "32502-07.html" => {}
            "32499-08.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32502-05.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
                ctx.give_items(SPEAR_OF_SILENOS, 1);
            }
            "upgrade_weapon" => {
                let page = if ctx.quest_items_count(SPEAR_OF_SILENOS_COMPLETED) > 0 {
                    "32509-06.html"
                } else if ctx.quest_items_count(SPEAR_OF_SILENOS) > 0 {
                    if ctx.quest_items_count(WEAPON_UPGRADE_STAGE_1) > 0 {
                        ctx.take_items(SPEAR_OF_SILENOS, -1);
                        ctx.take_items(WEAPON_UPGRADE_STAGE_1, -1);
                        ctx.give_items(SPEAR_OF_SILENOS_REINFORCED, 1);
                        "32509-02.html"
                    } else {
                        "32509-05.html"
                    }
                } else if ctx.quest_items_count(SPEAR_OF_SILENOS_REINFORCED) > 0 {
                    if ctx.quest_items_count(WEAPON_UPGRADE_STAGE_2) > 0 {
                        ctx.take_items(SPEAR_OF_SILENOS_REINFORCED, -1);
                        ctx.take_items(WEAPON_UPGRADE_STAGE_2, -1);
                        ctx.give_items(SPEAR_OF_SILENOS_COMPLETED, 1);
                        // J, fixed: Java answers `32509-08.html` (the buff
                        // list); `32509-03.html` is the finished-spear page.
                        "32509-03.html"
                    } else {
                        "32509-04.html"
                    }
                } else {
                    "32509-01a.html"
                };
                return Some(page.to_string());
            }
            "ask_buff" => {
                let page = if ctx.npc_script_value() == 1 {
                    "32509-07.html"
                } else {
                    "32509-08.html"
                };
                return Some(page.to_string());
            }
            "32512-03.html" if ctx.is_cond(4) => {
                let instance = ctx.npc_instance();
                if instance > 0 {
                    ctx.finish_instance(instance, FINISH_MIN);
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(24_570_000, 5_896);
                ctx.give_adena(798_840, true);
                ctx.give_items(PAILAKA_SHIRT.0, PAILAKA_SHIRT.1);
                ctx.give_items(SCROLL_OF_ESCAPE, 1);
                ctx.exit_quest(false, true);
            }
            other if other.starts_with("buff") && ctx.npc_id == KETRA_ORC_INTELLIGENCE_OFFICIER => {
                return bless(ctx, other).map(str::to_string);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        // Round 22: every talk NPC answers a finished quest with the
        // shaman's page, as in Java.
        let shaman = ctx.npc_id == KETRA_ORC_SHAMAN;
        let page = if ctx.is_completed() {
            Some("32499-02.html")
        } else if ctx.is_created() {
            shaman.then_some("32499-01.html")
        } else if shaman {
            Some(if ctx.is_cond(1) {
                "32499-09.html"
            } else {
                "32499-10.html"
            })
        } else if ctx.npc_id == KETRA_ORC_SUPPORTER {
            Some(if ctx.is_cond(2) {
                "32502-01.html"
            } else {
                "32502-06.html"
            })
        } else {
            None
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(3) {
            ctx.set_cond(4, true);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.npc_id == KETRA_ORC_INTELLIGENCE_OFFICIER {
            "32509-01.html"
        } else if ctx.has_qs() && ctx.is_completed() {
            "32512-02.html"
        } else if ctx.has_qs() {
            "32512-01.html"
        } else {
            return None;
        };
        Some(page.to_string())
    }
}
