//! The Limit Barrier — port of `ai/bosses/LimitBarrier.java`: at 90, 60 and
//! 30 % of their health certain raid bosses put up a barrier. Six hundred
//! blows within fifteen seconds bring it down; else they are whole again.
//!
//! With it `ai/others/SeeThroughSilentMove.java`: the monsters silent movement
//! does not hide anyone from.
//!
//! F258: after exactly six hundred blows the barrier stayed for good. Each
//! blow during the half second it takes to put up broke off the cast and
//! began it anew, with another message and another reckoning after it.

use crate::game_loop::net::broadcast::broadcast_from;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::ex_show_screen_message_npc_string;

const RAID_BOSSES: [i32; 21] = [
    29014, // Orfen
    29001, // Queen Ant
    29006, // Core
    26131, // Isabella
    26137, // Mimir
    26162, 26163, 26164, 26165, // the Demon Worshippers
    26170, // Valac
    26171, // Kurion
    26172, // Atluum
    26173, // Lebruum
    26178, // Berserker Hard
    26179, // Patrol Commander Pho
    26180, // Guardian Gastra
    26181, // Dark Wizard Ruby
    26186, 26187, 26188, 26189, // the Wanderers
];
const LIMIT_BARRIER: (i32, i32) = (32203, 1);
const BLOWS: i32 = 600;
const FIFTEEN_SECONDS_MS: u64 = 15_000;
/// Between which shares of its health a boss puts the barrier up.
const AT: [(f64, f64); 3] = [(0.87, 0.9), (0.58, 0.6), (0.28, 0.3)];

const USES_THE_BARRIER: i32 = 1_083_481;
const BARRIER_DESTROYED: i32 = 1_083_492;
const BARRIER_HELD: i32 = 1_083_493;

const UP: &str = "LIMIT_BARRIER";
const TAKEN: &str = "LIMIT_BARRIER_BLOWS";
const RECKONING: &str = "RESTORE_FULL_HP";

pub struct LimitBarrier;

fn announce(ctx: &QuestCtx, line: i32) {
    let pkt = ex_show_screen_message_npc_string(line, 2, 5000, &[]);
    broadcast_from(ctx.world, ctx.npc, &pkt);
}

impl QuestScript for LimitBarrier {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "LimitBarrier"
    }

    fn html_dir(&self) -> &'static str {
        "ai/bosses"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn attack_npcs(&self) -> &[i32] {
        &RAID_BOSSES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_var_int(UP) != 0 {
            if ctx.is_affected_by_skill(npc, LIMIT_BARRIER.0) {
                let taken = ctx.npc_var_int(TAKEN);
                ctx.set_npc_var_int(TAKEN, taken + 1);
            }
            return;
        }
        let hp = ctx.npc_hp_ratio();
        if ctx.is_oid_dead(npc) || !AT.iter().any(|&(low, high)| low < hp && hp < high) {
            return;
        }
        ctx.npc_abort_attack(npc);
        ctx.npc_abort_cast(npc);
        ctx.npc_stop_move(npc);
        if ctx.npc_do_cast(npc, npc, LIMIT_BARRIER) {
            ctx.set_npc_var_int(UP, 1);
            ctx.set_npc_var_int(TAKEN, 0);
            announce(ctx, USES_THE_BARRIER);
            ctx.add_timer(RECKONING, FIFTEEN_SECONDS_MS, npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let npc = ctx.npc;
        ctx.stop_skill_effects(npc, LIMIT_BARRIER.0);
        ctx.set_npc_var_int(UP, 0);
        if ctx.is_oid_dead(npc) {
            return;
        }
        if ctx.npc_var_int(TAKEN) >= BLOWS {
            announce(ctx, BARRIER_DESTROYED);
        } else {
            announce(ctx, BARRIER_HELD);
            ctx.npc_set_hp_share(npc, 1.0);
        }
    }
}

const WATCHFUL: [i32; 49] = [
    18001, 18002, 22199, 22215, 22216, 22217, 22746, 22747, 22748, 22749, 22750, 22751, 22752,
    22753, 22754, 22755, 22756, 22757, 22758, 22759, 22760, 22761, 22762, 22763, 22764, 22765,
    22794, 22795, 22796, 22797, 22798, 22799, 22800, 22843, 22857, 25725, 25726, 25727, 29009,
    29010, 29011, 29012, 29013, // Zellaka, Pelline and Kalios
    19253, 25882, 19254, 25883, 19255, 25884,
];

pub struct SeeThroughSilentMove;

impl QuestScript for SeeThroughSilentMove {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "SeeThroughSilentMove"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &WATCHFUL
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_sees_silent_move(ctx.npc);
    }
}
