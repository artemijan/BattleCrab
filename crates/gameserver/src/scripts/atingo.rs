//! `ai/others/Atingo`: Atingo (25914), the pet trainer, and the pet he
//! leaves behind.
//!
//! - Ten minutes after load, and ten minutes after each Atingo's death,
//!   Atingo spawns at one of his four spots unless one is already in the
//!   world.
//! - The first HP change while he is fighting brings out a pet beside him:
//!   one of six pets (an 11% roll) or a Sin Eater (25924). It is
//!   invulnerable, wearing the ultimate-defence visual, until Atingo dies.
//!
//! Java listens for `ON_CREATURE_HP_CHANGE`; here the check runs on each hit
//! (`onAttack`), with "fighting" read as Atingo's attack intention. Two
//! differences follow: Java's first hit lands before Atingo starts
//! attacking, so its pet comes at the second hit and here at the first;
//! and Java's listener also fires on regeneration in combat.
//!
//! Java quirks kept:
//! - Primeval Isle and Plains of the Lizardmen are the same point, so that
//!   spot comes up half the time.
//! - `getRandom(100) <= 10` is an 11% chance for a pet over the Sin Eater.
//! - Every respawn check is its own task: a GM-spawned second Atingo's death
//!   schedules a second check.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const ATINGO: i32 = 25914;
const SIN_EATER: i32 = 25924;
/// `Atingo.PETS`, also read by `Beoro`.
pub(crate) const PETS: [i32; 6] = [25923, 25922, 25921, 25918, 25920, 25919];
const SPAWNS: [(i32, i32, i32, i32); 4] = [
    (83928, 94232, -3453, 41157),  // Primeval Isle
    (83928, 94232, -3453, 41157),  // Plains of the Lizardmen
    (113906, 14873, -3612, 49656), // Tower of Insolence
    (171896, 20824, -3334, 16115), // Orc Barracks
];
const RESPAWN_MS: u64 = 600_000;
const PET_SPAWN_RATE: i32 = 10;
const PET_VISUAL: &str = "H_ULTIMATE_DEFENCE_B_AVE";

pub struct Atingo;

/// The load task is `RESPAWN`, the per-death tasks `RESPAWN_<n>`.
fn is_respawn(event: &str) -> bool {
    event == "RESPAWN" || event.starts_with("RESPAWN_")
}

/// The respawn task: Atingo at a random spot, unless one is in the world.
fn respawn(ctx: &mut QuestCtx) {
    if !ctx.world.npcs_with_id(ATINGO).is_empty() {
        return;
    }
    let at = SPAWNS[ctx.roll(SPAWNS.len() as i32) as usize];
    ctx.add_spawn(ATINGO, at, false, 0, 0);
}

fn set_pet_locked(ctx: &mut QuestCtx, pet: i32, locked: bool) {
    crate::game_loop::helpers::update_admin_flags(ctx.world, pet, |f| f.invul = locked);
    ctx.set_abnormal_visual(pet, PET_VISUAL, locked);
}

impl QuestScript for Atingo {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Atingo"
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
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ATINGO]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ATINGO]
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        ctx.add_timer("RESPAWN", RESPAWN_MS, 0, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if is_respawn(event) {
            respawn(ctx);
        }
    }
    /// `onHpChange`.
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let atingo = ctx.npc;
        let fighting = ctx
            .world
            .objects
            .get_component::<crate::model::npc::NpcAi>(&atingo)
            .is_some_and(|ai| ai.intention == crate::model::npc::NpcIntention::Attack);
        if ctx.npc_script_value() != 0 || ctx.is_oid_dead(atingo) || !fighting {
            return;
        }
        let pet_id = if ctx.roll(100) <= PET_SPAWN_RATE {
            PETS[ctx.roll(PETS.len() as i32) as usize]
        } else {
            SIN_EATER
        };
        let Some((x, y, z, _)) = ctx.npc_location(atingo) else {
            return;
        };
        let (px, py, pz) = ctx.world.geo.get_valid_location(x, y, z, x + 50, y + 50, z);
        let Some(pet) = ctx.add_spawn(pet_id, (px, py, pz, 0), false, 0, 0) else {
            return;
        };
        ctx.set_npc_script_value(pet);
        set_pet_locked(ctx, pet, true);
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let pet = ctx.npc_script_value();
        if pet > 0
            && ctx
                .world
                .objects
                .has_component::<crate::model::npc::Npc>(&pet)
        {
            set_pet_locked(ctx, pet, false);
        }
        // Java's `ThreadPool.schedule`: one task per death.
        let seq = ctx.world.next_request_seq();
        ctx.add_timer(&format!("RESPAWN_{seq}"), RESPAWN_MS, 0, 0);
    }
}
