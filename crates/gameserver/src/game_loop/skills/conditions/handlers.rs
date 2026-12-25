//! The conditions with logic of their own (`handlers/skillconditionhandlers/*`):
//! sweeper, transform, summons, siege camps and golems, blink, holything, flag,
//! resurrection, call-PC and residence checks, most with their own refusal line.

use super::state::is_player;
use super::{Refusal, RefusalLine};
use crate::game_loop::skills::abnormal::flags_of;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers};
use data::model::components;
use data::model::inventory::Inventory;
use data::model::skill;
use data::model::skill::effect_flag::BLOCK_RESURRECTION;
use data::zone_data::ZoneKind;
use network::server_packets::sm_ids;

/// `OpSweeperSkillCondition.canUse`. Java walks `getTargetsAffected`; the one
/// carrier (Sweeper 42) is `SINGLE`, so that is the cast target. A live or
/// non-monster target leaves the answer false with no line of its own. On a
/// spoiled corpse every check sends its own line as it fails — no priority
/// rights, too old (`isOldCorpse` against
/// `CorpseConsumeSkillAllowedTimeBeforeDecay`), then YOUR_INVENTORY_IS_FULL
/// and the skill's weight line; an unspoiled corpse sends "the target is not
/// spoiled".
pub(super) fn op_sweeper(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    use data::model::npc::Npc;
    let refuse = |lines: Vec<RefusalLine>| Err(Refusal(Some(RefusalLine::Lines(lines))));
    if !is_player(world, caster) {
        return Err(Refusal(None));
    }
    let Some(npc) = world.objects.get_component::<Npc>(&target) else {
        return Err(Refusal(None));
    };
    let attackable =
        crate::game_loop::npc::npc_template(world, target).is_some_and(|t| t.is_attackable_class());
    if !attackable || !helpers::is_dead(world, target) {
        return Err(Refusal(None));
    }
    if npc.spoiler_object_id == 0 {
        return refuse(vec![RefusalLine::Sm(
            sm_ids::SWEEPER_FAILED_TARGET_NOT_SPOILED,
        )]);
    }
    if !crate::game_loop::skills::effects::is_spoil_owner(world, caster, npc.spoiler_object_id) {
        return refuse(vec![RefusalLine::Sm(
            sm_ids::THERE_ARE_NO_PRIORITY_RIGHTS_ON_A_SWEEPER,
        )]);
    }
    // `DecayTaskManager.getRemainingTime` answers `Long.MAX_VALUE` for a
    // creature with no decay pending (`decay_at_tick == 0` here), which is
    // never "old".
    let ticks_left = match npc.decay_at_tick {
        0 => u64::MAX,
        at => at.saturating_sub(world.tick),
    };
    let min_ticks = data::model::ticks::ms_to_ticks(
        world.cfg.npc.corpse_consume_skill_allowed_time_before_decay,
    );
    if ticks_left < min_ticks {
        return refuse(vec![RefusalLine::Sm(
            sm_ids::THE_CORPSE_IS_TOO_OLD_THE_SKILL_CANNOT_BE_USED,
        )]);
    }
    let loot = npc.sweep_items.clone().unwrap_or_default();
    if !crate::game_loop::skills::effects::sweep_fits(world, caster, &loot) {
        return refuse(vec![
            RefusalLine::Sm(sm_ids::YOUR_INVENTORY_IS_FULL),
            RefusalLine::Sm(
                sm_ids::WEIGHT_AND_VOLUME_LIMIT_HAVE_BEEN_EXCEEDED_THAT_SKILL_IS_CURRENTLY_UNAVAILABLE,
            ),
        ]);
    }
    Ok(())
}

