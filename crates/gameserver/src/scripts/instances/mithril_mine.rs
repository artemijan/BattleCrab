//! Mithril Mine (instance template 138) — port of
//! `dist/game/data/scripts/instances/MithrilMine/`, the instance of
//! [`crate::scripts::quests::q10284_acquisition_of_divine_sword`]: Krun and Tarun hand over
//! the antidote and send the player in; Kegor, fed it, faces five Mithril
//! Millipedes, blessing the player every 30 s. With all five dead (memo
//! state 3) he pays on the next talk; his death closes the mine.
//!
//! F207: only a millipede the player killed counted towards the five, so one
//! that fell to Kegor left the fight without an end. The port counts every
//! death.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10284_acquisition_of_divine_sword as q10284;

const KEGOR: i32 = 18846;
const MITHRIL_MILLIPEDE: i32 = 22766;
const KRUN: i32 = 32653;
const TARUN: i32 = 32654;
const BLESS_OF_SWORD: (i32, i32) = (6286, 1);
const TEMPLATE_ID: i32 = 138;

/// Kegor's script values: fed and fighting, then saved.
const FIGHTING: i32 = 1;
const SAVED: i32 = 2;
/// An `attackers` millipede's script value.
const ATTACKER: i32 = 1;
const ATTACKERS: i64 = 5;

const HOW_COULD_I_FALL_IN_A_PLACE_LIKE_THIS: i32 = 1_801_098;
const I_CAN_FINALLY_TAKE_A_BREATHER: i32 = 1_801_099;

pub struct MithrilMine;

/// 10284's memo state, 0 unless it is in progress.
fn memo(ctx: &mut QuestCtx) -> i32 {
    ctx.with_other_quest(q10284::QUEST_NAME, |qs| {
        if qs.has_qs() && qs.is_started() {
            qs.memo_state()
        } else {
            0
        }
    })
    .unwrap_or(0)
}

impl QuestScript for MithrilMine {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "MithrilMine"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MithrilMine"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TARUN, KRUN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TARUN, KRUN, KEGOR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KEGOR]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[KEGOR, MITHRIL_MILLIPEDE]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_event(&self, _ctx: &mut QuestCtx, _event: &str) -> Option<String> {
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if memo(ctx) != 2 {
            return None;
        }
        let has_potion = ctx.quest_items_count(q10284::COLD_RESISTANCE_POTION) > 0;
        if ctx.npc_id != KEGOR {
            if !has_potion {
                ctx.give_items(q10284::COLD_RESISTANCE_POTION, 1);
            }
            ctx.with_other_quest(q10284::QUEST_NAME, |qs| qs.set_cond(4, true));
            ctx.enter_instance(TEMPLATE_ID);
            return None;
        }
        if !has_potion || ctx.npc_script_value() != 0 {
            return None;
        }
        ctx.take_items(q10284::COLD_RESISTANCE_POTION, -1);
        ctx.with_other_quest(q10284::QUEST_NAME, |qs| qs.set_cond(5, true));
        ctx.set_npc_script_value(FIGHTING);
        let (kegor, player) = (ctx.npc, ctx.player);
        ctx.add_timer("TIMER", 3000, kegor, player);
        ctx.add_timer("BUFF", 3500, kegor, player);
        Some("18846-02.html".to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (kegor, player) = (ctx.npc, ctx.player);
        let world = ctx.npc_instance();
        if world == 0 {
            return;
        }
        match event {
            "TIMER" => {
                for npc in ctx.spawn_instance_group(world, "attackers") {
                    ctx.set_npc_script_value_of(npc, ATTACKER);
                    ctx.npc_set_running(npc);
                    ctx.npc_add_damage_hate(npc, kegor, 0.0, 999_999.0);
                }
            }
            "BUFF" => {
                if ctx.npc_script_value() == FIGHTING
                    && ctx.in_range_of_npc(player, 1000, true)
                    && !ctx.is_oid_dead(player)
                {
                    ctx.npc_cast(kegor, player, BLESS_OF_SWORD.0, BLESS_OF_SWORD.1);
                }
                // Java re-arms whatever the script value, until Kegor leaves
                // the world (`onDecay` stops his timers).
                if ctx.npc_location(kegor).is_some() {
                    ctx.add_timer("BUFF", 30_000, kegor, player);
                }
            }
            "FINISH" if !ctx.is_oid_dead(kegor) => {
                ctx.set_npc_script_value(SAVED);
                ctx.npc_follow_intention(kegor, player);
                ctx.npc_say(I_CAN_FINALLY_TAKE_A_BREATHER);
            }
            _ => {}
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match memo(ctx) {
            2 if ctx.npc_script_value() == 0 => "18846.html",
            2 => "18846-01.html",
            3 => {
                let world = ctx.player_instance();
                if world != 0 {
                    ctx.finish_instance(world, 0);
                }
                ctx.with_other_quest(q10284::QUEST_NAME, q10284::reward);
                "18846-03.html"
            }
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        if world == 0 || ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        if ctx.npc_id == KEGOR {
            ctx.npc_say(HOW_COULD_I_FALL_IN_A_PLACE_LIKE_THIS);
            ctx.finish_instance(world, 1);
            return;
        }
        if ctx.npc_script_value() != ATTACKER {
            return;
        }
        let count = ctx.instance_param(world, "count") + 1;
        ctx.set_instance_param(world, "count", count);
        if count < ATTACKERS {
            return;
        }
        let Some(player) = ctx.instance_first_player(world) else {
            return;
        };
        ctx.retarget(player);
        if memo(ctx) != 2 {
            return;
        }
        ctx.with_other_quest(q10284::QUEST_NAME, |qs| {
            qs.set_memo_state(3);
            qs.set_cond(6, true);
        });
        if let Some(kegor) = ctx.instance_npc(world, KEGOR) {
            ctx.cancel_timer("BUFF", kegor, player);
            ctx.add_timer("FINISH", 3000, kegor, player);
        }
        let delay = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, delay);
    }
}
