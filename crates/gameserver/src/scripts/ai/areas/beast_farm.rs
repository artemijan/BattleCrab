//! `ai/areas/BeastFarm/BeastFarm.java` — the Beast Farm's alpine animals.
//! Sprinkle a spice on a Baby Alpine Kookaburra, Cougar, Buffalo or Grendel
//! and it may grow; at the third stage it can become a tamed beast that
//! follows its feeder (`game_loop::servitor::tamed_beast`). A grown
//! animal that is not tamed turns on the feeder.
//!
//! Java's `_feedInfo` (npc → feeder) is the `feeder` npc variable here: it
//! goes away with the NPC, as Java's entry is removed on kill and on growth.
//!
//! F23: Java writes the caster into `_feedInfo` before checking that a grown
//! animal (stage 1 or 2) is still being fed by the player who raised it, so
//! the check always passes and anyone can finish raising someone else's
//! animal. Here a raised animal keeps its feeder: another player's spice is
//! eaten without effect.
//!
//! Taming gives Bring Up With Love (20) its chance at a Jewel of Innocence.

// The rest of Java's `ai/areas/BeastFarm/`.
pub mod baby_pets;
pub(in crate::scripts) mod tunatun;

use crate::game_loop::quests::{QuestCtx, QuestScript};

const GOLDEN_SPICE: i32 = 15474;
const CRYSTAL_SPICE: i32 = 15475;
const SKILL_GOLDEN_SPICE: i32 = 9049;
const SKILL_CRYSTAL_SPICE: i32 = 9050;
const SKILL_BLESSED_GOLDEN_SPICE: i32 = 9051;
const SKILL_BLESSED_CRYSTAL_SPICE: i32 = 9052;
const SKILL_SGRADE_GOLDEN_SPICE: i32 = 9053;
const SKILL_SGRADE_CRYSTAL_SPICE: i32 = 9054;

const TAMED_BEASTS: [i32; 4] = [18869, 18870, 18871, 18872];
const TAME_CHANCE: i32 = 20;
const SPECIAL_SPICE_CHANCES: [i32; 2] = [33, 75];

/// Every animal that eats: the seven stages of each of the four species.
const FEEDABLE_BEASTS: [i32; 28] = [
    18873, 18874, 18875, 18876, 18877, 18878, 18879, // Kookaburras
    18880, 18881, 18882, 18883, 18884, 18885, 18886, // Cougars
    18887, 18888, 18889, 18890, 18891, 18892, 18893, // Buffalos
    18894, 18895, 18896, 18897, 18898, 18899, 18900, // Grendels
];

/// Java's `GrowthCapableMob`: the growth chance, the stage, the tamed form,
/// and the next npc for each spice skill.
struct Growth {
    chance: i32,
    level: i32,
    tame_id: i32,
    next: &'static [(i32, i32)],
}

