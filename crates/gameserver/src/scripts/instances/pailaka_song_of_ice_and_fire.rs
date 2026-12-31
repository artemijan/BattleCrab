//! Pailaka - Song of Ice and Fire (instance 43) — port of
//! `dist/game/data/scripts/instances/PailakaSongOfIceAndFire/`: the Forgotten
//! Temple of quest 128. Bottles and braziers break at a blow and leave what
//! they held, Bloom comes and goes from sight, Gargos laughs.
//!
//! F245: whoever sent the button's bypass got in without the quest, and the
//! page said so even to those refused.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;

const TEMPLATE: i32 = 43;
const QUEST: &str = "Q00128_PailakaSongOfIceAndFire";

const ADLER: i32 = 32497;
const GARGOS: i32 = 18607;
const BLOOM: i32 = 18616;
const BOTTLE: i32 = 32492;
const BRAZIER: i32 = 32493;

const FIRE_ENHANCER: i32 = 13040;
const WATER_ENHANCER: i32 = 13041;
const SHIELD_POTION: i32 = 13032;
const HEAL_POTION: i32 = 13033;

/// The temple's floor; whoever leaves it goes back to the entrance.
const TEMPLE: i32 = 20108;
const ENTRANCE: (i32, i32, i32) = (-52875, 188_232, -4696);

const NPC_SHOUT: i32 = 23;
const OHH_OH_OH: i32 = 1_800_209;

pub struct PailakaSongOfIceAndFire;

impl QuestScript for PailakaSongOfIceAndFire {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "PailakaSongOfIceAndFire"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PailakaSongOfIceAndFire"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADLER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADLER]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BOTTLE, BRAZIER]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[TEMPLE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[BLOOM]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BLOOM]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[GARGOS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "enter" || ctx.npc_id != ADLER || !ctx.with_other_quest(QUEST, on_quest)? {
            return None;
        }
        ctx.enter_instance(TEMPLATE)?;
        Some("32497-01.html".to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "GARGOS_LAUGH" => ctx.npc_say_typed(npc, NPC_SHOUT, OHH_OH_OH),
            "TELEPORT" => {
                let world = ctx.player_instance();
                if ctx.instance_template(world) == TEMPLATE {
                    ctx.teleport_to(ENTRANCE.0, ENTRANCE.1, ENTRANCE.2);
                }
            }
            "DELETE" => ctx.delete_npc(),
            "BLOOM_TIMER" => {
                let minutes = 2 + ctx.roll(3).to_u64();
                ctx.add_timer("BLOOM_TIMER2", minutes * 60_000, npc, 0);
            }
            "BLOOM_TIMER2" => {
                let hidden = ctx.npc_is_invisible(npc);
                ctx.npc_set_invisible(npc, !hidden);
                ctx.add_timer("BLOOM_TIMER", 5000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.attack_damage() <= 0.0 || ctx.npc_script_value() != 0 {
            return;
        }
        ctx.set_npc_script_value(1);
        let (item, most) = match ctx.roll(6) {
            0 if ctx.npc_id == BOTTLE => (WATER_ENHANCER, 6),
            1 if ctx.npc_id == BRAZIER => (FIRE_ENHANCER, 6),
            0 | 1 => (0, 0),
            2 | 3 => (SHIELD_POTION, 10),
            _ => (HEAL_POTION, 10),
        };
        if item != 0 {
            let count = i64::from(1 + ctx.roll(most));
            ctx.drop_item_from_npc(item, count);
        }
        let npc = ctx.npc;
        ctx.add_timer("DELETE", 3000, npc, 0);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let item = *ctx.pick(&[SHIELD_POTION, HEAL_POTION]);
        let count = i64::from(1 + ctx.roll(7));
        ctx.drop_item_from_npc(item, count);
    }

    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        send_back(ctx, creature, TEMPLATE);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if creature == ctx.player && ctx.npc_script_value() == 0 {
            ctx.set_npc_script_value(1);
            let npc = ctx.npc;
            ctx.add_timer("GARGOS_LAUGH", 1000, npc, 0);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_set_invisible(ctx.npc, true);
        ctx.add_timer("BLOOM_TIMER", 1000, ctx.npc, 0);
    }
}

/// The player has this quest under way.
pub(in crate::scripts) fn on_quest(quest: &mut QuestCtx) -> bool {
    quest.has_qs() && quest.is_started()
}

/// A player who strayed where they should not be in the instance is due at
/// its entrance in a second (`TELEPORT`).
pub(in crate::scripts) fn send_back(ctx: &mut QuestCtx, player: i32, template: i32) {
    let strayed = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&player)
        .is_some_and(|p| !p.teleporting);
    let world = crate::game_loop::helpers::instance_of(ctx.world, player);
    if strayed && !ctx.is_oid_dead(player) && ctx.instance_template(world) == template {
        ctx.add_timer("TELEPORT", 1000, 0, player);
    }
}
