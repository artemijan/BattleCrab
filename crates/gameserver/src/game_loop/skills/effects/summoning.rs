use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::combat::{AttackState, Intent};
use data::model::components::space::Movement;
use data::model::components::summons::SummonerRef;
use data::model::skill::Skill;
use network::server_packets;
/// Spawns `npcCount` copies; `singleInstance` first despawns the player's
/// earlier plain spawns of the same NPC id. `isSummonSpawn` shows the summon
/// animation.
#[allow(clippy::too_many_arguments)]
pub(crate) fn summon_npc(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
    npc_id: i32,
    npc_count: i32,
    despawn_delay: i32,
    single_instance: bool,
    summon_spawn: bool,
) {
    if npc_id <= 0 || npc_count <= 0 {
        return;
    }
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        || helpers::is_alike_dead(world, target_oid)
        || crate::game_loop::space::observation::is_observing(world, target_oid)
        || crate::game_loop::olympiad::is_observing(world, target_oid)
        || world
            .objects
            .get_component::<data::model::Player>(&target_oid)
            .is_some_and(data::model::Player::is_mounted)
    {
        return;
    }
    let Some(template_type) = world.data.npc_data.get(npc_id).map(|t| t.type_name.clone()) else {
        return;
    };
    let fallback = pos_of(world, target_oid).unwrap_or((0, 0, 0));
    let (x, y, z) = if skill.target_type == data::model::skill::target::TargetType::Ground {
        world
            .objects
            .get_component::<data::model::components::space::GroundSkillTarget>(&target_oid)
            .map_or(fallback, |g| (g.x, g.y, g.z))
    } else {
        fallback
    };
    if single_instance {
        let earlier: Vec<i32> = world
            .objects
            .get_component::<data::model::components::summons::SummonedNpcs>(&target_oid)
            .map_or_default(|list| list.0.clone())
            .into_iter()
            .filter(|&oid| crate::game_loop::npc::npc_id_of(world, oid) == Some(npc_id))
            .collect();
        for oid in earlier {
            crate::game_loop::npc::death::on_decay(world, oid);
        }
    }
    for _ in 0..npc_count {
        if template_type == "Decoy" {
            crate::game_loop::npc::decoy::summon(
                world,
                target_oid,
                npc_id,
                (x, y, z),
                despawn_delay,
            );
        } else if template_type == "EffectPoint" {
            crate::game_loop::skills::effect_point::spawn_effect_point(
                world,
                target_oid,
                npc_id,
                x,
                y,
                z,
                despawn_delay,
            );
        } else {
            crate::game_loop::skills::effect_point::spawn_plain_summon(
                world,
                target_oid,
                npc_id,
                x,
                y,
                z,
                despawn_delay,
                summon_spawn,
            );
        }
    }
}

/// The `BETRAYED` flag rides the landed buff; only the AI flip happens here.
pub(crate) fn betray(world: &mut World, caster_oid: i32, target_oid: i32) {
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        return;
    };
    if !world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    crate::game_loop::servitor::summon_attack(world, target_oid, owner);
}

pub(crate) fn call_party(world: &mut World, caster_oid: i32) {
    call_party_to(world, caster_oid, caster_oid);
}

pub(crate) fn call_target_party(world: &mut World, caster_oid: i32, target_oid: i32) {
    if !world.has::<Player>(target_oid) {
        return;
    }
    call_party_to(world, caster_oid, target_oid);
}

/// Refusals are messaged to the caster, not to the member.
fn call_party_to(world: &mut World, caster_oid: i32, anchor: i32) {
    let Some(members) = crate::game_loop::party::party_members(world, anchor) else {
        return;
    };
    let Some(dest) = maybe_position(world, anchor) else {
        return;
    };

    for member in members {
        if member == anchor || member == caster_oid {
            continue;
        }
        if let Some((sm, params)) = check_summon_target_status(world, member)
            .or_else(|| summon_from_instance_refusal(world, caster_oid))
        {
            send_sm_with(world, caster_oid, sm, &params);
            continue;
        }
        crate::game_loop::death::teleport_player_scattered(world, member, dest.x, dest.y, dest.z);
    }
}

/// Runs the whole summon-target check, the event test included, or anyone could
/// jump into a `TvT` arena to a participant.
pub(crate) fn teleport_to_player(world: &mut World, caster_oid: i32) {
    let Some(target) = crate::game_loop::combat::target::current(world, caster_oid) else {
        return;
    };
    if target == caster_oid || !world.objects.has_component::<data::model::Player>(&target) {
        return;
    }
    if let Some((sm, params)) = check_summon_target_status(world, target) {
        send_sm_with(world, caster_oid, sm, &params);
        return;
    }
    let Some(dest) = maybe_position(world, target) else {
        return;
    };
    crate::game_loop::space::instances::teleport_out(world, caster_oid, dest.x, dest.y, dest.z);
}