/// Java's `GROWTH_CAPABLE_MOBS`. The third-stage animals (18878, 18879, …)
/// are not in it: they no longer grow.
fn growth_of(npc_id: i32) -> Option<Growth> {
    const fn baby(tame: i32, golden: i32, crystal: i32, sg: i32, sc: i32) -> [(i32, i32); 6] {
        [
            (SKILL_GOLDEN_SPICE, golden),
            (SKILL_CRYSTAL_SPICE, crystal),
            (SKILL_BLESSED_GOLDEN_SPICE, tame),
            (SKILL_BLESSED_CRYSTAL_SPICE, tame),
            (SKILL_SGRADE_GOLDEN_SPICE, sg),
            (SKILL_SGRADE_CRYSTAL_SPICE, sc),
        ]
    }
    const KOOKABURRA: [(i32, i32); 6] = baby(18869, 18874, 18875, 18878, 18879);
    const COUGAR: [(i32, i32); 6] = baby(18870, 18881, 18882, 18885, 18886);
    const BUFFALO: [(i32, i32); 6] = baby(18871, 18888, 18889, 18892, 18893);
    const GRENDEL: [(i32, i32); 6] = baby(18872, 18895, 18896, 18899, 18900);
    let g = |chance, level, tame_id, next| {
        Some(Growth {
            chance,
            level,
            tame_id,
            next,
        })
    };
    match npc_id {
        18873 => g(100, 0, 18869, &KOOKABURRA),
        18874 => g(40, 1, 18869, &[(SKILL_GOLDEN_SPICE, 18876)]),
        18875 => g(40, 1, 18869, &[(SKILL_CRYSTAL_SPICE, 18877)]),
        18876 => g(25, 2, 18869, &[(SKILL_GOLDEN_SPICE, 18878)]),
        18877 => g(25, 2, 18869, &[(SKILL_CRYSTAL_SPICE, 18879)]),
        18880 => g(100, 0, 18870, &COUGAR),
        18881 => g(40, 1, 18870, &[(SKILL_GOLDEN_SPICE, 18883)]),
        18882 => g(40, 1, 18870, &[(SKILL_CRYSTAL_SPICE, 18884)]),
        18883 => g(25, 2, 18870, &[(SKILL_GOLDEN_SPICE, 18885)]),
        18884 => g(25, 2, 18870, &[(SKILL_CRYSTAL_SPICE, 18886)]),
        18887 => g(100, 0, 18871, &BUFFALO),
        18888 => g(40, 1, 18871, &[(SKILL_GOLDEN_SPICE, 18890)]),
        18889 => g(40, 1, 18871, &[(SKILL_CRYSTAL_SPICE, 18891)]),
        18890 => g(25, 2, 18871, &[(SKILL_GOLDEN_SPICE, 18892)]),
        18891 => g(25, 2, 18871, &[(SKILL_CRYSTAL_SPICE, 18893)]),
        18894 => g(100, 0, 18872, &GRENDEL),
        18895 => g(40, 1, 18872, &[(SKILL_GOLDEN_SPICE, 18897)]),
        18896 => g(40, 1, 18872, &[(SKILL_CRYSTAL_SPICE, 18898)]),
        18897 => g(25, 2, 18872, &[(SKILL_GOLDEN_SPICE, 18899)]),
        18898 => g(25, 2, 18872, &[(SKILL_CRYSTAL_SPICE, 18900)]),
        _ => None,
    }
}

impl Growth {
    fn next_for(&self, skill_id: i32) -> Option<i32> {
        self.next
            .iter()
            .find(|(s, _)| *s == skill_id)
            .map(|&(_, npc)| npc)
    }

    /// Java `getLeveledNpcId`: `None` is Java's -1.
    fn leveled_npc_id(&self, ctx: &mut QuestCtx, skill_id: i32) -> Option<i32> {
        let mapped = self.next_for(skill_id)?;
        if matches!(
            skill_id,
            SKILL_BLESSED_GOLDEN_SPICE
                | SKILL_BLESSED_CRYSTAL_SPICE
                | SKILL_SGRADE_GOLDEN_SPICE
                | SKILL_SGRADE_CRYSTAL_SPICE
        ) {
            if ctx.roll(100) < SPECIAL_SPICE_CHANCES[0] {
                if ctx.roll(100) < SPECIAL_SPICE_CHANCES[1] {
                    return Some(mapped);
                }
                let plain = if matches!(
                    skill_id,
                    SKILL_BLESSED_GOLDEN_SPICE | SKILL_SGRADE_GOLDEN_SPICE
                ) {
                    SKILL_GOLDEN_SPICE
                } else {
                    SKILL_CRYSTAL_SPICE
                };
                return self.next_for(plain);
            }
            return None;
        }
        if self.level == 2 && ctx.roll(100) < TAME_CHANCE {
            return Some(self.tame_id);
        }
        if ctx.roll(100) < self.chance {
            return Some(mapped);
        }
        None
    }
}

