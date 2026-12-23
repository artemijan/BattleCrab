//! Affect scopes and affect objects — how one cast's *primary* target expands
//! into the set of creatures the skill actually lands on.
//!
//! Java splits this across `Skill.forEachTargetAffected` →
//! `handlers/targethandlers/affectscope/*` (the sweep) →
//! `handlers/targethandlers/affectobject/*` (the friend/foe filter). Both sides
//! live here; the caller ([`super::cast::handle_skill_finish`]) just iterates
//! the returned list.
//!
//! **Ported scopes** — the four radius/group scopes that cover the dist's
//! non-single skills: `RANGE` (820 skills), `POINT_BLANK` (785), `PARTY`
//! (272), `PLEDGE` (44) — and the geometric family
//! (PLAN_G19_GEOMETRIC_SCOPES.md): `FAN`/`FAN_PB` (163+16, 5 learnable —
//! Sonic Buster, Force Burst, Wild Sweep, Wrath, Frost Wall), `SQUARE`/
//! `SQUARE_PB` (35+17) and `RING_RANGE` (18), which read the `<fanRange>`
//! tuple for their arc/rect/annulus geometry.
//! …plus the `DEAD_*` family (`DEAD_PLEDGE`/`DEAD_PARTY`/`DEAD_UNION`, the
//! mass-resurrect sweeps, 1 skill each).
//!
//! …and seven narrow ones, none with a learnable carrier on this dist:
//! `PARTY_PLEDGE` (6 — the Pa'agrio clan buffs 1534-1563), `DEAD_PARTY_PLEDGE`
//! (1), `RANGE_SORT_BY_HP` (4 — Chain Heal and later-chronicle heals),
//! `SUMMON_EXCEPT_MASTER` (22 — the Freya-era Mass Servitor buffs),
//! `STATIC_OBJECT_SCOPE` (2 — Nornil's Power and a `Test - …` debug skill),
//! and `VALAKAS_SCOPE`/`WYVERN_SCOPE`, whose Java handlers are empty bodies.
//! The last matters on this chronicle: Valakas casts Meteor Storm (4690), and
//! like Java's it lands on nobody.
//!
//! **Deviation worth knowing:** Java sweeps `World.forEachVisibleObjectInRange`,
//! which walks the region grid and so is bounded by *visibility*, not just the
//! numeric radius. This port sweeps the same 3×3 region block
//! (`npcs_visible_from`, the in-game player list, and the doors and static
//! objects, which are `Creature`s there too) and then applies the radius,
//! which is the same set for every `affect_range` the dist actually uses (the
//! largest is 2000, comfortably inside a region block).

use crate::game_loop::clans;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::model::Player;
use crate::model::components::space::{Position, RegionCell};
use crate::model::skill::Skill;
use crate::model::skill::target::{AffectObject, AffectScope, TargetType};
use crate::world::{World, regions_adjacent};