/// `Some` is a refusal, sent to the caster only. The branch order matters:
/// several states co-occur and the first decides the message. The instance
/// permission is checked separately by [`summon_from_instance_refusal`].
pub(crate) fn check_summon_target_status(
    world: &World,
    member: i32,
) -> Option<(i16, Vec<server_packets::SmParam>)> {
    use server_packets::{SmParam, sm_ids};

    let name = helpers::player_name_or_empty(world, member);
    let pc = || vec![SmParam::PlayerName(name.clone())];
    // These two messages take a plain text parameter, not a player name.
    let text = || vec![SmParam::Text(name.clone())];

    if helpers::is_dead(world, member)
        || crate::game_loop::skills::abnormal::flags_of(world, member)
            & data::model::skill::effect_flag::FAKE_DEATH
            != 0
    {
        return Some((
            sm_ids::C1_IS_DEAD_AT_THE_MOMENT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED,
            pc(),
        ));
    }
    if world
        .objects
        .get_component::<data::model::Player>(&member)
        .is_some_and(|p| p.store_type != 0)
    {
        return Some((
            sm_ids::C1_IS_CURRENTLY_TRADING_OR_OPERATING_A_PRIVATE_STORE_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED,
            pc(),
        ));
    }
    // A rooted player gets the combat line.
    let rooted = crate::game_loop::skills::abnormal::flags_of(world, member)
        & data::model::skill::effect_flag::ROOTED
        != 0;
    if rooted || crate::game_loop::combat::has_attack_stance(world, member) {
        return Some((
            sm_ids::C1_IS_ENGAGED_IN_COMBAT_AND_CANNOT_BE_SUMMONED_OR_TELEPORTED,
            pc(),
        ));
    }
    if crate::game_loop::olympiad::in_match(world, member) {
        return Some((
            sm_ids::A_USER_PARTICIPATING_IN_THE_OLYMPIAD_CANNOT_USE_SUMMONING_OR_TELEPORTING,
            Vec::new(),
        ));
    }
    let flying = world
        .objects
        .get_component::<data::model::Player>(&member)
        .is_some_and(data::model::Player::is_flying);
    if crate::game_loop::events::tvt::is_on_event(world, member)
        || flying
        || crate::game_loop::npc::teleporter::has_combat_flag(world, member)
    {
        return Some((
            sm_ids::YOU_CANNOT_USE_SUMMONING_OR_TELEPORTING_IN_THIS_AREA,
            Vec::new(),
        ));
    }
    if world
        .objects
        .has_component::<data::model::components::player::OlympiadObserver>(&member)
        || crate::game_loop::space::observation::is_observing(world, member)
        || crate::game_loop::olympiad::registration::is_registered_in_comp(world, member)
    {
        return Some((
            sm_ids::C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING_2,
            text(),
        ));
    }
    let jailed = world
        .objects
        .get_component::<data::model::Player>(&member)
        .is_some_and(|p| p.jailed);
    let in_jail = crate::game_loop::space::position::maybe_position(world, member)
        .is_some_and(|pos| world.data.zone_data.in_jail_zone(pos.x, pos.y, pos.z));
    if jailed || in_jail || crate::game_loop::space::zones::in_no_summon_friend(world, member) {
        return Some((
            sm_ids::C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING,
            text(),
        ));
    }
    None
}

pub(crate) fn summon_from_instance_refusal(
    world: &World,
    effector: i32,
) -> Option<(i16, Vec<server_packets::SmParam>)> {
    (helpers::instance_of(world, effector) != 0).then(|| {
        (
            server_packets::sm_ids::YOU_MAY_NOT_SUMMON_FROM_YOUR_CURRENT_LOCATION,
            Vec::new(),
        )
    })
}

