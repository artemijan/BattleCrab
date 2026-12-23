//! Target resolution: `Skill.getTarget` + the targethandler scripts as a
//! static match, plus the target-state and cast-range checks.

use crate::game_loop::npc::is_chest;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::components::space::Collision;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::model::skill::Skill;
use crate::model::skill::target::TargetType;
use crate::network::server_packets;
use crate::world::World;
/// Port of `Skill.getTarget` + the `targethandlers/{Self,Target,Enemy,
/// EnemyOnly}.java` scripts as a static match over players *and* NPCs (G9).
/// `Err(sm_id)` is the system message the caller sends alongside
/// `ActionFailed` (Java: the handlers' `sendMessage` path) — SM 109 for an
/// invalid target, SM 181 when geodata blocks line of sight.
pub(crate) fn resolve_cast_target(
    world: &World,
    caster: &Player,
    caster_pos: &Position,
    caster_target: Option<i32>,
    skill: &Skill,
    ctrl: bool,
    shift: bool,
) -> Result<i32, i16> {
    use server_packets::sm_ids;

    let resolved = match skill.target_type {
        // `None.java`: returns the caster outright. Unlike `Self`, there is no
        // peace-zone gate — a toggle is not an attack on anyone.
        TargetType::None_ => return Ok(caster.object_id),
        // `Ground.java`: validate the stored ex-0x41 world position and return
        // the caster as sentinel — the POINT_BLANK sweep re-reads the point.
        TargetType::Ground => {
            // Player-only in Java (`creature.isPlayer()`); NPC casters fall
            // through to null there, and no NPC cast path reaches here.
            let Some(gp) = world
                .objects
                .get_component::<crate::model::components::space::GroundSkillTarget>(
                    &caster.object_id,
                )
                .copied()
            else {
                // `use_magic_on` already refused the no-position case; this
                // guards the tick's quiet re-resolve.
                return Err(sm_ids::INVALID_TARGET);
            };
            // `dontMove`: shift-click refuses beyond `castRange + collision
            // radius` (2D) instead of walking — Java returns null with no
            // message; the port sends the same SM 748 the shift-refusal of a
            // creature target uses (visible refusal beats a silent one, and
            // the general out-of-range branch below never fires for a
            // self-sentinel target).
            if shift {
                let reach = skill.cast_range as f64
                    + world
                        .objects
                        .get_component::<Collision>(&caster.object_id)
                        .map(|c| c.radius)
                        .unwrap_or(0.0);
                let (dx, dy) = ((gp.x - caster_pos.x) as f64, (gp.y - caster_pos.y) as f64);
                if dx * dx + dy * dy > reach * reach {
                    return Err(
                        sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
                    );
                }
            }
            if !world.geo_of(caster.object_id).can_see_target(
                caster_pos.x,
                caster_pos.y,
                caster_pos.z,
                gp.x,
                gp.y,
                gp.z,
            ) {
                return Err(sm_ids::CANNOT_SEE_TARGET);
            }
            // `ZoneRegion.checkEffectRangeInsidePeaceZone`: a bad ground cast
            // is refused when its effect circle would clip a peace zone —
            // Java samples five points (centre + N/S/E/W at `effectRange`).
            // `!creature.isInInstance()`: never inside an instance.
            if skill.is_bad()
                && crate::game_loop::helpers::instance_of(world, caster.object_id) == 0
            {
                let r = skill.effect_range;
                let clips_peace =
                    [(0, 0), (0, r), (0, -r), (r, 0), (-r, 0)]
                        .iter()
                        .any(|&(ox, oy)| {
                            world
                                .data
                                .zone_data
                                .zones_at(gp.x + ox, gp.y + oy, gp.z)
                                .any(|z| z.kind == crate::data::zone_data::ZoneKind::Peace)
                        });
                if clips_peace {
                    return Err(sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE);
                }
            }
            return Ok(caster.object_id);
        }
        // `Self.java`: a bad (offensive) self-target skill is refused inside
        // a peace zone — SM 2167.
        TargetType::Self_ => {
            let in_peace = crate::game_loop::space::zones::has_zone_flag(
                world,
                caster.object_id,
                crate::data::zone_data::ZoneKind::Peace,
            );
            if in_peace && skill.is_bad() {
                return Err(sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE);
            }
            return Ok(caster.object_id);
        }
        // `MyParty.java`: another player in the caster's own party is taken as
        // is — no liveness or line-of-sight gate — and anything else falls
        // back to the caster.
        TargetType::MyParty => {
            return Ok(caster_target
                .filter(|&t| {
                    t != caster.object_id
                        && world.objects.has_component::<Player>(&t)
                        && crate::game_loop::party::same_party(world, caster.object_id, t)
                })
                .unwrap_or(caster.object_id));
        }
        // `Target.java`: the selected target, friend or foe, alive or dead;
        // self allowed (and self skips the LOS check — "you can always target
        // yourself"). Java asks for no Ctrl here, on a monster or anyone.
        TargetType::Target => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            if t == caster.object_id {
                return Ok(t);
            }
            t
        }
        // `Enemy.java`/`EnemyOnly.java`: not self, not a corpse (unless the
        // skill stays after death), not a door the caster may not attack even
        // with Ctrl, and `isAutoAttackable` — `|| forceUse` for `Enemy` only.
        // Monsters are always auto-attackable; a player is only when
        // flagged/PK, so hitting a clean player needs Ctrl with `Enemy` and is
        // refused outright with `EnemyOnly`.
        TargetType::Enemy | TargetType::EnemyOnly => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            if t == caster.object_id {
                return Err(sm_ids::INVALID_TARGET);
            }
            let (.., dead) = target_state(world, t).ok_or(sm_ids::INVALID_TARGET)?;
            if dead && !skill.stay_after_death {
                return Err(sm_ids::INVALID_TARGET);
            }
            // `isAutoAttackable` over players, monsters, and — during a siege —
            // castle doors, towers, HQ flags and stationed guards.
            let auto_attackable =
                crate::game_loop::combat::target::is_auto_attackable(world, caster.object_id, t);
            if !auto_attackable
                && (!ctrl
                    || skill.target_type == TargetType::EnemyOnly
                    || world.objects.has_component::<crate::model::door::Door>(&t))
            {
                return Err(sm_ids::INVALID_TARGET);
            }
            finalize_target(world, caster.object_id, t, skill.target_type, skill)?;
            // "Siege friend check." under force: a temporary ally, the target
            // read as its acting player.
            if ctrl
                && crate::game_loop::combat::pvp::is_siege_friend(
                    world,
                    caster.object_id,
                    crate::game_loop::combat::pvp::acting_player(world, t),
                )
            {
                return Err(
                    sm_ids::FORCE_ATTACK_IS_IMPOSSIBLE_AGAINST_A_TEMPORARY_ALLIED_MEMBER_DURING_A_SIEGE,
                );
            }
            return Ok(t);
        }
        // `EnemyNot.java`: "any friendly selected target" — the exact inverse
        // of `Enemy`/`EnemyOnly`'s gate, self always allowed, and **no**
        // force-use (ctrl) override; a hostile target is refused outright.
        TargetType::EnemyNot => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            if t == caster.object_id {
                return Ok(t);
            }
            if crate::game_loop::combat::target::is_auto_attackable(world, caster.object_id, t) {
                return Err(sm_ids::INVALID_TARGET);
            }
            t
        }
        // `NpcBody.java`: a dead NPC corpse. The target handler only requires
        // a dead NPC; Sweeper's spoil/owner/age/room gate is its `OpSweeper`
        // cast condition (`conditions::op_sweeper`).
        TargetType::NpcBody => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            let is_dead_npc = world
                .objects
                .get_component::<crate::model::npc::Npc>(&t)
                .is_some()
                && world
                    .objects
                    .get_component::<Vitals>(&t)
                    .is_some_and(|v| v.dead);
            if !is_dead_npc {
                return Err(sm_ids::INVALID_TARGET);
            }
            t
        }
        // `targethandlers/PcBody.java`: `if (!selectedTarget.isPlayer() &&
        // !selectedTarget.isPet())` — a dead player **or a dead pet**, which
        // is what a resurrection is cast on. The pet branch was missing, so a
        // dead pet could not be targeted at all.
        TargetType::PcBody => {
            let t = caster_target.ok_or(sm_ids::INVALID_TARGET)?;
            let is_revivable = world.objects.has_component::<Player>(&t)
                || world
                    .objects
                    .has_component::<crate::model::components::summons::PetOf>(&t);
            let is_dead = world
                .objects
                .get_component::<Vitals>(&t)
                .is_some_and(|v| v.dead);
            if !is_revivable || !is_dead {
                return Err(sm_ids::INVALID_TARGET);
            }
            t
        }
        // `targethandlers/Summon.java` — the caster's own servitor, whatever
        // they currently have selected. This is the whole Summoner support kit
        // (Servitor Heal/Recharge/shields/Haste/Wind Walk/Magic Boost and the
        // four class servitor buffs): 18 learnable skills that resolved to
        // `INVALID_TARGET` before this arm existed.
        // No liveness or line-of-sight gate follows.
        TargetType::Summon => {
            return crate::game_loop::servitor::first_servitor(world, caster.object_id)
                .ok_or(sm_ids::INVALID_TARGET);
        }
        // `targethandlers/Others.java` — the selection, with one rule: it may
        // not be the caster, and Java refuses with its own message rather than
        // the generic invalid-target one. No liveness or LOS gate follows.
        TargetType::Others => {
            let t = caster_target.ok_or(sm_ids::THAT_IS_AN_INCORRECT_TARGET)?;
            if t == caster.object_id {
                return Err(sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
            }
            return Ok(t);
        }
        // `targethandlers/DoorTreasure.java` — the selection itself is the
        // whole validation: a door or a chest passes, anything else (including
        // no selection) is `THAT_IS_AN_INCORRECT_TARGET`. Unlock is the only
        // learnable skill that uses it.
        TargetType::DoorTreasure => {
            let t = caster_target.ok_or(sm_ids::THAT_IS_AN_INCORRECT_TARGET)?;
            let is_door = world.objects.has_component::<crate::model::door::Door>(&t);
            if !is_door && !is_chest(world, t) {
                return Err(sm_ids::THAT_IS_AN_INCORRECT_TARGET);
            }
            return Ok(t);
        }
        // `targethandlers/OwnerPet.java` — `creature.getActingPlayer()`, which
        // for a **player** caster is the player themselves. No skill on this
        // dist puts OWNER_PET in a player's hands (every carrier is a pet
        // skill, resolved on the servitor path in `npc_cast`), but Java would
        // self-target here rather than refuse, so this does too.
        TargetType::OwnerPet => return Ok(caster.object_id),
        // `HolyThing.java` / `Artillery.java` / `AdvanceBase.java` /
        // `FortressFlagpole.java` — one shape: the selection passes the
        // handler's own test or the cast is `THAT_IS_AN_INCORRECT_TARGET`.
        // None of the four runs a line-of-sight or liveness gate afterwards.
        TargetType::HolyThing
        | TargetType::Artillery
        | TargetType::AdvanceBase
        | TargetType::FortressFlagpole => {
            return caster_target
                .filter(|&t| selection_fits(world, caster.object_id, t, skill.target_type))
                .ok_or(sm_ids::THAT_IS_AN_INCORRECT_TARGET);
        }
        // `MyMentor.java`: `getMentor(id).getPlayer()`, with no gate of its
        // own. A mentor out of the world is `null`, which `request` answers
        // before resolving.
        TargetType::MyMentor => {
            return my_mentor(world, caster.object_id).ok_or(sm_ids::INVALID_TARGET);
        }
        // The handlers that return null. `use_magic_on` refuses these before
        // resolving; this is the tick's quiet re-resolve.
        TargetType::Item | TargetType::WyvernTarget | TargetType::Other => {
            return Err(sm_ids::INVALID_TARGET);
        }
    };
    // Left here: `Target`, `EnemyNot`, `NpcBody`, `PcBody`. None refuses the
    // dead on its own account (the two corpse handlers want them), so the
    // target only has to exist before the closing LOS gate.
    target_state(world, resolved).ok_or(sm_ids::INVALID_TARGET)?;
    finalize_target(world, caster.object_id, resolved, skill.target_type, skill)
}