/// `CanTransformSkillCondition`, in Java's own order. Each leg has its own
/// message; the generic refusal follows it, which is the behaviour change from
/// the inline block this replaces (that one sent only the specific message).
pub(super) fn can_transform(world: &World, caster: i32, transform_id: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    // `isAlikeDead() || isCursedWeaponEquipped()` — silent.
    if helpers::is_alike_dead(world, caster) || p.cursed_weapon_equipped_id != 0 {
        return Err(Refusal(None));
    }
    // `transform.isFlying() && player.getX() > World.GRACIA_MAX_X`: the flying
    // forms are for Gracia only. Java's plain `sendMessage` text.
    let flying_form = transform_id > 0
        && world
            .data
            .transforms
            .get(transform_id)
            .is_some_and(|t| t.flying);
    if flying_form
        && maybe_position(world, caster)
            .is_some_and(|pos| pos.x > crate::game_loop::space::clan_airships::GRACIA_MAX_X)
    {
        return Err(Refusal(Some(RefusalLine::Text(
            "You cannot transform in this location.",
        ))));
    }
    if p.sitting {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_TRANSFORM_WHILE_SITTING,
        ))));
    }
    if p.transform_id != 0 {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_ALREADY_POLYMORPHED_AND_CANNOT_POLYMORPH_AGAIN,
        ))));
    }
    if world
        .objects
        .get_component::<components::stats::Speeds>(&caster)
        .is_some_and(|s| s.swimming)
    {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_POLYMORPH_INTO_THE_DESIRED_FORM_IN_WATER,
        ))));
    }
    if p.is_mounted() {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_TRANSFORM_WHILE_RIDING_A_PET,
        ))));
    }
    // **Deliberate deviation, carried over from the inline block this replaces.**
    // Java has *two* transform gates: `ConditionPlayerCanTransform` (the
    // `DocumentBase` item-condition system) ends with this
    // registered-on-an-event leg, while `CanTransformSkillCondition` — the one
    // a `<skill><conditions>` block actually resolves to — does not. Java would
    // therefore let a TvT entrant transform via a skill. The port keeps the
    // stricter leg on the skill path too rather than silently opening it up;
    // the divergence is here, in one place, instead of implied by a merged
    // block. Java's own text line, not a SystemMessageId.
    if world.events.tvt.player_list.contains(&caster) {
        return Err(Refusal(Some(RefusalLine::Text(
            "You cannot transform while registered on an event.",
        ))));
    }
    Ok(())
}

/// The summon conditions' `isInAirShip` leg, the one that says why.
pub(super) fn not_on_air_ship(world: &World, caster: i32) -> Result<(), Refusal> {
    if crate::game_loop::space::airships::in_air_ship(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::A_SERVITOR_OR_PET_CANNOT_BE_SUMMONED_WHILE_ON_AN_AIRSHIP,
        ))));
    }
    Ok(())
}

/// `CanSummonSkillCondition` up to its airship leg.
/// Java's `isSpawnProtected`/`isTeleportProtected` are the post-login and
/// post-teleport grace windows; the port models the teleport half only.
/// `CanSummonSkillCondition.canUse`:
///
/// ```java
/// final Player player = caster.getActingPlayer();
/// if ((player == null) || player.isSpawnProtected() || player.isTeleportProtected())
/// {
///     return false;
/// }
/// boolean canSummon = true;
/// if (player.isFlyingMounted() || player.isMounted() || player.inObserverMode() || player.isTeleporting())
/// {
///     canSummon = false;
/// }
/// else if (player.isInAirShip()) { … }
/// return canSummon;
/// ```
///
/// The **spawn-protection** bail is the one that bites here: this dist ships
/// `PlayerSpawnProtection = 600`, so a character has a ten-minute window after
/// entering the world in which Java refuses to summon at all — until they take
/// a deliberate action, which is what `spawn_protection::on_action_request`
/// clears. Twenty-four learnable skills sit behind this condition, i.e. every
/// summon in the game.
///
/// `isTeleportProtected()` is narrowed away rather than dropped:
/// `PlayerTeleportProtection` is **0** on this dist, so that window never arms.
/// The airship leg is [`not_on_air_ship`], which the caller chains after
/// this.
pub(super) fn can_summon(world: &World, caster: i32) -> bool {
    if crate::game_loop::combat::spawn_protection::is_protected(world, caster) {
        return false;
    }
    helpers::player(world, caster)
        .is_some_and(|p| !p.is_mounted() && !p.teleporting && !in_observer_mode(world, caster))
}

/// Java `Player.inObserverMode()`: one flag for both spectator modes, the
/// Broadcasting Tower's ([`components::player::Observing`]) and the
/// Olympiad's ([`components::player::OlympiadObserver`]).
pub(super) fn in_observer_mode(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<components::player::Observing>(&oid)
        || world
            .objects
            .has_component::<components::player::OlympiadObserver>(&oid)
}

