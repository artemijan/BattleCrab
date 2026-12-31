//! `ai/areas/DenOfEvil` — the Ragna Orc scripts. The zone's `DenOfEvil.java`
//! itself (Kasha's Eye grid + effect-zone curse) is `@Disabled` on this dist
//! and its eyes (18812–18814) have no spawns, so only the orcs are live
//! content.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::item_data::ADENA_ID;

const RAGNA_ORC_COMMANDER: i32 = 22694;
const RAGNA_ORC_SEER: i32 = 22697;
const RAGNA_ORC_HERO: i32 = 22693;

/// The three leaders pick their escort at spawn from named `<minions>`
/// groups — the generic escort path only spawns the default `"Privates"`.
pub struct RagnaOrcLeaders;

impl QuestScript for RagnaOrcLeaders {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RagnaOrcLeaders"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DenOfEvil"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[RAGNA_ORC_COMMANDER, RAGNA_ORC_SEER, RAGNA_ORC_HERO]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        match ctx.npc_id {
            RAGNA_ORC_COMMANDER => {
                crate::game_loop::npc::minions::spawn_minion_group(ctx.world, npc, "Privates1");
                let second = if ctx.roll(2) == 0 {
                    "Privates2"
                } else {
                    "Privates3"
                };
                crate::game_loop::npc::minions::spawn_minion_group(ctx.world, npc, second);
            }
            RAGNA_ORC_SEER => {
                // `"Privates" + getRandom(1, 2)`.
                let group = if ctx.roll(2) == 0 {
                    "Privates1"
                } else {
                    "Privates2"
                };
                crate::game_loop::npc::minions::spawn_minion_group(ctx.world, npc, group);
            }
            RAGNA_ORC_HERO => {
                let group = if ctx.roll(100) < 70 {
                    "Privates1"
                } else {
                    "Privates2"
                };
                crate::game_loop::npc::minions::spawn_minion_group(ctx.world, npc, group);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Frightened Ragna Orc — the bribing coward
// ---------------------------------------------------------------------------

const FRIGHTENED_ORC: i32 = 18807;
/// The small payout: 10 × 10 000 adena at 1 000-in-100 000.
const ADENA_SMALL: i64 = 10_000;
const CHANCE_SMALL: i32 = 1000;
/// The jackpot: 10 × 1 000 000 at 10-in-100 000.
const ADENA_BIG: i64 = 1_000_000;
const CHANCE_BIG: i32 = 10;
/// The vanish skill (6234) he casts before disappearing.
const VANISH_SKILL: i32 = 6234;

// The barks (client `NpcStringId`s).
const SAY_BRIBE: i32 = 1_800_832; // Wait... save me, and I'll give you 10,000,000 adena!
const SAY_SCARED: [i32; 2] = [1_800_833, 1_800_834]; // I don't want to fight / Is this really necessary?
const SAY_THANKS: [i32; 2] = [1_800_835, 1_800_836]; // Th-thanks... / I'll give you 10,000,000 adena like I promised!
const SAY_SORRY: [i32; 2] = [1_800_835, 1_800_871]; // Th-thanks... / Sorry, but this is all I have...
const SAY_LIE: [i32; 2] = [1_800_837, 1_800_838]; // ...was a lie, see ya! / You're pretty dumb...
const SAY_DEATH: [i32; 2] = [1_800_839, 1_800_840]; // A curse upon you! / I really didn't want to fight...

pub struct FrightenedRagnaOrc;

impl QuestScript for FrightenedRagnaOrc {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FrightenedRagnaOrc"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DenOfEvil"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[FRIGHTENED_ORC]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[FRIGHTENED_ORC]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let msg = SAY_DEATH[ctx.roll(2) as usize];
        ctx.npc_say(msg);
        // `cancelQuestTimer("say", npc, null)`, `("reward", npc, killer)`.
        let (npc, killer) = (ctx.npc, ctx.player);
        ctx.cancel_timer("say", npc, 0);
        ctx.cancel_timer("reward", npc, killer);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, attacker) = (ctx.npc, ctx.player);
        match ctx.npc_script_value() {
            0 => {
                ctx.set_npc_script_value(1);
                // `startQuestTimer("say", (getRandom(5) + 3) * 1000, npc,
                // null, true)`: the period is drawn once.
                let period = (ctx.roll(5) + 3) as u64 * 1000;
                ctx.add_repeating_timer("say", period, npc, 0);
            }
            1 => {
                let low_hp = ctx
                    .world
                    .objects
                    .get_component::<data::model::components::stats::Vitals>(&npc)
                    .is_some_and(|v| v.cur_hp < f64::from(v.max_hp) * 0.2);
                if low_hp {
                    ctx.add_timer("reward", 10_000, npc, attacker);
                    ctx.npc_say(SAY_BRIBE);
                    ctx.set_npc_script_value(2);
                }
            }
            _ => {}
        }
    }

    /// Java keys these timers by NPC (and, for the reward, the attacker who
    /// heard the bribe), so two players can each frighten an orc at once.
    fn on_timer_event(&self, ctx: &mut QuestCtx, name: &str) {
        let npc = ctx.npc;
        let dead = ctx.is_oid_dead(npc);
        match name {
            "say" => {
                // Repeating while he is merely frightened (script value 1).
                if dead || ctx.npc_script_value() != 1 {
                    ctx.cancel_timer("say", npc, 0);
                    return;
                }
                let msg = SAY_SCARED[ctx.roll(2) as usize];
                ctx.npc_say(msg);
            }
            "reward" => {
                if !dead && ctx.npc_script_value() == 2 {
                    // Two separate draws, as Java makes them.
                    if ctx.roll(100_000) < CHANCE_BIG {
                        let msg = SAY_THANKS[ctx.roll(2) as usize];
                        ctx.npc_say(msg);
                        ctx.set_npc_script_value(3);
                        cast_vanish(ctx);
                        drop_adena(ctx, ADENA_BIG);
                    } else if ctx.roll(100_000) < CHANCE_SMALL {
                        let msg = SAY_SORRY[ctx.roll(2) as usize];
                        ctx.npc_say(msg);
                        ctx.set_npc_script_value(3);
                        cast_vanish(ctx);
                        drop_adena(ctx, ADENA_SMALL);
                    } else {
                        let msg = SAY_LIE[ctx.roll(2) as usize];
                        ctx.npc_say(msg);
                    }
                    ctx.add_timer("despawn", 1000, npc, 0);
                }
            }
            "despawn" => {
                // Java plays a run-away intention in the same breath as
                // `deleteMe` — the flight is unobservable, so just vanish.
                ctx.delete_npc();
            }
            _ => {}
        }
    }
}

fn cast_vanish(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    ctx.npc_cast(npc, npc, VANISH_SKILL, 1);
}

/// Java's `npc.dropItem(player, ADENA, n)` ten times: ten stacks scattered
/// around him (`Npc.dropItem`'s ±70), each protected for the rescuer, no
/// auto-loot branch.
fn drop_adena(ctx: &mut QuestCtx, per_stack: i64) {
    for _ in 0..10 {
        ctx.drop_item_from_npc(ADENA_ID, per_stack);
    }
}
