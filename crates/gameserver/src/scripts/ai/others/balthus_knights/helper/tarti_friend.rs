//! Tarti (34365) at the player's side in the Hatchling Nest (269), the
//! Hatchling Cage (270) and Antharas' Nest (271) — port of
//! `dist/game/data/scripts/ai/others/BalthusKnights/Helper/TartiFriend/`.
//!
//! F253: Tarti's third line in the nest and the second in the cage were never
//! heard, the dice going from nothing. The spell was cast from wherever Tarti
//! stood, and stopped them on their way to the target.

use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::balthus_knights::antharas_nest::{
    ANTHARAS_TRANSFORM, TARTI_FIGHTS, TARTI_PART, TARTI_SPEAKS, TEMPLATE_ID as ANTHARAS_NEST,
    cast_at, dragon, stay_near, voice,
};
use crate::scripts::instances::balthus_knights::hatchling_nests::{CAGE, NEST};

const TARTI: i32 = 34365;
const HYDRO_ATTACK: i32 = 32131;

/// "Who'll be surprised the most if we become the Balthus Knights?" and two more.
const NEST_LINES: i32 = 1_717_915;
/// "It looks just like the hatchling we saw before, doesn't it?" and one more.
const CAGE_LINES: i32 = 1_717_918;
const I_LL_PROTECT_YOU: i32 = 1_717_920;
const COULD_POLYMORPH: i32 = 1_717_921;
const SAW_POLYMORPH: &str = "tartiSaw";

pub struct TartiFriend;

impl QuestScript for TartiFriend {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "TartiFriend"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others/BalthusKnights/Helper/TartiFriend"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[TARTI]
    }

    fn damage_received_npcs(&self) -> &[i32] {
        &[24089, 24090, 24091, 24097]
    }

    fn instance_templates(&self) -> &[i32] {
        &[NEST, CAGE, ANTHARAS_NEST]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("tarti_friend_tu001.htm".to_string())
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        let Some(tarti) = ctx.instance_npc(instance_id, TARTI).filter(|_| first_enter) else {
            return;
        };
        ctx.npc_set_invul(tarti, true);
        ctx.add_timer("CHECK", 6000, tarti, 0);
        if ctx.instance_template(instance_id) != ANTHARAS_NEST {
            ctx.add_timer("TALK", 18000, tarti, 0);
        }
    }

    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        let template = ctx.instance_template(world);
        if attacker != ctx.player || !self.instance_templates().contains(&template) {
            return None;
        }
        if template == ANTHARAS_NEST && ctx.instance_status(world) == 3 {
            return None;
        }
        let tarti = ctx.instance_npc(world, TARTI)?;
        cast_at(ctx, tarti, npc, HYDRO_ATTACK);
        if template == ANTHARAS_NEST && ctx.instance_param(world, TARTI_SPEAKS) == 1 {
            ctx.set_instance_param(world, TARTI_SPEAKS, 0);
            ctx.npc_say_of(tarti, I_LL_PROTECT_YOU);
            voice(ctx, world, "tarti_ep50_battle_6");
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (tarti, world) = (ctx.npc, ctx.npc_instance());
        match event {
            "CHECK" => {
                ctx.add_timer("CHECK", 3000, tarti, 0);
                match ctx.instance_param(world, TARTI_PART) {
                    0 => {
                        if let Some(player) = ctx.instance_first_player(world) {
                            stay_near(ctx, tarti, player, 200.0, 800.0, (-10, 50));
                        }
                    }
                    TARTI_FIGHTS => {
                        let Some(dragon) = dragon(ctx, world) else {
                            return;
                        };
                        if npc_id_of(ctx.world, dragon) == Some(ANTHARAS_TRANSFORM)
                            && ctx.instance_param(world, SAW_POLYMORPH) == 0
                        {
                            ctx.set_instance_param(world, SAW_POLYMORPH, 1);
                            ctx.npc_say_of(tarti, COULD_POLYMORPH);
                            voice(ctx, world, "tarti_ep50_battle_7");
                        }
                        cast_at(ctx, tarti, dragon, HYDRO_ATTACK);
                    }
                    _ => {}
                }
            }
            "TALK" => {
                ctx.add_timer("TALK", 15000, tarti, 0);
                let (lines, count, first) = if ctx.instance_template(world) == NEST {
                    (NEST_LINES, 3, 1)
                } else {
                    (CAGE_LINES, 2, 4)
                };
                let n = ctx.roll(count);
                ctx.npc_say_of(tarti, lines + n);
                voice(ctx, world, &format!("tarti_ep50_battle_{}", first + n));
            }
            _ => {}
        }
    }
}
