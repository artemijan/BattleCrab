//! Ice Queen's Castle, the prologue (instance template 137) — port of
//! `dist/game/data/scripts/ai/bosses/Freya/IceQueensCastle/`, the instance
//! of [`crate::scripts::quests::q10285_meeting_sirra`]: Jinia's soldiers fight Freya's Ice
//! Knights while Freya walks in; after three minutes she casts Eternal
//! Blizzard, the defeat plays, and the player is sent out with memo state 3.
//!
//! F207: Jinia let anyone of 82 in by a hand-made bypass, and the end set
//! memo state 3 and cond 10 on whatever state 10285 was in; the port asks
//! for memo state 2 at both. A Freya in the middle of another cast lost the
//! blizzard, and with it the way out; the port tries again a second later.
//! And she walked back to her spawn point as soon as she had arrived; here
//! she stays.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10285_meeting_sirra as q10285;

const FREYA: i32 = 18847;
const BATTALION_LEADER: i32 = 18848;
const LEGIONNAIRE: i32 = 18849;
const MERCENARY_ARCHER: i32 = 18926;
const ICE_KNIGHT: i32 = 22767;
const JINIA: i32 = 32781;
const FREYA_LOC: (i32, i32, i32) = (114730, -114805, -11200);
const ETERNAL_BLIZZARD: (i32, i32) = (6276, 1);
const TEMPLATE_ID: i32 = 137;
/// `Movie.SC_BOSS_FREYA_FORCED_DEFEAT`.
const SC_BOSS_FREYA_FORCED_DEFEAT: i32 = 21;

const S1_MAY_THE_PROTECTION_OF_THE_GODS_BE_UPON_YOU: i32 = 1801096;
const I_CAN_NO_LONGER_STAND_BY: i32 = 1801125;

pub struct IceQueensCastle;

/// 10285 is at the castle (memo state 2).
fn quest_is_here(ctx: &mut QuestCtx) -> bool {
    ctx.with_other_quest(q10285::QUEST_NAME, |qs| {
        qs.has_qs() && qs.is_started() && qs.is_memo_state(2)
    })
    .unwrap_or(false)
}

/// The in-context soldier turns on the Ice Knights.
fn attack_knights(ctx: &mut QuestCtx) {
    let soldier = ctx.npc;
    let world = ctx.npc_instance();
    // Java per knight: `setRunning`, `setIntention(ATTACK, mob)` (the last
    // knight seen wins), `addDamageHate(mob, 0, 999999)`.
    for knight in ctx.instance_alive_npcs(world, ICE_KNIGHT) {
        ctx.npc_attack_desire(soldier, knight);
        ctx.npc_add_damage_hate(soldier, knight, 0.0, 999_999.0);
    }
}

impl QuestScript for IceQueensCastle {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "IceQueensCastle"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Freya/IceQueensCastle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JINIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JINIA]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[FREYA]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[FREYA]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[BATTALION_LEADER, LEGIONNAIRE, MERCENARY_ARCHER]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_event(&self, _ctx: &mut QuestCtx, _event: &str) -> Option<String> {
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if quest_is_here(ctx) {
            ctx.enter_instance(TEMPLATE_ID);
        }
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let freya = ctx.npc;
        ctx.add_timer("TIMER_MOVING", 60_000, freya, 0);
        ctx.add_timer("TIMER_BLIZZARD", 180_000, freya, 0);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player == 0 || ctx.npc_script_value() != 0 {
            return;
        }
        ctx.set_npc_script_value(1);
        let name = ctx.player_name();
        let soldier = ctx.npc;
        crate::game_loop::npc::say::npc_say_param(
            ctx.world,
            soldier,
            S1_MAY_THE_PROTECTION_OF_THE_GODS_BE_UPON_YOU,
            Some(&name),
        );
        attack_knights(ctx);
        ctx.add_timer("ATTACK_KNIGHT", 5000, soldier, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if event != "TIMER_PC_LEAVE" && ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            "ATTACK_KNIGHT" => {
                attack_knights(ctx);
                ctx.add_timer("ATTACK_KNIGHT", 3000, npc, 0);
            }
            "TIMER_MOVING" => {
                // She is at home there now, or the idle AI walks her back.
                if let Some(freya) = ctx
                    .world
                    .objects
                    .get_component_mut::<data::model::npc::Npc>(&npc)
                {
                    freya.spawn_loc = FREYA_LOC;
                }
                ctx.npc_move_to(npc, FREYA_LOC);
            }
            "TIMER_BLIZZARD" => {
                ctx.npc_say(I_CAN_NO_LONGER_STAND_BY);
                self.on_timer_event(ctx, "CAST");
            }
            "CAST" => {
                if !ctx.npc_cast(npc, npc, ETERNAL_BLIZZARD.0, ETERNAL_BLIZZARD.1) {
                    ctx.add_timer("CAST", 1000, npc, 0);
                }
            }
            "TIMER_SCENE_21" => {
                let player = ctx.player;
                ctx.play_movie(player, SC_BOSS_FREYA_FORCED_DEFEAT);
                ctx.add_timer("TIMER_PC_LEAVE", 24_000, 0, player);
                ctx.delete_npc();
            }
            "TIMER_PC_LEAVE" => {
                let world = ctx.player_instance();
                if ctx.instance_template(world) != TEMPLATE_ID || !quest_is_here(ctx) {
                    return;
                }
                ctx.with_other_quest(q10285::QUEST_NAME, |qs| {
                    qs.set_memo_state(3);
                    qs.set_cond(10, true);
                });
                ctx.finish_instance(world, 0);
            }
            _ => {}
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let world = ctx.npc_instance();
        if skill_id != ETERNAL_BLIZZARD.0 || world == 0 {
            return;
        }
        if let Some(player) = ctx.instance_first_player(world) {
            let freya = ctx.npc;
            ctx.add_timer("TIMER_SCENE_21", 1000, freya, player);
        }
    }
}