/// Only asks the target; [`accept_summon_request`] teleports. The toll is taken
/// from the target before the prompt, so declining still costs it.
pub(crate) fn call_pc_player(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    item_id: i32,
    item_count: i64,
) {
    use server_packets::{SmParam, sm_ids};

    if !helpers::are_two_players(world, caster_oid, target_oid) {
        return;
    }
    if let Some((sm, params)) = check_summon_target_status(world, target_oid)
        .or_else(|| summon_from_instance_refusal(world, caster_oid))
    {
        send_sm_with(world, caster_oid, sm, &params);
        return;
    }
    if item_id != 0 && item_count != 0 {
        let held = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&target_oid)
            .map_or(0, |inv| inv.count_of(item_id));
        if held < item_count {
            // The target, not the summoner, is told that it is short.
            send_sm_with(
                world,
                target_oid,
                sm_ids::S1_IS_REQUIRED_FOR_SUMMONING,
                &[SmParam::ItemName(item_id)],
            );
            return;
        }
        // This removal path also sends the `InventoryUpdate`, or the client
        // keeps drawing the spent item.
        let target_client = helpers::client_for_player(world, target_oid).unwrap_or(0);
        inventory::take_items(world, target_client, target_oid, item_id, item_count);
        send_sm_with(
            world,
            target_oid,
            sm_ids::S1_DISAPPEARED,
            &[SmParam::ItemName(item_id)],
        );
    }

    let (x, y, z) = position::pos_of(world, caster_oid).unwrap_or((0, 0, 0));
    let name = helpers::player_name_or_empty(world, caster_oid);
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&target_oid)
    {
        p.summon_request = Some(data::model::SummonRequest {
            summoner_object_id: caster_oid,
            x,
            y,
            z,
        });
    }
    helpers::send_to_player(
        world,
        target_oid,
        server_packets::confirm_dlg_with(
            i32::from(sm_ids::C1_WISHES_TO_SUMMON_YOU_FROM_S2_DO_YOU_ACCEPT),
            &[SmParam::Text(name), SmParam::ZoneName { x, y, z }],
            30_000,
            caster_oid,
        ),
    );
}

/// The summoner id echoed by the client must match the stored one, or one
/// summoner's prompt could teleport to another. The request is removed either
/// way, so it cannot be replayed.
pub(crate) fn accept_summon_request(
    world: &mut World,
    target_oid: i32,
    requester_id: i32,
    accepted: bool,
) -> bool {
    let Some(req) = world
        .objects
        .get_component_mut::<data::model::Player>(&target_oid)
        .and_then(|p| p.summon_request.take())
    else {
        return false;
    };
    if accepted && req.summoner_object_id == requester_id {
        crate::game_loop::death::teleport_player_scattered(world, target_oid, req.x, req.y, req.z);
    }
    true
}

pub(crate) fn teleport_to_target(world: &mut World, caster_oid: i32, target_oid: i32) {
    dash_behind(world, caster_oid, target_oid);
    crate::game_loop::space::zones::revalidate_zone(world, caster_oid, true);
}

pub(crate) fn teleport_to_npc(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    npc_id: i32,
    party: bool,
) {
    let Some(portal) = world
        .npcs_with_id(npc_id)
        .iter()
        .copied()
        .filter(|oid| world.comp_is::<SummonerRef>(*oid, |s| s.0 == caster_oid))
        .last()
    else {
        return;
    };
    let Some(to) = maybe_position(world, portal) else {
        return;
    };
    let members = crate::game_loop::party::party_members(world, target_oid)
        .filter(|_| party)
        .unwrap_or_else(|| vec![target_oid]);
    for member in members {
        let Some(from) = maybe_position(world, member) else {
            continue;
        };
        let (dx, dy) = (f64::from(to.x - from.x), f64::from(to.y - from.y));
        if dx * dx + dy * dy < 900.0 * 900.0 {
            blink_to(world, member, from, (to.x, to.y, to.z));
            crate::game_loop::space::zones::revalidate_zone(world, member, true);
        } else {
            crate::game_loop::combat::death::teleport_player(world, member, to.x, to.y, to.z);
        }
    }
}

pub(crate) fn teleport_to_summon(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    max_distance: f64,
) {
    use crate::game_loop::servitor;
    let owner = if world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        Some(target_oid)
    } else {
        servitor::owner_of(world, target_oid)
    };
    let Some(summon) = owner.and_then(|o| servitor::first_servitor(world, o)) else {
        return;
    };
    if max_distance > 0.0
        && crate::game_loop::space::distance::distance_2d(world, caster_oid, summon)
            .is_none_or(|d| d >= max_distance)
    {
        return;
    }
    dash_behind(world, caster_oid, summon);
    crate::game_loop::space::zones::revalidate_zone(world, target_oid, true);
}