/// Resolve the full set of creatures a cast lands on.
///
/// Java `Skill.getTargetsAffected(creature, target)`. For `Range` and the group
/// scopes the primary target comes first when it is affected at all; `Range`
/// drops a dead one (but for the corpse target types), the group scopes run it
/// through their filter like everyone else, and `Single` asks the affect
/// object. Three families leave the target out by design, and the affected
/// set can come back without it, or empty:
///
/// - the geometric scopes, whose geometry applies to the primary target too —
///   a FAN cast at someone behind the caster misses them, and RING_RANGE
///   *never* hits its epicenter target (the donut hole);
/// - `PointBlank`, which sweeps the ring around the target and deliberately
///   leaves the target itself out of it (see [`Centre`]);
/// - `Ground`, which has no creature target at all.
///
/// A monster's good skill then loses every playable it found.
pub(crate) fn targets_affected(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> Vec<i32> {
    // The limit is rolled once per cast (Java calls `getAffectLimit()` once at
    // the top of each handler), so it must be drawn before the sweep.
    let limit = skill.affect_limit(|bound| world.roll(bound));

    let mut out = match skill.affect_scope {
        // `Single.java`: the target if the affect object takes it.
        AffectScope::Single => single(world, caster_oid, target_oid, skill),
        // A scope with no handler: `getTargetsAffected` returns null and
        // `SkillCaster.launchSkill` falls back to `singletonList(target)`.
        AffectScope::Other => vec![target_oid],
        // `Range.java` and `PointBlank.java` both fork on GROUND: the sweep
        // centres on the stored world position, and the caster sentinel is
        // NOT in the result.
        AffectScope::Range if skill.target_type == TargetType::Ground => {
            sweep_ground(world, caster_oid, skill, limit, Centre::Target)
        }
        AffectScope::Range => {
            sweep_radius(world, caster_oid, target_oid, skill, limit, Centre::Target)
        }
        AffectScope::PointBlank if skill.target_type == TargetType::Ground => {
            sweep_ground(world, caster_oid, skill, limit, Centre::PointBlank)
        }
        AffectScope::PointBlank => sweep_radius(
            world,
            caster_oid,
            target_oid,
            skill,
            limit,
            Centre::PointBlank,
        ),
        AffectScope::Party => {
            sweep_group(world, caster_oid, target_oid, skill, limit, Group::Party)
        }
        AffectScope::Pledge => {
            sweep_group(world, caster_oid, target_oid, skill, limit, Group::Clan)
        }
        AffectScope::Fan | AffectScope::FanPointBlank => {
            sweep_fan(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::Square | AffectScope::SquarePointBlank => {
            sweep_square(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::RingRange => sweep_ring(world, caster_oid, target_oid, skill, limit),
        AffectScope::DeadPledge => {
            sweep_dead_group(world, caster_oid, target_oid, skill, limit, Group::Clan)
        }
        AffectScope::DeadParty => {
            sweep_dead_group(world, caster_oid, target_oid, skill, limit, Group::Party)
        }
        AffectScope::DeadUnion => {
            sweep_dead_group(world, caster_oid, target_oid, skill, limit, Group::Alliance)
        }
        AffectScope::PartyPledge => sweep_group(
            world,
            caster_oid,
            target_oid,
            skill,
            limit,
            Group::PartyOrClan,
        ),
        AffectScope::DeadPartyPledge => sweep_dead_group(
            world,
            caster_oid,
            target_oid,
            skill,
            limit,
            Group::PartyOrClan,
        ),
        AffectScope::RangeSortByHp => {
            sweep_sorted_by_hp(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::SummonExceptMaster => {
            sweep_summons(world, caster_oid, target_oid, skill, limit)
        }
        AffectScope::StaticObject => {
            sweep_static_objects(world, caster_oid, target_oid, skill, limit)
        }
        // `ValakasScope.java` / `WyvernScope.java` — `// TODO Unknown affect
        // scope.` and nothing else: `forEachAffected` never calls `action`.
        AffectScope::Valakas | AffectScope::Wyvern => Vec::new(),
    };
    let world: &World = world;
    // `Skill.getTargetsAffected`: "Prevent monsters buffing playables." — on
    // every scope, summons included.
    //
    // J, fixed: Java drops the primary target too, so a script that has a
    // monster cast a good skill straight at a player (the Seed of
    // Annihilation Maguen's plasma and plasma buffs, `Maguen.java`
    // `setTarget(player); doCast(…)`) never lands at all. The rule is there to
    // keep a mob's mass-buff off bystanders; the port exempts the target the
    // cast was aimed at.
    if !skill.is_bad() && is_monster(world, caster_oid) {
        out.retain(|&oid| oid == target_oid || !crate::game_loop::helpers::is_playable(world, oid));
    }
    out
}

/// `Single.java`: the target when the affect object takes it; a GROUND cast
/// adds the caster, whose stored position the effects read.
///
/// Java accepts the caster for GROUND and then the target, which for GROUND
/// *is* the caster, again when the affect object passes, so a FRIEND ground
/// skill (Summon Protection Stone) would land twice. The port lands it once.
fn single(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> Vec<i32> {
    if skill.target_type == TargetType::Ground {
        return vec![caster_oid];
    }
    if passes_affect_object(world, caster_oid, target_oid, skill.affect_object) {
        vec![target_oid]
    } else {
        Vec::new()
    }
}

/// Which of the two radius handlers a sweep is running as.
///
/// **Both centre on the target.** `PointBlank.java` is
/// `forEachVisibleObjectInRange(target, Creature.class, affectRange, …)` —
/// exactly the reference object `Range.java` uses. The name describes the
/// *skills*, not the geometry: 757 of this dist's 786 `POINT_BLANK` skills are
/// `targetType=SELF`, so "around the target" and "around the caster" are the
/// same point for almost all of them, and the port reading it as caster-centred
/// went unnoticed. It is wrong for the 19 that aren't (7 `ENEMY`, 8 `TARGET`,
/// 3 `SUMMON`, 1 `ENEMY_ONLY`), where Java's ring sits on the victim.
///
/// What actually separates them is the **primary target**: `Range` re-adds it
/// ("Add object of origin since its skipped in the forEachVisibleObjectInRange
/// method") and exempts it from the affect-object filter; `PointBlank` has no
/// such line, so the object at the centre of the ring is not affected by its
/// own blast.
#[derive(Clone, Copy, PartialEq)]
enum Centre {
    /// `Range.java`.
    Target,
    /// `PointBlank.java`.
    PointBlank,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Party,
    Clan,
    /// `DEAD_UNION`'s membership: the target's party, or any party sharing
    /// their command channel.
    Alliance,
    /// `PARTY_PLEDGE` / `DEAD_PARTY_PLEDGE`: the target's clan **or** party.
    PartyOrClan,
}

/// `Range.java` / `PointBlank.java` — every creature within `affect_range` of
/// the centre point, filtered and capped.
fn sweep_radius(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    centre: Centre,
) -> Vec<i32> {
    // The two handlers differ on the **primary target**, and it is not a
    // detail. `Range.java` explicitly re-adds it ("Add object of origin since
    // its skipped in the forEachVisibleObjectInRange method"); `PointBlank.java`
    // has no such line, so its sweep — `forEachVisibleObjectInRange(target, …)`,
    // which never returns the reference object — leaves the target out
    // altogether.
    //
    // For the overwhelmingly common `SELF` + `POINT_BLANK` mob skill the target
    // *is* the caster, so seeding it meant a point-blank shockwave stunned the
    // monster casting it, and (before the NPC target-type resolution landed in
    // `npc_cast`) hit the far-away player it was aimed at. Java sweeps the ring
    // and nothing else.
    let seeds_target = centre == Centre::Target;
    // `Range.java` dead leg: only the corpse target types keep the dead;
    // `PointBlank.java`'s: only the `OBJECT_DEAD_NPC_BODY` affect object does.
    let keeps_dead = match centre {
        Centre::Target => corpse_skill(skill),
        Centre::PointBlank => skill.affect_object == AffectObject::DeadNpcBody,
    };
    // `Range.java` runs its filter over the origin first: the dead leg and the
    // limit apply to it, the affect object and line of sight do not.
    let mut out = if seeds_target && (keeps_dead || !creature_dead(world, target_oid)) {
        vec![target_oid]
    } else {
        Vec::new()
    };
    let range = skill.affect_range;
    if range <= 0 {
        // Java would sweep a 0-radius circle and find nothing but the target.
        return out;
    }
    // Both handlers pass `target` as the reference object.
    let centre_oid = target_oid;
    let Some(origin) = maybe_position(world, centre_oid) else {
        return out;
    };
    // LOS is measured from the *target* in both Java handlers, even for
    // PointBlank (`canSeeTarget(target, c)`).
    let los_from = maybe_position(world, target_oid);

    // `affected` counts the primary target when Range's filter took it.
    // PointBlank starts from zero because it never adds one.
    let mut affected = out.len() as i32;
    for candidate in candidates(world, centre_oid) {
        // Already in `out` for Range; excluded by `forEachVisibleObjectInRange`
        // for PointBlank, whose reference object is the target.
        if candidate == target_oid {
            continue;
        }
        if limit > 0 && affected >= limit {
            break;
        }
        // "Range skills appear to not affect you unless you are the main
        // target" — the caster is swept up only when they *are* the target.
        // `PointBlank.java` carries no such rule.
        if seeds_target && candidate == caster_oid && target_oid != caster_oid {
            continue;
        }
        if creature_dead(world, candidate) && !keeps_dead {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if !within(&origin, &pos, range) {
            continue;
        }
        if !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        if let Some(from) = los_from
            && !crate::game_loop::space::position::can_see_object(
                world, caster_oid, &from, candidate, &pos,
            )
        {
            continue;
        }
        out.push(candidate);
        affected += 1;
    }
    out
}

/// `Party.java` / `Pledge.java` / `PartyPledge.java` — the target's group
/// rather than a raw radius.
///
/// The sweep is over **playables**: a pet or servitor is judged by its owner
/// (`plbl.asPlayer()`), so a party buff lands on the members' summons too,
/// and the affect object is asked about the owner. The target runs the same
/// filter as everyone else (a dead target is dropped), and the others must
/// stand within `affect_range` of it — a radius of 0 finds nobody, as Java's
/// `forEachVisibleObjectInRange` does. `Party.java` alone leaves the caster
/// out when they are not the target, and alone has an NPC branch.
fn sweep_group(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    group: Group,
) -> Vec<i32> {
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let range = skill.affect_range;
    if !crate::game_loop::helpers::is_playable(world, target_oid) {
        return if group == Group::Party && crate::game_loop::helpers::is_npc(world, target_oid) {
            sweep_npc_party(world, caster_oid, target_oid, skill, limit, &origin)
        } else {
            Vec::new()
        };
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, target_oid);
    let clan_id = clan_of_or_zero(world, player);

    let mut affected = 0;
    let mut filter = |c: i32| -> bool {
        if group == Group::Party && c == caster_oid && target_oid != caster_oid {
            return false;
        }
        if limit > 0 && affected >= limit {
            return false;
        }
        // `p = plbl.asPlayer()`: the owner of a summon, alive.
        let p = crate::game_loop::combat::pvp::acting_player(world, c);
        if !world.objects.has_component::<Player>(&p) || is_dead(world, p) {
            return false;
        }
        if p != player {
            let p_clan = clan_of_or_zero(world, p);
            let fits = match group {
                Group::Party => same_party(world, p, player),
                Group::Clan => p_clan != 0 && p_clan == clan_id,
                Group::PartyOrClan => {
                    (clan_id != 0 && p_clan == clan_id) || same_party(world, p, player)
                }
                // Only the DEAD_* sweep groups by command channel.
                Group::Alliance => false,
            };
            if !fits {
                return false;
            }
        }
        if !passes_affect_object(world, caster_oid, p, skill.affect_object) {
            return false;
        }
        affected += 1;
        true
    };

    let mut out = Vec::new();
    if filter(target_oid) {
        out.push(target_oid);
    }
    for candidate in candidates(world, target_oid) {
        if candidate == target_oid || !crate::game_loop::helpers::is_playable(world, candidate) {
            continue;
        }
        let in_range =
            maybe_position(world, candidate).is_some_and(|pos| within(&origin, &pos, range));
        if in_range && filter(candidate) {
            out.push(candidate);
        }
    }
    out
}

/// `Party.java`'s NPC branch: the target NPC and the living NPCs around it
/// that it may not attack (`n.isAutoAttackable(npc)`), the caster aside.
fn sweep_npc_party(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    origin: &Position,
) -> Vec<i32> {
    let mut affected = 0;
    let mut filter = |n: i32| -> bool {
        if limit > 0 && affected >= limit {
            return false;
        }
        if is_dead(world, n)
            || crate::game_loop::combat::target::is_auto_attackable(world, target_oid, n)
            || !passes_affect_object(world, caster_oid, n, skill.affect_object)
        {
            return false;
        }
        affected += 1;
        true
    };
    let mut out = Vec::new();
    if filter(target_oid) {
        out.push(target_oid);
    }
    let Some(region) = region_cell_of(world, target_oid) else {
        return out;
    };
    for n in world.npcs_visible_from(region) {
        if n == target_oid || n == caster_oid || !crate::game_loop::helpers::is_npc(world, n) {
            continue;
        }
        let in_range =
            maybe_position(world, n).is_some_and(|pos| within(origin, &pos, skill.affect_range));
        if in_range && filter(n) {
            out.push(n);
        }
    }
    out
}

/// `DeadPledge.java` / `DeadParty.java` / `DeadUnion.java` /
/// `DeadPartyPledge.java` — the mass-resurrect fan-out: the **corpses** of the
/// target's group within `affect_range`.
///
/// Three things separate it from [`sweep_group`], and each one matters:
/// - a candidate qualifies **because** it is dead (`!p.isDead()` → drop);
/// - the **origin itself is filtered**, not assumed in. Mass Resurrection is
///   `targetType SELF`, so the origin is the living caster, who fails the
///   dead test and is correctly left out of their own resurrection;
/// - the affect limit therefore counts from 0, not from 1.
///
/// Java tests the origin first, then sweeps the playables within
/// `affect_range` of it (a radius of 0 finds nobody). Its sweep also lets a
/// summon through when its *owner* is a corpse of the group (`plbl.asPlayer()`
/// is the owner) and then resurrects the summon; the port takes players only,
/// which is what a mass resurrection means.
fn sweep_dead_group(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
    group: Group,
) -> Vec<i32> {
    if !crate::game_loop::helpers::is_playable(world, target_oid) {
        return Vec::new();
    }
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let player = crate::game_loop::combat::pvp::acting_player(world, target_oid);
    let range = skill.affect_range;

    let same_group = |oid: i32| -> bool {
        if oid == player {
            return true;
        }
        match group {
            Group::Clan => same_clan(world, oid, player),
            // A command channel widens `Alliance` past the single party (Java
            // compares the two parties' `getCommandChannel()`); `Party` stops
            // at the party itself.
            Group::Party => same_party(world, oid, player),
            Group::Alliance => {
                same_party(world, oid, player) || same_command_channel(world, oid, player)
            }
            Group::PartyOrClan => same_clan(world, oid, player) || same_party(world, oid, player),
        }
    };

    let others = world.in_game_player_oids().filter(|&oid| oid != target_oid);
    let mut out = Vec::new();
    let mut affected = 0;
    for oid in std::iter::once(target_oid).chain(others) {
        if limit > 0 && affected >= limit {
            break;
        }
        if !world.objects.has_component::<Player>(&oid) || !is_dead(world, oid) || !same_group(oid)
        {
            continue;
        }
        // The origin is tested without a range; the sweep measures from it.
        if oid != target_oid
            && !maybe_position(world, oid).is_some_and(|pos| within(&origin, &pos, range))
        {
            continue;
        }
        if !passes_affect_object(world, caster_oid, oid, skill.affect_object) {
            continue;
        }
        out.push(oid);
        affected += 1;
    }
    out
}

/// `RangeSortByHp.java` — a radius sweep around the target, handed back from
/// the lowest HP percent to the highest.
///
/// It is not [`sweep_radius`] with a sort bolted on. The filter has no LOS leg
/// and no corpse exemption, and the **target runs through it like everyone
/// else** — affect object included — rather than being seeded. The limit is
/// also spent *while collecting* (the filter counts as it goes), so with more
/// candidates than the limit Java sorts the first ones the world sweep found,
/// not the most wounded in range; and the target, tested last, is the one
/// that falls off.
fn sweep_sorted_by_hp(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let mut affected = 0;
    let mut filter = |c: i32| -> bool {
        if limit > 0 && affected >= limit {
            return false;
        }
        if creature_dead(world, c) {
            return false;
        }
        if c == caster_oid && target_oid != caster_oid {
            return false;
        }
        if !passes_affect_object(world, caster_oid, c, skill.affect_object) {
            return false;
        }
        affected += 1;
        true
    };

    let mut out = Vec::new();
    for candidate in candidates(world, target_oid) {
        if candidate == target_oid {
            continue;
        }
        let in_range = maybe_position(world, candidate)
            .is_some_and(|pos| within(&origin, &pos, skill.affect_range));
        if in_range && filter(candidate) {
            out.push(candidate);
        }
    }
    // "Add object of origin since its skipped in the getVisibleObjects method."
    if filter(target_oid) {
        out.push(target_oid);
    }
    // `Comparator.comparingInt(Creature::getCurrentHpPercent)` — a stable sort
    // on `(int) ((currentHp * 100) / maxHp)`, multiplied before dividing. A
    // door keeps its HP on the `Door` itself.
    out.sort_by_key(|&oid| {
        if let Some(door) = world
            .objects
            .get_component::<crate::model::door::Door>(&oid)
        {
            let max = world
                .data
                .door_data
                .get(door.door_id)
                .map_or(0, |t| t.hp_max);
            return if max > 0 {
                (door.current_hp as f64 * 100.0 / max as f64) as i32
            } else {
                0
            };
        }
        world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&oid)
            .filter(|v| v.max_hp > 0)
            .map_or(0, |v| (v.cur_hp * 100.0 / v.max_hp as f64) as i32)
    });
    out
}

/// `SummonExceptMaster.java` — the servitor and pet of the target's acting
/// player, alive, within `affect_range` of the target. The owner is never in it.
///
/// `LocationUtil.checkIfInRange(affectRange, c, target, true)`: 3D, the
/// radius padded with both collision radii; 0 means no range test.
fn sweep_summons(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    // `target.isPlayable()` — a player or one of their summons.
    let owner = crate::game_loop::servitor::owner_of(world, target_oid).unwrap_or(target_oid);
    if !world.objects.has_component::<Player>(&owner) {
        return Vec::new();
    }
    let Some(origin) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let range = skill.affect_range;
    // `getServitorsAndPets()` — the servitors first, then the pet.
    let summons = crate::game_loop::servitor::servitors_of(world, owner)
        .into_iter()
        .chain(crate::game_loop::servitor::pet_of(world, owner));

    let radius = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::space::Collision>(&oid)
            .map_or(0, |c| c.radius as i32)
    };
    let mut out = Vec::new();
    for summon in summons {
        if is_dead(world, summon) {
            continue;
        }
        let reach = range + radius(summon) + radius(target_oid);
        let in_range =
            maybe_position(world, summon).is_some_and(|pos| within(&origin, &pos, reach));
        if range > 0 && !in_range {
            continue;
        }
        if !passes_affect_object(world, caster_oid, summon, skill.affect_object) {
            continue;
        }
        out.push(summon);
        if limit > 0 && out.len() as i32 >= limit {
            break;
        }
    }
    out
}

/// `StaticObjectScope.java` — the doors and static objects within
/// `affect_range` of the target (`c.isDoor() || c instanceof StaticObject`).
/// The target itself is tested first, so a `SELF` cast drops its own caster
/// for being neither.
fn sweep_static_objects(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let (Some(origin), Some(region)) = (
        maybe_position(world, target_oid),
        region_cell_of(world, target_oid),
    ) else {
        return Vec::new();
    };
    let is_static = |oid: i32| {
        world
            .objects
            .has_component::<crate::model::door::Door>(&oid)
            || world
                .objects
                .has_component::<crate::model::static_object::StaticObj>(&oid)
    };

    let mut out = Vec::new();
    let mut statics = world.doors_visible_from(region);
    statics.extend(world.statics_visible_from(region));
    statics.retain(|&d| d != target_oid);
    for candidate in std::iter::once(target_oid).chain(statics) {
        if limit > 0 && out.len() as i32 >= limit {
            break;
        }
        if !is_static(candidate) || creature_dead(world, candidate) {
            continue;
        }
        let in_range = maybe_position(world, candidate)
            .is_some_and(|pos| within(&origin, &pos, skill.affect_range));
        if candidate != target_oid && !in_range {
            continue;
        }
        if !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        out.push(candidate);
    }
    out
}

/// The GROUND branch of `PointBlank.java` and `Range.java` — everything within
/// `affect_range` of the **stored world position** (3D,
/// `isInsideRadius3D(worldPosition, …)`), with the handler's filter on top.
/// The two filters differ only in their dead leg (see [`sweep_radius`]); the
/// rest of Range's (the caster unless targeted, the affect-object bypass for
/// the target) concerns the caster sentinel, whom the sweep skips anyway.
///
/// The result never contains the caster: they are the ground cast's sentinel
/// "target", Java's world sweep skips its origin object, and no origin test
/// re-adds them — so a Volcano cannot burn its own caster even with an `ALL`
/// affect object. A caster with no stored position sweeps nothing (Java's
/// `worldPosition != null` gate; non-players never have one).
fn sweep_ground(
    world: &World,
    caster_oid: i32,
    skill: &Skill,
    limit: i32,
    centre: Centre,
) -> Vec<i32> {
    let keeps_dead = match centre {
        Centre::Target => corpse_skill(skill),
        Centre::PointBlank => skill.affect_object == AffectObject::DeadNpcBody,
    };
    let Some(gp) = world
        .objects
        .get_component::<crate::model::components::space::GroundSkillTarget>(&caster_oid)
        .copied()
    else {
        return Vec::new();
    };
    let point = Position {
        x: gp.x,
        y: gp.y,
        z: gp.z,
        heading: 0,
    };
    // LOS runs `canSeeTarget(target, c)` and the target sentinel is the
    // caster, so it is measured from the caster's own position.
    let Some(caster_pos) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut affected = 0;
    for candidate in candidates(world, caster_oid) {
        if candidate == caster_oid {
            continue; // Java's sweep skips its origin object.
        }
        if limit > 0 && affected >= limit {
            break;
        }
        if creature_dead(world, candidate) && !keeps_dead {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if !within(&point, &pos, skill.affect_range) {
            continue;
        }
        if !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        if !crate::game_loop::space::position::can_see_object(
            world,
            caster_oid,
            &caster_pos,
            candidate,
            &pos,
        ) {
            continue;
        }
        out.push(candidate);
        affected += 1;
    }
    out
}

/// `Fan.java` / `FanPB.java` — an arc of `fan_range[3]` degrees around the
/// caster's heading (rotated by `fan_range[1]`), radius `fan_range[2]`.
///
/// The primary target gets no free pass through the *geometry*: a fan cast at
/// a target behind the caster misses it (Java runs the same filter over
/// everyone; only the affect-object check is bypassed for the target, FAN
/// only). Two quirks ported as written:
///
/// - **No wrap-around normalization** on the angle test. `angle_from` returns
///   [0, 360), so a caster whose heading maps to 350° does *not* hit a target
///   at bearing 10° (|10 − 350| = 340 > half-angle) even though it is 20°
///   away — the live server misses across the 0°/360° seam and so does this.
/// - `fanHalfAngle = fanAngle / 2` is **integer division** widened to double
///   (a 35° fan tests against 17.0, not 17.5).
///
/// FAN also runs the filter over the caster themselves ("including origin
/// itself") — self-bearing is `atan2(0,0) = 0°`, so that passes only when
/// `headingDeg + startDeg` lands inside the half-angle, and NOT_FRIEND drops
/// the caster anyway; ported literally rather than special-cased. LOS is
/// measured from the **caster** (unlike RANGE, which measures from the
/// target).
fn sweep_fan(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let pb = skill.affect_scope == AffectScope::FanPointBlank;
    let Some(origin) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };
    let heading_deg = heading_to_degree(origin.heading);
    let start_deg = skill.fan_range[1] as f64;
    let radius = skill.fan_range[2];
    let half_angle = (skill.fan_range[3] / 2) as f64;

    let mut out = Vec::new();
    let mut affected = 0;
    // FAN tests the origin explicitly before the sweep; FAN_PB doesn't.
    let mut pool = if pb { Vec::new() } else { vec![caster_oid] };
    pool.extend(
        candidates(world, caster_oid)
            .into_iter()
            .filter(|&c| c != caster_oid),
    );
    for candidate in pool {
        if limit > 0 && affected >= limit {
            break;
        }
        // FAN_PB has no corpse-target exemption: the dead are always dropped.
        if creature_dead(world, candidate) && (pb || !corpse_skill(skill)) {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if candidate != caster_oid && !within(&origin, &pos, radius) {
            continue;
        }
        if (angle_from(&origin, &pos) - (heading_deg + start_deg)).abs() > half_angle {
            continue;
        }
        // FAN bypasses the friend/foe filter for the primary target; FAN_PB
        // checks everyone ("without taking target into account").
        if (pb || candidate != target_oid)
            && !passes_affect_object(world, caster_oid, candidate, skill.affect_object)
        {
            continue;
        }
        if !crate::game_loop::space::position::can_see_object(
            world, caster_oid, &origin, candidate, &pos,
        ) {
            continue;
        }
        out.push(candidate);
        affected += 1;
    }
    out
}

/// `Square.java` / `SquarePB.java` — a `fan_range[2]` × `fan_range[3]`
/// rectangle extending from the caster along their heading (rotated by
/// `fan_range[1]`).
///
/// The rect test is Java's exact expression — rotate the candidate by the
/// negated heading around the caster, then compare against an axis-aligned
/// rect at `(x, y − width/2)` — including the integer division in `width / 2`
/// and the `(int)` truncation of the rotated coordinates. The strict `>`
/// against `rectX` means the caster's own corner position never passes, so
/// Java's origin self-test is dead code here; running the same filter
/// reproduces that for free. LOS from the caster, like FAN.
fn sweep_square(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let pb = skill.affect_scope == AffectScope::SquarePointBlank;
    let Some(origin) = maybe_position(world, caster_oid) else {
        return Vec::new();
    };
    let length = skill.fan_range[2];
    let width = skill.fan_range[3];
    // Java: `(int) Math.sqrt(len² + w²)` — the radius handed to the world
    // sweep, truncated.
    let radius = (((length * length) + (width * width)) as f64).sqrt() as i32;
    let rect_x = origin.x;
    let rect_y = origin.y - (width / 2);
    let heading = (skill.fan_range[1] as f64 + heading_to_degree(origin.heading)).to_radians();
    let (sin, cos) = (-heading).sin_cos();

    let mut out = Vec::new();
    let mut affected = 0;
    let mut pool = if pb { Vec::new() } else { vec![caster_oid] };
    pool.extend(
        candidates(world, caster_oid)
            .into_iter()
            .filter(|&c| c != caster_oid),
    );
    for candidate in pool {
        if limit > 0 && affected >= limit {
            break;
        }
        if creature_dead(world, candidate) && (pb || !corpse_skill(skill)) {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if candidate != caster_oid && !within(&origin, &pos, radius) {
            continue;
        }
        let xp = (pos.x - origin.x) as f64;
        let yp = (pos.y - origin.y) as f64;
        let xr = (origin.x as f64 + (xp * cos) - (yp * sin)) as i32;
        let yr = (origin.y as f64 + (xp * sin) + (yp * cos)) as i32;
        if !(xr > rect_x && xr < rect_x + length && yr > rect_y && yr < rect_y + width) {
            continue;
        }
        if (pb || candidate != target_oid)
            && !passes_affect_object(world, caster_oid, candidate, skill.affect_object)
        {
            continue;
        }
        if !crate::game_loop::space::position::can_see_object(
            world, caster_oid, &origin, candidate, &pos,
        ) {
            continue;
        }
        out.push(candidate);
        affected += 1;
    }
    out
}

/// `RingRange.java` — an annulus around the **target**: inside `affect_range`
/// (3D, the world sweep's bound) but not inside `fan_range[2]` of the target
/// (2D, Java's `isInsideRadius2D`).
///
/// The epicenter target is never affected: the world sweep skips its own
/// origin object, and the 2D inner-radius test would drop it anyway — that is
/// the donut hole. No corpse exemption, no affect-object bypass for anyone,
/// and LOS is measured from the **target** (like RANGE).
fn sweep_ring(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    limit: i32,
) -> Vec<i32> {
    let Some(centre) = maybe_position(world, target_oid) else {
        return Vec::new();
    };
    let range = skill.affect_range;
    let start_range = skill.fan_range[2];

    let mut out = Vec::new();
    let mut affected = 0;
    for candidate in candidates(world, target_oid) {
        if candidate == target_oid {
            continue; // Java's sweep skips its origin object.
        }
        if limit > 0 && affected >= limit {
            break;
        }
        if creature_dead(world, candidate) {
            continue;
        }
        let Some(pos) = maybe_position(world, candidate) else {
            continue;
        };
        if !within(&centre, &pos, range) {
            continue;
        }
        // "Targets before the start range are unaffected."
        if within_2d(&centre, &pos, start_range) {
            continue;
        }
        if !passes_affect_object(world, caster_oid, candidate, skill.affect_object) {
            continue;
        }
        if !crate::game_loop::space::position::can_see_object(
            world, caster_oid, &centre, candidate, &pos,
        ) {
            continue;
        }
        out.push(candidate);
        affected += 1;
    }
    out
}

/// Java `Util.convertHeadingToDegree` — client heading units (0..65536, 0 =
/// east, counter-clockwise) to degrees, with Java's exact divisor.
pub(crate) fn heading_to_degree(heading: i32) -> f64 {
    heading as f64 / 182.044444444
}

/// Java `Util.calculateAngleFrom` — the world-plane bearing from `a` to `b`
/// in degrees, normalized to [0, 360).
fn angle_from(a: &Position, b: &Position) -> f64 {
    let mut deg = ((b.y - a.y) as f64).atan2((b.x - a.x) as f64).to_degrees();
    if deg < 0.0 {
        deg += 360.0;
    }
    deg
}

/// 2D radius test (Java `isInsideRadius2D`).
fn within_2d(a: &Position, b: &Position, range: i32) -> bool {
    let (dx, dy) = ((a.x - b.x) as f64, (a.y - b.y) as f64);
    dx * dx + dy * dy <= (range as f64) * (range as f64)
}

/// Every creature that could be swept up around `centre_oid` — the port's
/// stand-in for `World.forEachVisibleObjectInRange(…, Creature.class, …)`'s
/// candidate set: NPCs, players, and the doors and static objects, which are
/// `Creature`s in Java too. Whether a door or a static object is then taken is
/// the handler's filter and the affect object's call (a `NOT_FRIEND` sweep
/// takes a door only when `isAutoAttackable` says so, a siege gate).
fn candidates(world: &World, centre_oid: i32) -> Vec<i32> {
    let Some(region) = region_cell_of(world, centre_oid) else {
        return Vec::new();
    };
    let mut out = world.npcs_visible_from(region);
    out.extend(world.in_game_player_oids().filter(|oid| {
        world
            .objects
            .get_component::<RegionCell>(oid)
            .is_some_and(|r| regions_adjacent(region, r.0))
    }));
    out.extend(world.doors_visible_from(region));
    out.extend(world.statics_visible_from(region));
    out
}

/// Java's dead-target exemption: only the corpse target types (`NPC_BODY`,
/// `PC_BODY`) keep dead creatures in the affected set. The `*_PB` geometric
/// scopes don't grant it — they drop the dead unconditionally.
fn corpse_skill(skill: &Skill) -> bool {
    matches!(skill.target_type, TargetType::NpcBody | TargetType::PcBody)
}

/// Java `creature.isMonster()` as `Skill.getTargetsAffected` reads it: a
/// `Monster` instance. A tamed beast is one in Java too (`TamedBeast extends
/// FeedableBeast extends Monster`), which would strip its owner from every buff
/// it exists to cast; the port leaves it out, which is what the rule means.
fn is_monster(world: &World, oid: i32) -> bool {
    npc_template(world, oid).is_some_and(|t| t.is_monster() && t.type_name != "TamedBeast")
}

/// `Creature.isDead()` over the creatures a scope may meet: a door is dead
/// when breached, a static object never, and anything else by its `Vitals`.
fn creature_dead(world: &World, oid: i32) -> bool {
    if let Some(door) = world
        .objects
        .get_component::<crate::model::door::Door>(&oid)
    {
        return door.current_hp <= 0;
    }
    if world
        .objects
        .has_component::<crate::model::static_object::StaticObj>(&oid)
    {
        return false;
    }
    is_dead(world, oid)
}

/// 3D radius test (Java `isInsideRadius3D`).
fn within(a: &Position, b: &Position, range: i32) -> bool {
    crate::geo::distance::dist3d_xyz(a.x, a.y, a.z, b.x, b.y, b.z) <= range as f64
}

/// `handlers/targethandlers/affectobject/*` — the friend/foe filter.
///
/// `Friend` and `NotFriend` are separate handlers with their own legs; see
/// [`is_friend`] and [`not_friend`].
pub(crate) fn passes_affect_object(
    world: &World,
    caster_oid: i32,
    candidate: i32,
    object: AffectObject,
) -> bool {
    match object {
        AffectObject::All | AffectObject::Other => true,
        AffectObject::NotFriend => not_friend(world, caster_oid, candidate, false),
        AffectObject::Friend => is_friend(world, caster_oid, candidate),
        // `NotFriendPc` / `FriendPc` open with `!target.isPlayer()`: a summon,
        // a monster or an NPC is neither. `FriendPc`'s last line, for a caster
        // that is no player's, reads `isAutoAttackable` without the `!`
        // `Friend` has; the port keeps `Friend`'s (plan F277).
        AffectObject::NotFriendPc => {
            world.objects.has_component::<Player>(&candidate)
                && not_friend(world, caster_oid, candidate, true)
        }
        AffectObject::FriendPc => {
            world.objects.has_component::<Player>(&candidate)
                && is_friend(world, caster_oid, candidate)
        }
        AffectObject::Clan => clan_object(world, caster_oid, candidate),
        // `UndeadRealEnemy.checkAffectedObject` — "you are not an enemy of
        // yourself", then `isUndead() && isAutoAttackable(creature)`.
        // `isUndead()` is `Creature`-false and `Npc`-true-when-race-UNDEAD, so
        // a player is never caught by this even standing in the middle of it.
        AffectObject::UndeadRealEnemy => {
            caster_oid != candidate
                && world
                    .objects
                    .get_component::<crate::model::npc::Npc>(&candidate)
                    .and_then(|n| world.data.npc_data.get(n.npc_id))
                    .is_some_and(|t| t.race == Some(crate::enums::Race::Undead.ordinal()))
                && crate::game_loop::combat::target::is_auto_attackable(
                    world, caster_oid, candidate,
                )
        }
        // `Invisible.checkAffectedObject` — `target.isInvisible()`: `//hide`,
        // the `Hide` effect and the olympiad observer all set the same flag.
        // F42: and a trap the caster cannot see. Java's traps are hidden by
        // `canBeSeen`, never `isInvisible()`, so Detect Trap, Find Trap and
        // Flare reached none.
        AffectObject::Invisible => {
            world
                .objects
                .get_component::<crate::model::components::player::AdminFlags>(&candidate)
                .is_some_and(|f| f.hidden)
                || (crate::game_loop::skills::trap::is_trap(world, candidate)
                    && !crate::game_loop::skills::trap::can_be_seen(world, candidate, caster_oid))
        }
        // `ObjectDeadNpcBody.checkAffectedObject`: `target.isNpc()`, which a
        // pet or servitor is not.
        AffectObject::DeadNpcBody => {
            caster_oid != candidate
                && crate::game_loop::helpers::is_npc(world, candidate)
                && is_dead(world, candidate)
        }
        // `HiddenPlace.checkAffectedObject` is `return false`.
        AffectObject::HiddenPlace => false,
        // `WyvernObject.checkAffectedObject` —
        // `isInCategory(WYVERN_GROUP, target.getId())`.
        AffectObject::WyvernObject => world
            .objects
            .get_component::<crate::model::npc::Npc>(&candidate)
            .is_some_and(|n| world.data.categories.contains("WYVERN_GROUP", n.npc_id)),
    }
}

/// `Clan.checkAffectedObject`: the caster itself; for a player caster (a
/// summon's owner) a target of the same clan — `target.getClan()`, which only
/// a player has; for an NPC caster an NPC target in its faction
/// (`Npc.isInMyClan`: the caster's `ALL` takes everyone).
fn clan_object(world: &World, caster_oid: i32, candidate: i32) -> bool {
    if caster_oid == candidate {
        return true;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
    if world.objects.has_component::<Player>(&player) {
        let clan = clan_of_or_zero(world, player);
        return clan != 0 && clan == clan_of_or_zero(world, candidate);
    }
    if !crate::game_loop::helpers::is_npc(world, caster_oid)
        || !crate::game_loop::helpers::is_npc(world, candidate)
    {
        return false;
    }
    let (Some(mine), Some(theirs)) = (
        npc_template(world, caster_oid),
        npc_template(world, candidate),
    ) else {
        return false;
    };
    !mine.clans.is_empty()
        && !theirs.clans.is_empty()
        && mine
            .clans
            .iter()
            .any(|c| c == "ALL" || theirs.clans.contains(c))
}

/// `NotFriend.checkAffectedObject` — **not the complement of [`is_friend`]**.
/// Java ships the two as separate handlers with different legs in a different
/// order, and deriving one from the other is what this used to do:
///
/// ```java
/// if (creature == target) return false;
/// if ((player != null) && (targetPlayer != null))
/// {
///     if (player == targetPlayer) return false;
///     if (target.isInsidePeaceZone(player) && !player.getAccessLevel().allowPeaceAttack()) return false;
///     if (Config.ALT_COMMAND_CHANNEL_FRIENDS && sameCommandChannelLeader) return false;
///     if (samePartyLeader) return false;
///     if (player.isOnEvent() && !player.isOnSoloEvent() && (player.getTeam() == target.getTeam())) return false;
///     if (targetPlayer.inObserverMode()) return false;
///     if (target.isInsideZone(SIEGE)) return !player.isSiegeFriend(targetPlayer);
///     if (bothInPvpZoneAndNeitherInSiege) return true;
///     if (sameDuel) return true;
///     if (sameOlympiadGame) return true;
///     if (sameClan) return false;
///     if (mutualClanWar) return true;
///     if ((player.getAllyId() != 0) && (player.getAllyId() == targetPlayer.getAllyId())) return false;
///     …
///     return (targetPlayer.getPvpFlag() > 0) || (targetPlayer.getReputation() < 0);
/// }
/// return target.isAutoAttackable(creature);
/// ```
///
/// **The last line is the one that was missing.** Falling out of every other
/// leg, a player is a valid hostile target only if they are *flagged* or a
/// *PK*. The port answered `!is_friend(...)`, which makes a neutral, unflagged,
/// non-PK stranger a valid target — so every one of the **69 learnable
/// `NOT_FRIEND` skills** swept innocent bystanders into an AoE anywhere outside
/// a peace zone.
fn not_friend(world: &World, caster_oid: i32, candidate: i32, players_only: bool) -> bool {
    if caster_oid == candidate {
        return false;
    }
    let caster = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
    let target = crate::game_loop::combat::pvp::acting_player(world, candidate);
    let both_players = world.objects.has_component::<Player>(&caster)
        && world.objects.has_component::<Player>(&target);
    if !both_players {
        // J, fixed: a `Folk` NPC that a script spawns as a hazard (Trasken's
        // poison cloud 18998, the Crystal Caverns fire region 19161) casts a
        // harmful NOT_FRIEND sweep, but `Player.isAutoAttackable` answers
        // `false` to any non-monster, non-guard NPC for a lawful player, so
        // in Java the hazard never touches one. A `Folk` caster's harmful
        // sweep takes playables.
        if !crate::game_loop::helpers::is_playable(world, caster_oid)
            && crate::game_loop::helpers::is_playable(world, candidate)
            && crate::game_loop::npc::npc_template(world, caster_oid)
                .is_some_and(|t| t.type_name == "Folk")
        {
            return true;
        }
        // `target.isAutoAttackable(creature)` — the arm every non-player pair
        // takes: a monster, a door, a siege object. Routed through the general
        // predicate rather than the player-scoped one, which answers `false`
        // for anything that is not a player.
        return crate::game_loop::combat::target::is_auto_attackable(world, caster_oid, candidate);
    }
    if caster == target {
        return false;
    }
    // Auto play hunting monsters (1) or NPCs (3) takes no player. Java asks
    // again before the last line, which by then only modes 0 and 2 reach.
    // `NotFriendPc` has the later question alone, see below.
    let auto_play_spares_players =
        crate::game_loop::automation::play::is_auto_playing(world, caster)
            && crate::game_loop::automation::play::settings(world, caster)
                .is_some_and(|s| matches!(s.next_target_mode, 1 | 3));
    if auto_play_spares_players && !players_only {
        return false;
    }
    // `target.isInsidePeaceZone(player) && !allowPeaceAttack`: the raw
    // candidate (a summon too) against the acting player, either side's zone.
    if crate::game_loop::space::zones::is_inside_peace_zone(world, caster, candidate) {
        return false;
    }
    if world.cfg.character.alt_command_channel_friends
        && same_command_channel(world, caster, target)
    {
        return false;
    }
    if same_party(world, caster, target) {
        return false;
    }
    // `isOnEvent() && !isOnSoloEvent() && (getTeam() == target.getTeam())` —
    // the TvT team check. `events::tvt::team_of` answers 0 for anyone not in a
    // running event, so two bystanders never read as team-mates.
    if crate::game_loop::events::tvt::same_team(world, caster, target) {
        return false;
    }
    // `targetPlayer.inObserverMode()`: the Broadcasting Tower's spectator and
    // the Olympiad's alike.
    if world
        .objects
        .has_component::<crate::model::components::player::OlympiadObserver>(&target)
        || world
            .objects
            .has_component::<crate::model::components::player::Observing>(&target)
    {
        return false;
    }
    // A siege zone decides on its own terms and short-circuits the rest.
    // `ZoneId.SIEGE` is set on anyone inside a running siege's zone.
    if crate::game_loop::combat::pvp::active_siege_residence(world, candidate).is_some() {
        return !crate::game_loop::combat::pvp::is_siege_friend(world, caster, target);
    }
    // `isInsideZone(PVP) && !isInsideZone(SIEGE)` on the creatures themselves:
    // an arena.
    let arena = |oid: i32| {
        crate::game_loop::combat::pvp::in_pvp_zone(world, oid)
            && crate::game_loop::combat::pvp::active_siege_residence(world, oid).is_none()
    };
    if arena(caster_oid) && arena(candidate) {
        return true;
    }
    let duel_of = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::social::DuelRef>(&oid)
            .map(|d| d.0)
    };
    if matches!((duel_of(caster), duel_of(target)), (Some(a), Some(b)) if a == b) {
        return true;
    }
    // `isInOlympiadMode() && sameGameId` — one running match holds exactly two
    // players here, so "both in a match" and "in the same match" coincide.
    if crate::game_loop::olympiad::matches::same_match(world, caster, target) {
        return true;
    }
    if same_clan(world, caster, target) {
        return false;
    }
    if mutual_clan_war(world, caster, target) {
        return true;
    }
    let ally_of = |oid: i32| {
        clans::clan_of(world, oid)
            .and_then(|cid| world.clans.get(&cid))
            .map(|c| c.ally_id)
            .unwrap_or(0)
    };
    let (a, b) = (ally_of(caster), ally_of(target));
    if a != 0 && a == b {
        return false;
    }
    // The fallthrough: only a flagged player or a PK is fair game.
    let flagged = world
        .objects
        .get_component::<crate::model::components::combat::PvpState>(&target)
        .is_some_and(|s| s.flag > 0);
    let pk = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.reputation < 0);
    // "Auto play target mode check": `NotFriendPc` spares only the unflagged
    // (`getPvpFlag() == 0 || getReputation() > -1`), so a flagged player is
    // still caught when at war, in a duel or in an arena above.
    if auto_play_spares_players && (!flagged || !pk) {
        return false;
    }
    // "At this point summon should be prevented from attacking friendly
    // targets": a summon's own target is an enemy once every friendly leg
    // above has passed on it. `creature.getTarget()` is the cast's aim.
    // `NotFriendPc` has no such leg.
    if players_only {
        return flagged || pk;
    }
    let summons_aim = crate::game_loop::servitor::owner_of(world, caster_oid).and_then(|_| {
        world
            .objects
            .get_component::<crate::model::components::combat::Casting>(&caster_oid)
            .map(|c| c.0.target_object_id)
    });
    if summons_aim == Some(candidate) {
        return true;
    }
    flagged || pk
}

/// The party this player belongs to, if any.
fn party_of(world: &World, object_id: i32) -> Option<u32> {
    world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&object_id)
        .map(|r| r.0)
}

/// The command channel a **party** belongs to, if any.
fn command_channel_of(world: &World, party_id: u32) -> Option<u32> {
    world
        .command_channels
        .iter()
        .find(|(_, cc)| cc.parties.contains(&party_id))
        .map(|(&id, _)| id)
}

/// Two players whose parties share a command channel (Java compares the two
/// channels' `getLeaderObjectId()`; one channel has one leader, so comparing
/// the channels themselves is the same test).
fn same_command_channel(world: &World, a: i32, b: i32) -> bool {
    let channel = |oid: i32| party_of(world, oid).and_then(|p| command_channel_of(world, p));
    matches!((channel(a), channel(b)), (Some(x), Some(y)) if x == y)
}

/// `Clan.isAtWarWith(other) && other.isAtWarWith(clan)` — Java requires the war
/// to be **mutual**, so a one-sided declaration does not open an AoE.
fn mutual_clan_war(world: &World, a: i32, b: i32) -> bool {
    let (Some(x), Some(y)) = (clans::clan_of(world, a), clans::clan_of(world, b)) else {
        return false;
    };
    clans::wars::at_war_between(world, x, y)
}

/// `Friend.checkAffectedObject`. Between two players: the caster, the same
/// command channel (with `AltCommandChannelFriends`), party, clan or alliance,
/// the same side of a siege, and otherwise any neutral player, neither flagged
/// nor a PK; never one met in an arena, a duel or an Olympiad match, nor a
/// clan at war. With an NPC on either side it is whoever the caster may not
/// attack — a monster's friends are the other monsters — and a monster is
/// never a player's friend.
fn is_friend(world: &World, caster_oid: i32, candidate: i32) -> bool {
    // The zone legs read the creatures themselves.
    let (raw_caster, raw_candidate) = (caster_oid, candidate);
    // Java's friend tests run on `getActingPlayer()` — an owned summon (a
    // symbol totem, a servitor) counts as its owner, so a Day of Doom seal
    // never curses the player who dropped it, or their party/clan.
    let caster_oid = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
    let candidate = crate::game_loop::combat::pvp::acting_player(world, candidate);
    if caster_oid == candidate {
        return true;
    }
    let is_player = |oid: i32| world.objects.has_component::<Player>(&oid);
    if !is_player(caster_oid) || !is_player(candidate) {
        let monster = npc_template(world, candidate).is_some_and(|t| t.is_monster());
        return !(is_player(caster_oid) && monster)
            && !crate::game_loop::combat::target::is_auto_attackable(world, caster_oid, candidate);
    }
    let (caster, target) = (caster_oid, candidate);
    if world.cfg.character.alt_command_channel_friends
        && same_command_channel(world, caster, target)
    {
        return true;
    }
    if same_party(world, caster, target) {
        return true;
    }
    // A siege zone counts as `ZoneId.PVP` while its siege runs, for anyone
    // standing in it.
    if crate::game_loop::combat::pvp::inside_pvp_zone(world, raw_caster)
        && crate::game_loop::combat::pvp::inside_pvp_zone(world, raw_candidate)
    {
        return false;
    }
    let duel_of = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::components::social::DuelRef>(&oid)
            .map(|d| d.0)
    };
    if matches!((duel_of(caster), duel_of(target)), (Some(a), Some(b)) if a == b) {
        return false;
    }
    if crate::game_loop::olympiad::matches::same_match(world, caster, target) {
        return false;
    }
    if clans::clan_of(world, caster).is_some() {
        if same_clan(world, caster, target) {
            return true;
        }
        if mutual_clan_war(world, caster, target) {
            return false;
        }
    }
    let ally_of = |oid: i32| {
        clans::clan_of(world, oid)
            .and_then(|cid| world.clans.get(&cid))
            .map_or(0, |c| c.ally_id)
    };
    let ally = ally_of(caster);
    if ally != 0 && ally == ally_of(target) {
        return true;
    }
    if crate::game_loop::combat::pvp::active_siege_residence(world, raw_candidate).is_some() {
        return crate::game_loop::combat::pvp::is_siege_friend(world, caster, target);
    }
    let flagged = world
        .objects
        .get_component::<crate::model::components::combat::PvpState>(&target)
        .is_some_and(|s| s.flag > 0);
    let pk = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.reputation < 0);
    !flagged && !pk
}

fn same_party(world: &World, a: i32, b: i32) -> bool {
    matches!((party_of(world, a), party_of(world, b)), (Some(x), Some(y)) if x == y)
}

fn same_clan(world: &World, a: i32, b: i32) -> bool {
    let ca = clan_of_or_zero(world, a);
    let cb = clan_of_or_zero(world, b);
    ca > 0 && ca == cb
}