/// `BuildCampSkillCondition`'s opening: alive, uncursed, in a clan, standing
/// in a residence whose siege is in progress, and on the attacker side of it.
/// (`CanSummonSiegeGolem` asks the same with its own messages:
/// [`can_summon_siege_golem`].)
fn siege_deployable(world: &World, caster: i32) -> bool {
    let Some(p) = helpers::player(world, caster) else {
        return false;
    };
    if helpers::is_dead(world, caster) || p.cursed_weapon_equipped_id != 0 || p.clan_id == 0 {
        return false;
    }
    // Java asks `CastleManager.getCastle(player)` / `FortManager.getFort`
    // for the residence the caster stands in, then requires that residence's
    // siege to be running with the caster's clan on the **attacker** side.
    // Here the standing-in-a-residence half is the `SiegeZone` the caster is
    // inside, which carries the residence id the siege is keyed by.
    let Some(pos) = maybe_position(world, caster) else {
        return false;
    };
    world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .filter(|z| z.kind == ZoneKind::Siege)
        .any(|z| {
            world.sieges.get(&z.castle_id).is_some_and(|s| {
                s.in_progress
                    && s.clans.iter().any(|c| {
                        c.clan_id == p.clan_id
                            && c.kind == data::model::siege::SiegeClanType::Attacker
                    })
            })
        })
}

/// `CanSummonSiegeGolemSkillCondition`. Java works out the answer and then
/// runs a message ladder that can only lower it, so a dead caster in a siege
/// that is not running still hears `INVALID_TARGET`. Standing in no castle or
/// fortress refuses silently; the castle/fortress is the one whose siege zone
/// holds the caster (`CastleManager.getCastle(player)` / `FortManager.getFort`).
pub(super) fn can_summon_siege_golem(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    let able = !(helpers::is_alike_dead(world, caster)
        || p.cursed_weapon_equipped_id != 0
        || p.clan_id == 0);
    let Some(pos) = maybe_position(world, caster) else {
        return Err(Refusal(None));
    };
    let Some(residence) = world
        .data
        .zone_data
        .siege_residences_at(pos.x, pos.y, pos.z)
        .next()
    else {
        return Err(Refusal(None));
    };
    let siege = world.sieges.get(&residence);
    if !siege.is_some_and(|s| s.in_progress) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    // `(player.getClanId() != 0) && (getAttackerClan(clanId) == null)`.
    if p.clan_id != 0 && !siege.is_some_and(|s| s.is_attacker(p.clan_id)) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    if able { Ok(()) } else { Err(Refusal(None)) }
}

/// `BuildCampSkillCondition`: [`siege_deployable`], then the caster must be
/// the clan leader, the clan below its headquarters cap (`MaxFlags`), and the
/// caster inside a headquarters area (`ZoneId.HQ`) — refused up front, before
/// the cast and its Gemstones, with `YOU_CANNOT_SET_UP_A_BASE_HERE` for the
/// last. (Java's own refusals send `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS`
/// from the condition and again from `Skill.checkCondition`; the port sends it
/// once.)
pub(super) fn build_camp(world: &World, caster: i32) -> Result<(), Refusal> {
    if !siege_deployable(world, caster) {
        return Err(Refusal(None));
    }
    let Some(clan_id) = helpers::player(world, caster).map(|p| p.clan_id) else {
        return Err(Refusal(None));
    };
    if world.clans.get(&clan_id).map(|c| c.leader_id) != Some(caster) {
        return Err(Refusal(None));
    }
    let Some(pos) = maybe_position(world, caster) else {
        return Err(Refusal(None));
    };
    let Some(residence) =
        crate::game_loop::siege::active_siege_residence_at(world, pos.x, pos.y, pos.z)
    else {
        return Err(Refusal(None));
    };
    let max_flags = if data::zone_data::is_fort(residence) {
        world.data.fort_siege.max_flags
    } else {
        world.data.siege_settings.max_flags
    };
    if world
        .sieges
        .get(&residence)
        .is_some_and(|s| s.flag_count(clan_id) >= max_flags)
    {
        return Err(Refusal(None));
    }
    if !world.data.zone_data.in_hq_zone(pos.x, pos.y, pos.z) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_SET_UP_A_BASE_HERE,
        ))));
    }
    Ok(())
}

