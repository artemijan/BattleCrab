//! The Wastelands — port of `ai/areas/Wastelands/Wastelands.java`: the
//! commander who has his guards salute, Joel and Schuazen who go for the
//! Regenerated Kanilov and Poslof, and the commandos who keep coming at
//! Sakum, four and then two captains at a time (quest 10360's monsters).
//!
//! Joel guards against Kanilov and Schuazen against Poslof, but Java has each
//! cry out that the other's monster appeared. Here each names his own.
//! Java's attack loop sets the guard on every such monster in range in turn,
//! so he ends on the last; here he goes for the one found.

use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;

const JOEL: i32 = 33516;
const SCHUAZEN: i32 = 33517;
const COMMANDER: i32 = 33434;
const GUARD: i32 = 33437;
/// Antharas Decoration 5.
const DECO_GUARD: i32 = 19140;
/// Wastelands Decoration 1.
const DECO_GUARD2: i32 = 19163;
const REGENERATED_KANILOV: i32 = 27459;
const REGENERATED_POSLOF: i32 = 27460;
const SAKUM: i32 = 27453;
const COMMANDO: i32 = 19126;
const COMMANDO_CAPTAIN: i32 = 19127;

/// "Attack!", "Follow me!".
const GUARD_SHOUT: [i32; 2] = [1_811_168, 1_811_169];
const KANILOV_APPEARED_AGAIN: i32 = 1_033_804;
const POSLOF_APPEARED_AGAIN: i32 = 1_033_814;
const HOW_DARE_YOU_ATTACK: i32 = 1_811_780;
const SALUTE: i32 = 4;
/// The commander's shout carries 1000, not `NPC_GENERAL`'s 1250.
const SHOUT_RADIUS: f64 = 1000.0;

const GUARD_POSLOF_LOC: (i32, i32, i32, i32) = (-29_474, 187_083, -3912, 0);
const COMMANDO_SAKUM_LOC: [(i32, i32, i32, i32); 4] = [
    (-36_525, 192_032, -3640, 0),
    (-36_160, 191_912, -3640, 0),
    (-36_371, 191_370, -3632, 0),
    (-36_765, 191_759, -3632, 0),
];
const COMMANDO_CAPTAIN_SAKUM_LOC: [(i32, i32, i32, i32); 2] =
    [(-36_683, 191_475, -3632, 0), (-36_131, 191_574, -3632, 0)];

const SOCIAL_SHOW: &str = "SOCIAL_SHOW";
const SOCIAL_ACTION: &str = "SOCIAL_ACTION";
const START_ATTACK: &str = "START_ATTACK";
/// A commando's first blow at Sakum, 1.5 s after it arrives.
const ENGAGE: &str = "ENGAGE";
const GUARD_COUNT: &str = "GUARD_COUNT";
const GUARD_CAPTAIN: &str = "GUARD_CAPTAIN";
/// On a commando: the Sakum it was called for.
const ITS_SAKUM: &str = "SAKUM";

/// The living NPCs of `npc_id` within `range` of `from`.
fn near(ctx: &QuestCtx, from: i32, npc_id: i32, range: i32) -> Vec<i32> {
    ctx.visible_npcs(from, Some(range))
        .into_iter()
        .filter(|&n| npc_id_of(ctx.world, n) == Some(npc_id) && !is_dead(ctx.world, n))
        .collect()
}

/// `START_ATTACK`: the guard goes for his monster once it is near, and looks
/// again in five seconds while it is not.
fn start_attack(ctx: &mut QuestCtx, guard: i32) {
    let attack_id = match npc_id_of(ctx.world, guard) {
        Some(JOEL) => REGENERATED_KANILOV,
        Some(SCHUAZEN) => REGENERATED_POSLOF,
        Some(COMMANDO | COMMANDO_CAPTAIN) => SAKUM,
        _ => return,
    };
    let Some(&monster) = near(ctx, guard, attack_id, 1000).first() else {
        ctx.add_timer(START_ATTACK, 5000, guard, 0);
        return;
    };
    ctx.npc_attack_desire(guard, monster);
    let id = npc_id_of(ctx.world, guard);
    if id != Some(COMMANDO) && id != Some(COMMANDO_CAPTAIN) {
        ctx.npc_set_invul(guard, true);
    }
    if id == Some(SCHUAZEN)
        && let Some(&deco) = near(ctx, guard, DECO_GUARD2, 500).first()
    {
        ctx.npc_set_invul(deco, true);
    }
}