/// `_feedInfo` as an npc variable.
const FEEDER: &str = "feeder";

pub struct BeastFarm;

impl QuestScript for BeastFarm {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "BeastFarm"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/BeastFarm"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &FEEDABLE_BEASTS
    }
    fn kill_npcs(&self) -> &[i32] {
        &FEEDABLE_BEASTS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        if !targets.contains(&ctx.npc)
            || !(SKILL_GOLDEN_SPICE..=SKILL_SGRADE_CRYSTAL_SPICE).contains(&skill_id)
        {
            return;
        }
        let growth = growth_of(ctx.npc_id);
        let growth_level = growth.as_ref().map_or(3, |g| g.level);
        let feeder = ctx.npc_var_int(FEEDER);
        // Lock a first-stage animal to its first feeder.
        if growth_level == 0 && feeder != 0 {
            return;
        }
        // F23: a raised animal keeps the player who raised it.
        let someone_elses = growth_level > 0 && feeder != 0 && feeder != ctx.player;
        if !someone_elses {
            ctx.set_npc_var_int(FEEDER, ctx.player);
        }
        let npc = ctx.npc;
        ctx.npc_social_action(npc, 2);

        let food = match skill_id {
            SKILL_GOLDEN_SPICE | SKILL_BLESSED_GOLDEN_SPICE => GOLDEN_SPICE,
            SKILL_CRYSTAL_SPICE | SKILL_BLESSED_CRYSTAL_SPICE => CRYSTAL_SPICE,
            _ => 0,
        };

        let Some(growth) = growth else {
            crate::game_loop::helpers::send_message(
                ctx.world,
                ctx.client_id,
                "The beast spit out the feed instead of eating it.",
            );
            // Java drops item 0 for an S-grade spice, which drops nothing.
            if food > 0 {
                ctx.drop_item_from_npc(food, 1);
            }
            return;
        };
        let Some(next_id) = growth.leveled_npc_id(ctx, skill_id) else {
            if growth_level == 0 {
                ctx.set_npc_var_int(FEEDER, 0);
                let player = ctx.player;
                ctx.seed_npc_attack(npc, player);
            }
            return;
        };
        if someone_elses {
            return;
        }
        spawn_next(ctx, next_id, food);
    }
}

/// Java `spawnNext`: the animal is replaced by its next stage. A tamed form
/// follows the feeder; any other turns on them, and the feeder targets it.
fn spawn_next(ctx: &mut QuestCtx, next_id: i32, food: i32) {
    let old = ctx.npc;
    let Some(pos) = ctx
        .world
        .objects
        .get_component::<data::model::components::space::Position>(&old)
        .copied()
    else {
        return;
    };
    crate::game_loop::npc::death::despawn_npc_by_oid(ctx.world, old);

    let player = ctx.player;
    if TAMED_BEASTS.contains(&next_id) {
        crate::game_loop::servitor::tamed_beast::spawn_tamed_beast(
            ctx.world, next_id, player, food, pos.x, pos.y, pos.z,
        );
        // `getRandomEntry(TAMED_BEAST_DATA)` picks the name and skills; the
        // client never shows the name and the skills are never cast.
        ctx.roll(6);
        ctx.with_other_quest(
            crate::scripts::quests::q00020_bring_up_with_love::QUEST_NAME,
            crate::scripts::quests::q00020_bring_up_with_love::check_jewel_of_innocence,
        );
        return;
    }
    let Some(next) = crate::game_loop::npc::spawn::spawn_npc_at(
        ctx.world,
        next_id,
        pos.x,
        pos.y,
        pos.z,
        pos.heading,
    ) else {
        return;
    };
    crate::game_loop::npc::introduce_npc(ctx.world, next);
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&next)
    {
        n.vars.insert(FEEDER.into(), player);
    }
    ctx.seed_npc_attack(next, player);
    ctx.set_player_target(next);
}