/// `isInsideZone(ZoneId.SIEGE)` — the flag a siege zone hands out only while
/// its siege is active. A player carries it cached; a summon (the Siege Golem,
/// the cannons) has no cached flags and is placed by position.
pub(super) fn in_active_siege_zone(world: &World, caster: i32) -> bool {
    if is_player(world, caster) {
        return crate::game_loop::space::zones::has_zone_flag(world, caster, ZoneKind::Siege);
    }
    crate::game_loop::combat::pvp::active_siege_residence(world, caster).is_some()
}

/// `EffectList.hasAbnormalType(type, i -> i.getSkill().getAbnormalLevel() >= level)`.
pub(super) fn has_abnormal_at_least(
    world: &World,
    oid: i32,
    abnormal_type: &str,
    level: i32,
) -> bool {
    world
        .objects
        .get_component::<components::skills::Buffs>(&oid)
        .is_some_and(|b| {
            b.0.iter()
                .any(|e| e.abnormal_type == abnormal_type && e.abnormal_level >= level)
        })
}

/// `OpCheckCastRange`: `(target != null) && (calculateDistance3D(target) >=
/// distance) && GeoEngine.canSeeTarget(caster, target)`.
pub(super) fn far_enough_and_visible(
    world: &World,
    caster: i32,
    target: i32,
    distance: i32,
) -> bool {
    let (Some(from), Some(to)) = (maybe_position(world, caster), maybe_position(world, target))
    else {
        return false;
    };
    crate::game_loop::space::distance::dist3d_xyz(from.x, from.y, from.z, to.x, to.y, to.z)
        >= distance as f64
        && crate::game_loop::space::position::can_see_object(world, caster, &from, target, &to)
}

/// `OpBlink`: the landing spot — `range` units from the caster at
/// `π + heading + angle` — is reachable in a straight line.
pub(super) fn can_blink(world: &World, caster: i32, angle: i32, range: i32) -> bool {
    let Some(pos) = maybe_position(world, caster) else {
        return false;
    };
    let heading = crate::game_loop::skills::affect::heading_to_degree(pos.heading).to_radians();
    let turn = std::f64::consts::PI + heading + (angle as f64).to_radians();
    let x = pos.x + (turn.cos() * range as f64) as i32;
    let y = pos.y + (turn.sin() * range as f64) as i32;
    world
        .geo_of(caster)
        .can_move_to_target(pos.x, pos.y, pos.z, x, y, pos.z)
}

/// `Inventory.isItemEquipped(id)` for any of `item_ids`.
pub(super) fn wears_any(world: &World, oid: i32, item_ids: &[i32]) -> bool {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .is_some_and(|inv| {
            inv.equipped_items()
                .iter()
                .any(|i| item_ids.contains(&i.item_id))
        })
}

/// Java's Z tolerance between the engraver and the artifact.
const HOLYTHING_MAX_Z_GAP: i32 = 45;

/// `PossessHolythingSkillCondition` — the gate on engraving a castle's Holy
/// Artifact (Imprint of Light / Darkness, Seal of Ruler).
///
/// Java works out `canTakeCastle` first (alive, uncursed, clan leader) and then
/// runs a message ladder that can only lower it, so a dead caster in the wrong
/// place still hears about the wrong place. The ladder's first rung sends the
/// generic "cannot be used due to unsuitable terms" itself; [`send_refusal`](super::send_refusal)
/// sends that line for every refusal, so it is not sent a second time here.
pub(super) fn possess_holything(
    world: &World,
    caster: i32,
    skill: &skill::Skill,
    target: i32,
) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    let Some(pos) = maybe_position(world, caster) else {
        return Err(Refusal(None));
    };
    // `CastleManager.getCastle(player)` — the castle whose grounds the caster
    // stands on — with its siege running and the caster's clan attacking.
    let castle_id = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z);
    let attacking = castle_id.is_some_and(|id| {
        world.sieges.get(&id).is_some_and(|s| {
            s.in_progress
                && s.clans.iter().any(|c| {
                    c.clan_id == p.clan_id && c.kind == data::model::siege::SiegeClanType::Attacker
                })
        })
    });
    if p.clan_id == 0 || !attacking {
        return Err(Refusal(None));
    }
    // `castle.getArtefacts().contains(target)`.
    let on_this_castle = crate::game_loop::skills::cast::is_artefact(world, target)
        && maybe_position(world, target)
            .and_then(|t| world.data.zone_data.siege_castle_at(t.x, t.y, t.z))
            == castle_id;
    if !on_this_castle {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    // `!Util.checkIfInRange(castRange, player, target, true) ||
    // Math.abs(player.getZ() - target.getZ()) > 45`.
    let near = crate::game_loop::skills::cast::in_cast_range(
        world,
        caster,
        &pos,
        target,
        skill.cast_range,
        true,
    ) && maybe_position(world, target)
        .is_some_and(|t| (pos.z - t.z).abs() <= HOLYTHING_MAX_Z_GAP);
    if !near {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
        ))));
    }
    // `!isAlikeDead() && !isCursedWeaponEquipped() && isClanLeader()`.
    let is_leader = world
        .clans
        .get(&p.clan_id)
        .is_some_and(|c| c.leader_id == caster);
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
        || !is_leader
    {
        return Err(Refusal(None));
    }
    Ok(())
}