fn dash_behind(world: &mut World, caster_oid: i32, target_oid: i32) {
    let Some((from, to)) = position::positions_of(world, caster_oid, target_oid) else {
        return;
    };

    let mut degrees = f64::from(to.heading) * 360.0 / 65536.0 + 180.0;
    if degrees > 360.0 {
        degrees -= 360.0;
    }
    let radians = degrees.to_radians();
    let x = (f64::from(to.x) + 25.0 * radians.cos()).to_i32();
    let y = (f64::from(to.y) + 25.0 * radians.sin()).to_i32();
    let dest = world
        .geo_of(caster_oid)
        .get_valid_location(from.x, from.y, from.z, x, y, to.z);
    blink_to(world, caster_oid, from, dest);
}

type Underway = (Movement, Intent, AttackState);

fn drop_movement_and_attack(world: &mut World, object_id: i32) {
    world.objects.remove_components::<Underway>(&object_id);
}

fn blink_to(
    world: &mut World,
    mover: i32,
    from: data::model::components::space::Position,
    dest: (i32, i32, i32),
) {
    drop_movement_and_attack(world, mover);
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, mover);

    // `FlyToLocation` goes before the position change and `ValidateLocation`
    // after: the client animates the slide, then has the landing confirmed.
    broadcast::broadcast_including_self(
        world,
        mover,
        &server_packets::fly_to_location(
            mover,
            (from.x, from.y, from.z),
            dest,
            data::enums::FlyType::Dummy,
        ),
    );
    position::set_position(world, mover, (dest.0, dest.1, dest.2));
    world.set_player_region(
        mover,
        data::model::region::region_of(dest.0, dest.1, dest.2),
    );
    broadcast::broadcast_including_self(
        world,
        mover,
        &server_packets::validate_location(mover, dest.0, dest.1, dest.2, from.heading),
    );
}

/// No line-of-sight or geodata check: the swap goes through walls.
pub(crate) fn blink_swap(world: &mut World, caster_oid: i32, target_oid: i32) {
    let Some((caster_at, target_at)) = position::positions_of(world, caster_oid, target_oid) else {
        return;
    };
    for (mover, from, to) in [
        (caster_oid, caster_at, target_at),
        (target_oid, target_at, caster_at),
    ] {
        blink_to(world, mover, from, (to.x, to.y, to.z));
        if crate::game_loop::combat::is_npc_oid(mover) {
            crate::game_loop::space::visibility::update_npc_region(world, mover);
        }
        crate::game_loop::space::zones::revalidate_zone(world, mover, true);
    }
}

/// A monster's drag sets the victim's position and is not a teleport; the hop
/// stays within cast range, so the normal visibility sweep handles it.
pub(crate) fn call_pc(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    if caster_oid == target_oid {
        return;
    }
    if world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        return;
    }
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
    {
        return;
    }
    let Some(dest) = maybe_position(world, caster_oid) else {
        return;
    };
    if skill.target_type != data::model::skill::target::TargetType::Enemy {
        let previous = crate::game_loop::combat::target::current(world, target_oid);
        crate::game_loop::death::teleport_player(world, target_oid, dest.x, dest.y, dest.z);
        crate::game_loop::combat::target::set_ref(world, target_oid, previous);
        return;
    }
    let Some(from) = maybe_position(world, target_oid) else {
        return;
    };

    // Not `cast::abort_cast`: its `!launched` guard would swallow the
    // `MagicSkillCanceled` that stops the victim's own cast animation.
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, target_oid);
    drop_movement_and_attack(world, target_oid);
    // `StopMove` must go out at the old position, or every client keeps
    // animating the victim's walk.
    broadcast::broadcast_including_self(
        world,
        target_oid,
        &server_packets::stop_move(target_oid, from.x, from.y, from.z, from.heading),
    );

    // Arm the blink flag so that the victim's next stale `ValidatePosition`
    // does not drag it back.
    if let Some(p) = world
        .objects
        .get_component_mut::<data::model::Player>(&target_oid)
    {
        p.blink_active = true;
    }
    broadcast::broadcast_including_self(
        world,
        target_oid,
        &server_packets::fly_to_location(
            target_oid,
            (from.x, from.y, from.z),
            (dest.x, dest.y, dest.z),
            data::enums::FlyType::Dummy,
        ),
    );

    position::set_position(world, target_oid, (dest.x, dest.y, dest.z));
    // The region index has to move with the cell.
    world.set_player_region(
        target_oid,
        data::model::region::region_of(dest.x, dest.y, dest.z),
    );
    // No `MagicSkillCanceled` for the caster: it would end the summoning
    // effects the client is still drawing.
}