/// `MyMentor.java`'s answer for a player caster: their mentor, if in the world.
pub(crate) fn my_mentor(world: &World, caster: i32) -> Option<i32> {
    world
        .mentoring
        .mentor_of(caster)
        .filter(|m| world.objects.has_component::<Player>(m))
}

/// The outpost NPC `AdvanceBase.java` hard-codes.
const ADVANCE_BASE_NPC_ID: i32 = 36590;

/// Whether a castle's Holy Artifact — Java `isArtefact()`.
pub(crate) fn is_artefact(world: &World, oid: i32) -> bool {
    npc_template(world, oid).is_some_and(|t| t.type_name == "Artefact")
}

/// The selection test of the four handlers that take `creature.getTarget()`
/// and accept it only if it is the one kind of object the skill is for. Shared
/// by the player resolver above and [`resolve_handler_target`].
pub(crate) fn selection_fits(
    world: &World,
    caster_oid: i32,
    selected: i32,
    target_type: TargetType,
) -> bool {
    match target_type {
        TargetType::HolyThing => is_artefact(world, selected),
        // `!targetDoor.isDead() && targetDoor.isAutoAttackable(creature) &&
        // targetDoor.isEnemy()`. `Door.isAutoAttackable` wants a playable
        // attacker, a door that shows its HP, a residence whose siege zone is
        // active, and an attacker outside the owning clan; `isEnemy` repeats
        // the residence and show-HP legs.
        TargetType::Artillery => {
            let Some(door) = world
                .objects
                .get_component::<crate::model::door::Door>(&selected)
            else {
                return false;
            };
            let shows_hp = world
                .data
                .door_data
                .get(door.door_id)
                .is_some_and(|t| t.show_hp);
            let Some(castle_id) =
                crate::game_loop::combat::pvp::active_siege_residence(world, selected)
            else {
                return false;
            };
            let owner = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
            let Some(player) = world.objects.get_component::<Player>(&owner) else {
                return false;
            };
            let owner = match world.forts.get(&castle_id) {
                Some(fort) => Some(fort.owner_id),
                None => crate::game_loop::siege::owner_clan_id_opt(world, castle_id),
            };
            let owns_it = player.clan_id != 0 && owner == Some(player.clan_id);
            door.current_hp > 0 && shows_hp && !owns_it
        }
        TargetType::AdvanceBase => {
            world
                .objects
                .get_component::<crate::model::npc::Npc>(&selected)
                .is_some_and(|n| n.npc_id == ADVANCE_BASE_NPC_ID)
                && !crate::game_loop::helpers::is_dead(world, selected)
        }
        // `creature.isInsideZone(ZoneId.HQ) && creature.isInsideZone(ZoneId.FORT)`
        // and the target's name.
        TargetType::FortressFlagpole => {
            let zones = &world.data.zone_data;
            crate::game_loop::space::position::maybe_position(world, caster_oid).is_some_and(|p| {
                zones.hq_residence_at(p.x, p.y, p.z).is_some()
                    && zones.fort_zone_at(p.x, p.y, p.z).is_some()
            }) && world
                .objects
                .get_component::<crate::model::static_object::StaticObj>(&selected)
                .and_then(|s| world.data.static_object_data.get(s.static_id))
                .is_some_and(|t| t.name.contains("flagpole"))
        }
        _ => false,
    }
}