/// `OpCheckFlagSkillCondition` — the gate on Flag Display: a living, uncursed
/// leader of a clan attacking the fortress they stand in, with that fortress'
/// pole selected and no farther than 200.
pub(super) fn check_flag(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    const MAX_DISTANCE: i32 = 200;
    let (Some(p), Some(pos)) = (
        helpers::player(world, caster),
        maybe_position(world, caster),
    ) else {
        return Err(Refusal(None));
    };
    let fort_id = world
        .data
        .zone_data
        .siege_fort_at(pos.x, pos.y, pos.z)
        .filter(|id| {
            world
                .sieges
                .get(id)
                .is_some_and(|s| s.in_progress && s.is_attacker(p.clan_id))
        });
    let Some(fort_id) = fort_id else {
        return Err(Refusal(None));
    };
    if crate::game_loop::fort::flagpole(world, fort_id) != Some(target) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    if !crate::game_loop::skills::cast::in_cast_range(
        world,
        caster,
        &pos,
        target,
        MAX_DISTANCE,
        true,
    ) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED,
        ))));
    }
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
        || !clans::is_clan_leader(world, caster)
    {
        return Err(Refusal(None));
    }
    Ok(())
}

/// `CanUntransformSkillCondition` — may this caster drop their transform?
///
/// Two of Java's three legs refuse silently (dead, or holding a cursed weapon).
/// The third is the one the `LandingZone` kind exists for: a player in a
/// flying form has to be low enough, and the 69 landing zones are where "low
/// enough" is.
pub(super) fn can_untransform(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    // `isAlikeDead() || isCursedWeaponEquipped()`.
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
    {
        return Err(Refusal(None));
    }
    // `isFlyingMounted()` — Java's name for a **flying transformation** (the
    // Aura Birds, Final Flying Form), not the wyvern mount.
    if p.transform_flying {
        let over_landing = maybe_position(world, caster)
            .is_some_and(|pos| world.data.zone_data.in_landing_zone(pos.x, pos.y, pos.z));
        if !over_landing {
            return Err(Refusal(Some(RefusalLine::Sm(
                sm_ids::YOU_ARE_TOO_HIGH_TO_PERFORM_THIS_ACTION_PLEASE_LOWER_YOUR_ALTITUDE_AND_TRY_AGAIN,
            ))));
        }
    }
    Ok(())
}

/// `OpCallPcSkillCondition` — Summon Friend's caster-side gate, in Java's
/// order: a dead player target, Olympiad, observing, an event, then the
/// blocked zones and a flying form.
pub(super) fn call_pc(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    // `target.isPlayer() && target.asPlayer().isDead()`.
    if is_player(world, target) && helpers::is_dead(world, target) {
        return Err(Refusal(Some(RefusalLine::SmPc(
            sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED,
            helpers::player_name_or_empty(world, target),
        ))));
    }
    if world.olympiad.is_in_mode(caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::A_USER_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_USE_SUMMONING_OR_TELEPORTING,
        ))));
    }
    if in_observer_mode(world, caster) {
        return Err(Refusal(None));
    }
    if crate::game_loop::events::tvt::is_on_event(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA,
        ))));
    }
    // `isInsideZone(NO_SUMMON_FRIEND) || isInsideZone(JAIL) || isFlyingMounted()`
    // — plus the jail *punishment* state, which the port tracks separately from
    // the zone and which Java reaches through `PunishmentAffect` instead.
    let in_blocked_zone = crate::game_loop::space::zones::in_no_summon_friend(world, caster)
        || maybe_position(world, caster)
            .is_some_and(|pos| world.data.zone_data.in_jail_zone(pos.x, pos.y, pos.z));
    if p.jailed || in_blocked_zone || p.transform_flying {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA,
        ))));
    }
    Ok(())
}

