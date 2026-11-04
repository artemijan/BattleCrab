//! `ai/areas/BeeHive/BeeHive`: the pets' training ground. A kill may call a
//! Tag (for a player with a pet) or a Rusty (without one) on the killer; a
//! pet hitting a Tag may cast a growth buff on itself, and a pet owner's
//! Tag kill may pay a pet crystal or a Tag box.
//!
//! Java quirks kept:
//! - Killing a Tag without a pet out falls to the summon branch, whose
//!   level check matches neither list, so it calls nothing.
//! - The "already called" check looks at the monsters the killer can see,
//!   not at every one in the world.
//!
//! Not kept: `setShowSummonAnimation`, which NPC spawns do not model.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::summons::PetOf;

/// Tag [Slayer], Rude Tag [Slayer]: for pets.
const PET_70_MONSTER: i32 = 22297;
const PET_80_MONSTER: i32 = 22302;
/// Rusty, Giant Rusty: for players.
const PLAYER_70_MONSTER: i32 = 22303;
const PLAYER_80_MONSTER: i32 = 22304;
const LV_70_MONSTERS: [i32; 4] = [22293, 22294, 22295, 22296];
const LV_80_MONSTERS: [i32; 4] = [22298, 22299, 22300, 22301];
/// Pet Growth Effect, Improved Pet Skills.
const SKILLS: [i32; 2] = [48197, 48198];
const TAG_PET_BOX: i32 = 94634;
const LOW_PET_XP_CRYSTAL: i32 = 94635;
const DESPAWN_MS: u64 = 120_000;

pub struct BeeHive;

impl QuestScript for BeeHive {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BeeHive"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/BeeHive"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            22293,
            22294,
            22295,
            22296,
            22298,
            22299,
            22300,
            22301,
            PET_70_MONSTER,
            PET_80_MONSTER,
        ]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[PET_70_MONSTER, PET_80_MONSTER]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !ctx.attack_is_summon() {
            return;
        }
        let Some(pet) = crate::game_loop::servitor::pet_of(ctx.world, ctx.player) else {
            return;
        };
        let fed = ctx
            .world
            .objects
            .get_component::<PetOf>(&pet)
            .map_or(0, |p| p.fed);
        if fed == 0
            || crate::game_loop::helpers::is_dead(ctx.world, pet)
            || SKILLS.iter().any(|&s| ctx.buff_level(pet, s).is_some())
        {
            return;
        }
        let skill = SKILLS[ctx.roll(SKILLS.len() as i32) as usize];
        ctx.npc_do_cast(pet, skill, 1);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        let pet = crate::game_loop::servitor::pet_of(ctx.world, killer);
        let npc_id = ctx.npc_id;
        if pet.is_some() && (npc_id == PET_70_MONSTER || npc_id == PET_80_MONSTER) {
            // `killer.addItem(QUEST, id, 1, killer, true)`.
            let item = if ctx.roll(1000) < 1 {
                Some(LOW_PET_XP_CRYSTAL)
            } else if ctx.roll(100) < 1 {
                Some(TAG_PET_BOX)
            } else {
                None
            };
            if let Some(item) = item {
                crate::game_loop::character::inventory::give_item_with_earned_message(
                    ctx.world,
                    ctx.client_id,
                    killer,
                    item,
                    1,
                );
            }
            return;
        }
        if ctx.roll(2) == 0 {
            return;
        }
        // `World.getFirstVisibleObject(killer, Monster.class, …)`.
        let called = ctx.visible_creatures(killer).into_iter().any(|oid| {
            ctx.world
                .objects
                .get_component::<crate::model::npc::Npc>(&oid)
                .is_some_and(|n| {
                    [
                        PET_70_MONSTER,
                        PET_80_MONSTER,
                        PLAYER_70_MONSTER,
                        PLAYER_80_MONSTER,
                    ]
                    .contains(&n.npc_id)
                        && n.script_value == killer
                })
        });
        if called {
            return;
        }
        let is_low = LV_70_MONSTERS.contains(&npc_id);
        if !is_low && !LV_80_MONSTERS.contains(&npc_id) {
            return;
        }
        let spawn_id = match (pet.is_some(), is_low) {
            (true, true) => PET_70_MONSTER,
            (true, false) => PET_80_MONSTER,
            (false, true) => PLAYER_70_MONSTER,
            (false, false) => PLAYER_80_MONSTER,
        };
        // `addSpawn(id, npc.getLocation(), false, DESPAWN_TIME)`.
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let Some(spawned) = ctx.add_spawn(spawn_id, at, false, DESPAWN_MS, 0) else {
            return;
        };
        ctx.set_npc_script_value_of(spawned, killer);
        ctx.seed_npc_attack(spawned, pet.unwrap_or(killer));
    }
}
