use super::state::is_player;
use super::{Refusal, RefusalLine};
use crate::game_loop::skills::abnormal::flags_of;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers, siege};
use commons::number::ToNumber;
use data::model::components;
use data::model::components::player::{Observing, OlympiadObserver};
use data::model::inventory::Inventory;
use data::model::skill;
use data::model::skill::effect_flag::BLOCK_RESURRECTION;
use data::zone_data::ZoneKind;
use network::server_packets::sm_ids;

pub(super) fn op_sweeper(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    use data::model::npc::Npc;
    let refuse = |lines: Vec<RefusalLine>| Err(Refusal(Some(RefusalLine::Lines(lines))));
    if !is_player(world, caster) {
        return Err(Refusal(None));
    }
    let Some(npc) = world.objects.get_component::<Npc>(&target) else {
        return Err(Refusal(None));
    };
    let attackable = crate::game_loop::npc::npc_template(world, target)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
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
    // `decay_at_tick == 0` means no decay pending, which is never "old".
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

pub(super) fn can_transform(world: &World, caster: i32, transform_id: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    if helpers::is_alike_dead(world, caster) || p.cursed_weapon_equipped_id != 0 {
        return Err(Refusal(None));
    }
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
    // Event entrants may not transform by a skill either.
    if world.events.tvt.player_list.contains(&caster) {
        return Err(Refusal(Some(RefusalLine::Text(
            "You cannot transform while registered on an event.",
        ))));
    }
    Ok(())
}

pub(super) fn not_on_air_ship(world: &World, caster: i32) -> Result<(), Refusal> {
    if crate::game_loop::space::airships::in_air_ship(world, caster) {
        return Err(Refusal(Some(RefusalLine::Sm(
            sm_ids::A_SERVITOR_OR_PET_CANNOT_BE_SUMMONED_WHILE_ON_AN_AIRSHIP,
        ))));
    }
    Ok(())
}

/// Spawn protection refuses every summon until the player takes an action.
pub(super) fn can_summon(world: &World, caster: i32) -> bool {
    if crate::game_loop::combat::spawn_protection::is_protected(world, caster) {
        return false;
    }
    helpers::player(world, caster)
        .is_some_and(|p| !p.is_mounted() && !p.teleporting && !in_observer_mode(world, caster))
}

pub(super) fn in_observer_mode(world: &World, oid: i32) -> bool {
    world.has::<Observing>(oid) || world.has::<OlympiadObserver>(oid)
}

fn siege_deployable(world: &World, caster: i32) -> bool {
    let Some(p) = helpers::player(world, caster) else {
        return false;
    };
    if helpers::is_dead(world, caster) || p.cursed_weapon_equipped_id != 0 || p.clan_id == 0 {
        return false;
    }
    let Some(pos) = maybe_position(world, caster) else {
        return false;
    };
    world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .filter(|z| z.kind == ZoneKind::Siege)
        .any(|z| siege::is_attacking(world, z.castle_id, p.clan_id))
}

/// The message checks only lower the answer, so a dead caster with no running
/// siege still hears `INVALID_TARGET`.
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
    if p.clan_id != 0 && !siege.is_some_and(|s| s.is_attacker(p.clan_id)) {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
    if able { Ok(()) } else { Err(Refusal(None)) }
}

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

pub(super) fn in_active_siege_zone(world: &World, caster: i32) -> bool {
    if is_player(world, caster) {
        return crate::game_loop::space::zones::has_zone_flag(world, caster, ZoneKind::Siege);
    }
    crate::game_loop::combat::pvp::active_siege_residence(world, caster).is_some()
}

pub(super) fn far_enough_and_visible(
    world: &World,
    caster: i32,
    target: i32,
    distance: i32,
) -> bool {
    let Some((from, to)) = positions_of(world, caster, target) else {
        return false;
    };
    from.distance_3d(&to) >= f64::from(distance)
        && crate::game_loop::space::position::can_see_object(world, caster, &from, target, &to)
}

pub(super) fn can_blink(world: &World, caster: i32, angle: i32, range: i32) -> bool {
    let Some(pos) = maybe_position(world, caster) else {
        return false;
    };
    let heading = crate::game_loop::skills::affect::heading_to_degree(pos.heading).to_radians();
    let turn = std::f64::consts::PI + heading + f64::from(angle).to_radians();
    let x = pos.x + (turn.cos() * f64::from(range)).to_i32();
    let y = pos.y + (turn.sin() * f64::from(range)).to_i32();
    world
        .geo_of(caster)
        .can_move_to_target(pos.x, pos.y, pos.z, x, y, pos.z)
}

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

const HOLYTHING_MAX_Z_GAP: i32 = 45;

/// The message checks run even when the caster already fails, so a dead caster
/// in the wrong place hears about the place.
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
    let castle_id = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z);
    let attacking = castle_id.is_some_and(|id| siege::is_attacking(world, id, p.clan_id));
    if p.clan_id == 0 || !attacking {
        return Err(Refusal(None));
    }
    let on_this_castle = crate::game_loop::skills::cast::is_artefact(world, target)
        && siege::doors::castle_grounds_at(world, target) == castle_id;
    if !on_this_castle {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::INVALID_TARGET))));
    }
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

pub(super) fn can_untransform(world: &World, caster: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
    if helpers::is_dead(world, caster)
        || flags_of(world, caster) & skill::effect_flag::FAKE_DEATH != 0
        || p.cursed_weapon_equipped_id != 0
    {
        return Err(Refusal(None));
    }
    // `transform_flying` is a flying transformation, not the wyvern mount.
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

pub(super) fn call_pc(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    let Some(p) = helpers::player(world, caster) else {
        return Err(Refusal(None));
    };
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

pub(super) fn resurrection(world: &World, caster: i32, target: i32) -> Result<(), Refusal> {
    if target == caster {
        return Ok(());
    }
    if target == 0 {
        return Err(Refusal(None));
    }
    // For a pet or servitor the revive request lives on the owner.
    let is_player_target = helpers::player(world, target).is_some();
    let request_holder = if is_player_target {
        target
    } else if let Some(owner) = crate::game_loop::servitor::owner_of(world, target) {
        owner
    } else {
        return Ok(());
    };

    if !helpers::is_dead(world, target) {
        return Err(Refusal(None));
    }
    if flags_of(world, target) & BLOCK_RESURRECTION != 0 {
        return Err(Refusal(Some(RefusalLine::Sm(sm_ids::REJECT_RESURRECTION))));
    }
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
    if p.is_mounted() || in_observer_mode(world, caster) {
        return Err(Refusal(None));
    }
    Ok(())
}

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