/// `Skill.getTarget(creature, selected, forceUse = false, dontMove,
/// sendMessage = false)` — the `handlers/targethandlers/*.java` scripts for
/// every caller that never forces and never messages: an NPC's AI cast, and a
/// trigger's `TargetHandler.getTarget(...)` (`dontMove` false there).
///
/// The player path with ctrl/shift and system messages lives in
/// [`resolve_cast_target`] and takes a `&Player`. `target_type` is passed
/// apart from the skill because a trigger resolves its *own* `targetType`
/// param, not the triggered skill's.
pub(crate) fn resolve_handler_target(
    world: &World,
    caster_oid: i32,
    selected_oid: i32,
    target_type: TargetType,
    skill: &Skill,
    dont_move: bool,
) -> Option<i32> {
    use crate::data::zone_data::ZoneKind;
    use crate::game_loop::combat::target;
    use crate::game_loop::helpers;
    use crate::game_loop::servitor;
    use crate::game_loop::space::zones::in_zone;

    let resolved = match target_type {
        // `None.java`: the caster outright, with no peace-zone gate.
        TargetType::None_ => return Some(caster_oid),
        // `MyParty.java`: the selection when it is another player in the
        // caster's party (Java compares the two parties' leaders), else the
        // caster — and an NPC has no party. No LOS gate.
        TargetType::MyParty => {
            let mate = selected_oid != caster_oid
                && world
                    .objects
                    .has_component::<crate::model::Player>(&selected_oid)
                && crate::game_loop::party::same_party(world, caster_oid, selected_oid);
            return Some(if mate { selected_oid } else { caster_oid });
        }
        // `Self.java`: the caster; a *bad* self skill is refused in a peace
        // zone. This is the arm that fixes point-blank mob AoEs — the cast
        // lands on the mob, and `affectScope` sweeps outward from there.
        TargetType::Self_ => {
            if skill.is_bad() && in_zone(world, caster_oid, ZoneKind::Peace) {
                return None;
            }
            return Some(caster_oid);
        }
        // `Ground.java` is gated on `creature.isPlayable()`; an NPC caster
        // falls through to null there, so NPC GROUND skills are inert in Java
        // too. A playable reaches this only through a trigger, and no trigger
        // on this dist casts a GROUND skill.
        TargetType::Ground => return None,
        // `Others.java`: the NPC's own selection, never itself, with no LOS
        // gate. No NPC on this dist casts an `OTHERS` skill, so this is inert
        // in practice.
        TargetType::Others => {
            return (selected_oid != caster_oid).then_some(selected_oid);
        }
        // `DoorTreasure.java` reads `creature.getTarget()` and accepts only a
        // door or a chest, with no further gate. No NPC on this dist casts
        // Unlock.
        TargetType::DoorTreasure => {
            let is_door = world
                .objects
                .has_component::<crate::model::door::Door>(&selected_oid);
            return (is_door || is_chest(world, selected_oid)).then_some(selected_oid);
        }
        // `Summon.java`: a player with a summon out gets `getAnyServitor()` —
        // servitors only, so a pet alone yields null — and anyone else
        // `getPet()`, which is null for an NPC and, for a player with nothing
        // out, too. That collapses to the first servitor. No LOS gate.
        TargetType::Summon => return servitor::first_servitor(world, caster_oid),
        // `Target.java`: any creature, self included (self returns early and
        // skips every gate — "you can always target yourself").
        TargetType::Target => {
            if selected_oid == caster_oid {
                return Some(caster_oid);
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        // `Enemy.java` / `EnemyOnly.java`: never self, never a corpse, and the
        // target must be auto-attackable (`forceUse` is false for an AI cast,
        // so there is no override). A monster attacker makes every player
        // auto-attackable, which is what lets a mob nuke you at all.
        TargetType::Enemy | TargetType::EnemyOnly => {
            if selected_oid == caster_oid {
                return None;
            }
            if helpers::is_dead(world, selected_oid) && !skill.stay_after_death {
                return None;
            }
            if !target::is_auto_attackable(world, caster_oid, selected_oid) {
                return None;
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        // `EnemyNot.java`: the inverse gate — a hostile target is refused, self
        // is always allowed, and the dead are not excluded (a heal may land on
        // a fresh corpse ahead of a resurrection).
        TargetType::EnemyNot => {
            if selected_oid == caster_oid {
                return Some(caster_oid);
            }
            if target::is_auto_attackable(world, caster_oid, selected_oid) {
                return None;
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        // `NpcBody.java` / `PcBody.java`: a corpse of the matching kind — an
        // NPC or a summon (both carry `Npc` here), or a player or a pet —
        // within cast range when the caster may not move.
        TargetType::NpcBody | TargetType::PcBody => {
            let kind = if target_type == TargetType::NpcBody {
                world
                    .objects
                    .has_component::<crate::model::npc::Npc>(&selected_oid)
            } else {
                world
                    .objects
                    .has_component::<crate::model::Player>(&selected_oid)
                    || world
                        .objects
                        .has_component::<crate::model::components::summons::PetOf>(&selected_oid)
            };
            if !kind || !helpers::is_dead(world, selected_oid) {
                return None;
            }
            if dont_move && !within_cast_range(world, caster_oid, selected_oid, skill) {
                return None;
            }
            selected_oid
        }
        // `targethandlers/OwnerPet.java` — `creature.getActingPlayer()`, and
        // `getActingPlayer()` on a summon is its **owner**. So a servitor
        // casting one of these aims at the player who owns it, never at
        // whatever the caster happens to have selected.
        //
        // The tamed-beast buffs (5186-5201) reach here with the tamer already
        // selected, so they resolved correctly even while this arm was folded
        // into `Other` — Master Recharge (4025, every Baby Kookaburra) did
        // not, which is what put this arm here.
        // Read straight off `ServitorOf` rather than through `acting_player`,
        // whose "not a servitor → itself" fallback would let a plain monster
        // self-target. Java has no such fallback: `getActingPlayer()` is null
        // for a bare `Npc`, so the cast finds no target and dies.
        //
        // A player caster is its own acting player.
        TargetType::OwnerPet => {
            if world
                .objects
                .has_component::<crate::model::Player>(&caster_oid)
            {
                caster_oid
            } else {
                crate::game_loop::servitor::owner_of(world, caster_oid)?
            }
        }
        // A name with no Java handler; nothing on this dist reads as this.
        TargetType::Other => selected_oid,
        // The four selection-testing handlers, as on the player path. The one
        // that matters is `ARTILLERY`: the Swoop Cannon's shots land on a
        // besieged gate and on nothing else.
        TargetType::HolyThing
        | TargetType::Artillery
        | TargetType::AdvanceBase
        | TargetType::FortressFlagpole => {
            return selection_fits(world, caster_oid, selected_oid, target_type)
                .then_some(selected_oid);
        }
        // `MyMentor.java`: a player caster's mentor, with no gate of its own.
        TargetType::MyMentor => {
            if !world
                .objects
                .has_component::<crate::model::Player>(&caster_oid)
            {
                return None;
            }
            return my_mentor(world, caster_oid);
        }
        // `Item.java` needs an item selection and `WyvernTarget.java` is
        // `return null`.
        TargetType::Item | TargetType::WyvernTarget => return None,
    };

    // The closing LOS + peace-zone gates, shared with the player resolver.
    // The peace-zone half is a playable-on-playable rule, so it never fires
    // for a monster caster — kept for shape and for the servitor casts that
    // do reach this path.
    finalize_target(world, caster_oid, resolved, target_type, skill).ok()
}

/// `Util.checkIfInRange(skill.getCastRange(), npc, target, false)` as the
/// `dontMove` handlers use it — 2D centre distance, no collision radii (Java
/// compares `calculateDistance2D(target) > skill.getCastRange()` directly).
fn within_cast_range(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    crate::geo::distance::distance_2d(world, caster_oid, target_oid)
        .is_some_and(|d| d <= skill.cast_range as f64)
}

/// The closing gates of `Target.java`/`Enemy.java`/`EnemyOnly.java`, shared
/// verbatim by the player resolver above and the NPC resolver
/// ([`resolve_handler_target`]):
///
/// - `Target`/`EnemyNot`'s rush gate — `skill.isFlyType() &&
///   !GeoEngine.canMoveToTarget(...)` → SM 2187.
/// - "Geodata check when character is within range" — `GeoEngine.canSeeTarget`
///   → CANNOT_SEE_TARGET, short-circuited to pass when the target is a door
///   (`target.isDoor() || canSeeTarget(...)`): a closed siege gate occludes
///   the ray to its own centre, so without this a gate could never be nuked.
/// - `Enemy`/`EnemyOnly`'s peace-zone refusal — "cannot be used by playables
///   on playables in peace zone" — SM 2167, after the LOS check, matching the
///   handlers' order.
///
/// `Err` carries the player path's system message; the NPC path drops it with
/// `.ok()`.
pub(crate) fn finalize_target(
    world: &World,
    caster_oid: i32,
    resolved: i32,
    target_type: TargetType,
    skill: &Skill,
) -> Result<i32, i16> {
    use server_packets::sm_ids;
    let (Some(from), Some(to)) = (
        maybe_position(world, caster_oid),
        maybe_position(world, resolved),
    ) else {
        return Err(sm_ids::CANNOT_SEE_TARGET);
    };
    // `Target.java`/`EnemyNot.java`, ahead of their LOS check: a rush needs a
    // walkable straight line, not just a visible target. Only those two
    // handlers carry it — `Enemy`/`EnemyOnly` do not, and rely on
    // `handleSkillFly` stopping the caster at the last walkable point.
    if skill.fly.is_some()
        && matches!(target_type, TargetType::Target | TargetType::EnemyNot)
        && resolved != caster_oid
        && !world
            .geo_of(caster_oid)
            .can_move_to_target(from.x, from.y, from.z, to.x, to.y, to.z)
    {
        return Err(sm_ids::THE_TARGET_IS_LOCATED_WHERE_YOU_CANNOT_CHARGE);
    }
    let target_is_door = world
        .objects
        .has_component::<crate::model::door::Door>(&resolved);
    if !target_is_door
        && !world
            .geo_of(caster_oid)
            .can_see_target(from.x, from.y, from.z, to.x, to.y, to.z)
    {
        return Err(sm_ids::CANNOT_SEE_TARGET);
    }
    if matches!(target_type, TargetType::Enemy | TargetType::EnemyOnly)
        && crate::game_loop::space::zones::is_inside_peace_zone(world, caster_oid, resolved)
    {
        return Err(sm_ids::YOU_CANNOT_USE_SKILLS_THAT_MAY_HARM_OTHER_PLAYERS_IN_HERE);
    }
    Ok(resolved)
}

/// Position + liveness of a castable target, whichever registry it lives in
/// (plus its collision radius for the range gates).
pub(crate) fn target_state(world: &World, object_id: i32) -> Option<(i32, i32, i32, bool)> {
    if world.objects.get_component::<Player>(&object_id).is_some() {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        let vitals = world.objects.get_component::<Vitals>(&object_id)?;
        return Some((pos.x, pos.y, pos.z, vitals.dead));
    }
    // Doors carry no `Vitals`/`Npc` — their HP lives on the `Door` component;
    // a breached gate (0 HP) counts as dead, so a skill can't re-hit it.
    if let Some(door) = world
        .objects
        .get_component::<crate::model::door::Door>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        return Some((pos.x, pos.y, pos.z, door.current_hp <= 0));
    }
    // A fortress' flagpole, which Flag Display is cast on.
    if world
        .objects
        .has_component::<crate::model::static_object::StaticObj>(&object_id)
    {
        let pos = world.objects.get_component::<Position>(&object_id)?;
        return Some((pos.x, pos.y, pos.z, false));
    }
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&object_id)?;
    let pos = world.objects.get_component::<Position>(&object_id)?;
    let vitals = world.objects.get_component::<Vitals>(&object_id)?;
    Some((pos.x, pos.y, pos.z, vitals.dead))
}

/// `Util.checkIfInRange` over any two castable actors.
pub(crate) fn in_cast_range(
    world: &World,
    caster_oid: i32,
    caster_pos: &Position,
    target_oid: i32,
    range: i32,
    include_z: bool,
) -> bool {
    let Some((tx, ty, tz, _)) = target_state(world, target_oid) else {
        return false;
    };
    // A siege door has no `Collision` component — its extent lives in the
    // `DOOR_COLLISION_RADIUS` stand-in that the melee reach/chase geometry
    // (`combatant`) already uses. Match it here so the cast range gate and the
    // walk-to-cast (`chase_target`, also radius 80) agree; otherwise the gate
    // demands the door's polygon *centre* and the chase overshoots almost onto
    // the gate before casting.
    let target_radius = world
        .objects
        .get_component::<Collision>(&target_oid)
        .map(|c| c.radius)
        .unwrap_or_else(|| {
            if world
                .objects
                .has_component::<crate::model::door::Door>(&target_oid)
            {
                crate::game_loop::combat::DOOR_COLLISION_RADIUS
            } else {
                0.0
            }
        });
    let caster_radius = world
        .objects
        .get_component::<Collision>(&caster_oid)
        .map(|c| c.radius)
        .unwrap_or(0.0);
    let (dx, dy, dz) = (
        (tx - caster_pos.x) as f64,
        (ty - caster_pos.y) as f64,
        (tz - caster_pos.z) as f64,
    );
    let d2 = dx * dx + dy * dy + if include_z { dz * dz } else { 0.0 };
    let reach = range as f64 + caster_radius + target_radius;
    d2 <= reach * reach
}