/// Sakum's guard: one fewer each time a commando falls; when none is left,
/// the next wave — four commandos, then two captains, by turns.
fn manage_commando(ctx: &mut QuestCtx, sakum: i32) {
    let count = ctx.npc_var_int_of(sakum, GUARD_COUNT) - 1;
    if count > 0 {
        ctx.set_npc_var_int_of(sakum, GUARD_COUNT, count);
        return;
    }
    let captains = ctx.npc_var_int_of(sakum, GUARD_CAPTAIN) != 0;
    let (npc_id, wave): (i32, &[(i32, i32, i32, i32)]) = if captains {
        (COMMANDO_CAPTAIN, &COMMANDO_CAPTAIN_SAKUM_LOC[..])
    } else {
        (COMMANDO, &COMMANDO_SAKUM_LOC[..])
    };
    ctx.set_npc_var_int_of(sakum, GUARD_COUNT, wave.len() as i32);
    ctx.set_npc_var_int_of(sakum, GUARD_CAPTAIN, i32::from(!captains));
    for &loc in wave {
        if let Some(commando) = ctx.add_spawn(npc_id, loc, false, 0, 0) {
            ctx.set_npc_var_int_of(commando, ITS_SAKUM, sakum);
            ctx.add_timer(ENGAGE, 1500, commando, 0);
        }
    }
}

/// `isSpawned() && !isDead()`.
fn standing(ctx: &QuestCtx, oid: i32) -> bool {
    oid != 0 && ctx.npc_location(oid).is_some() && !is_dead(ctx.world, oid)
}

/// A new commando trades a blow with Sakum to start the fight (Java's "TODO:
/// Find better way for attack"); a captain cries out first.
fn engage(ctx: &mut QuestCtx, commando: i32) {
    let sakum = ctx.npc_var_int_of(commando, ITS_SAKUM);
    if !standing(ctx, sakum) || !standing(ctx, commando) {
        return;
    }
    if npc_id_of(ctx.world, commando) == Some(COMMANDO_CAPTAIN) {
        ctx.npc_say_of(commando, HOW_DARE_YOU_ATTACK);
    }
    ctx.npc_reduce_current_hp(commando, 1.0, sakum);
    ctx.npc_reduce_current_hp(sakum, 1.0, commando);
    start_attack(ctx, commando);
}

const SPAWN_NPCS: &[i32] = &[
    COMMANDER,
    GUARD,
    DECO_GUARD,
    REGENERATED_KANILOV,
    REGENERATED_POSLOF,
    SAKUM,
];

pub struct Wastelands;

impl QuestScript for Wastelands {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Wastelands"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/Wastelands"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[REGENERATED_POSLOF, SAKUM]
    }

    fn spawn_npcs(&self) -> &[i32] {
        SPAWN_NPCS
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[JOEL, SCHUAZEN, COMMANDO, COMMANDO_CAPTAIN]
    }

    fn creature_death_npcs(&self) -> &[i32] {
        &[COMMANDO, COMMANDO_CAPTAIN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if npc == 0 || ctx.npc_location(npc).is_none() {
            return;
        }
        match event {
            SOCIAL_SHOW => {
                ctx.npc_social_action(npc, SALUTE);
                let shout = *ctx.pick(&GUARD_SHOUT);
                crate::game_loop::npc::say::npc_say_within(ctx.world, npc, shout, SHOUT_RADIUS);
                for guard in near(ctx, npc, GUARD, 500) {
                    let delay = 2500 + ctx.roll(1001).to_u64();
                    ctx.add_timer(SOCIAL_ACTION, delay, guard, 0);
                }
            }
            SOCIAL_ACTION => ctx.npc_social_action(npc, SALUTE),
            START_ATTACK => start_attack(ctx, npc),
            ENGAGE => engage(ctx, npc),
            _ => {}
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && !ctx.npc_is_attacking(ctx.npc) {
            ctx.add_timer(START_ATTACK, 250, ctx.npc, 0);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        match ctx.npc_id {
            COMMANDER => {
                ctx.add_repeating_timer(SOCIAL_SHOW, 13_000, npc, 0);
                ctx.npc_no_random_animation(npc);
            }
            REGENERATED_KANILOV | REGENERATED_POSLOF => {
                let (guard_id, cry) = if ctx.npc_id == REGENERATED_KANILOV {
                    (JOEL, KANILOV_APPEARED_AGAIN)
                } else {
                    (SCHUAZEN, POSLOF_APPEARED_AGAIN)
                };
                let Some(&guard) = near(ctx, npc, guard_id, 500).first() else {
                    return;
                };
                if guard_id == SCHUAZEN {
                    ctx.add_spawn(DECO_GUARD2, GUARD_POSLOF_LOC, false, 0, 0);
                }
                ctx.npc_say_of(guard, cry);
                start_attack(ctx, guard);
            }
            SAKUM => manage_commando(ctx, npc),
            GUARD | DECO_GUARD => ctx.npc_no_random_animation(npc),
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let guards: &[i32] = match ctx.npc_id {
            REGENERATED_POSLOF => &[DECO_GUARD2],
            SAKUM => &[COMMANDO, COMMANDO_CAPTAIN],
            _ => return,
        };
        let npc = ctx.npc;
        for &guard_id in guards {
            for guard in near(ctx, npc, guard_id, 1000) {
                ctx.delete_npc_of(guard);
            }
        }
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        if let Some(&sakum) = near(ctx, ctx.npc, SAKUM, 1000).first() {
            manage_commando(ctx, sakum);
        }
    }
}