/// `OpResurrectionSkillCondition`. Self-targeting always passes (Java returns
/// before looking at anything); otherwise the target must be a dead player who
/// is neither resurrection-blocked nor already looking at a revive prompt.
pub(super) fn resurrection(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    if target == caster {
        return Ok(());
    }
    if target == 0 {
        return Err(Refusal(None));
    }
    // Whose `revive_request` gates this. For a player it's the target itself;
    // for a pet/servitor the flag lives on the **owner** (Java's
    // `player.isRevivingPet()`). Pet and servitor are one branch here because
    // both carry `ServitorOf`. Anything that is neither (a dead NPC) falls
    // through both of Java's branches with `canResurrect` still true.
    let is_player_target = helpers::player(world, target).is_some();
    let request_holder = if is_player_target {
        target
    } else if let Some(owner) = crate::game_loop::servitor::owner_of(world, target) {
        owner
    } else {
        return Ok(());
    };

    if !helpers::is_dead(world, target) {
        // Java sends `S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS` with the skill
        // name here on both legs, and `Skill.checkCondition` then sends the same
        // line again; the port sends it once, from `send_refusal_lines`.
        return Err(Refusal(None));
    }
    if flags_of(world, target) & BLOCK_RESURRECTION != 0 {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::REJECT_RESURRECTION))));
    }
    // The player leg is `isReviveRequested()`, any pending proposal; the
    // summon leg is the owner's `isRevivingPet()`, a proposal for the pet.
    if helpers::player(world, request_holder).is_some_and(|p| {
        p.revive_request
            .as_ref()
            .is_some_and(|r| is_player_target || r.is_pet)
    }) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::RESURRECTION_HAS_ALREADY_BEEN_PROPOSED,
        ))));
    }
    Ok(())
}

/// `CanSummonPetSkillCondition` — the collar gate, which is **not**
/// `CanSummon`'s servitor chain: the first three refusals each send their own
/// line, the rest are silent.
///
/// One leg of Java's chain cannot be reached here and is dropped rather than
/// faked: `RESTORE_PET_ON_RECONNECT` (whose `CharSummonTable` re-summon this
/// port does at login instead of holding a pending row).
/// Spawn/teleport protection is Java's first guard and is kept.
pub(super) fn can_summon_pet(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    if p.teleporting {
        return Err(Refusal(None));
    }
    if crate::game_loop::servitor::pet_of(world, caster).is_some() {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_MAY_NOT_SUMMON_MULTIPLE_PETS_AT_THE_SAME_TIME,
        ))));
    }
    if world
        .objects
        .has_component::<components::commerce::Trade>(&caster)
        || helpers::has_item_request(world, caster)
        || world
            .objects
            .get_component::<data::model::Player>(&caster)
            .is_some_and(|p| p.store_type != 0)
    {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_SUMMON_DURING_A_TRADE_OR_WHILE_USING_A_PRIVATE_STORE,
        ))));
    }
    if crate::game_loop::combat::has_attack_stance(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::YOU_CANNOT_SUMMON_DURING_COMBAT,
        ))));
    }
    not_on_air_ship(world, caster)?;
    // The silent tail: mounted, observing, teleporting (already checked).
    if p.is_mounted() || in_observer_mode(world, caster) {
        return Err(Refusal(None));
    }
    Ok(())
}

/// `OpCheckResidenceSkillCondition` — the caster's clan must (or must not) own
/// one of these clan halls. A clanless caster, or one whose clan owns no hall,
/// is refused either way: Java returns `false` before it ever looks at
/// `isWithin`.
pub(super) fn check_residence(
    world: &World,
    caster: i32,
    residence_ids: &[i32],
    is_within: bool,
) -> bool {
    let Some(clan_id) = helpers::player(world, caster)
        .map(|p| p.clan_id)
        .filter(|id| *id != 0)
    else {
        return false;
    };
    let Some(hall_id) = world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.id)
    else {
        return false;
    };
    is_within == residence_ids.contains(&hall_id)
}
