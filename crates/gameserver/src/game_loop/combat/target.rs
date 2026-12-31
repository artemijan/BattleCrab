use crate::game_loop::combat::pvp;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::positions_of;
use commons::number::ToNumber;
use data::model::components::combat::TargetRef;
use data::model::{components, npc};

use crate::game_loop::npc::{npc_template, view};

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets;

use crate::game_loop::skills::cast::abort_all_skill_casters;
use data::model;

pub(crate) mod attackable;
pub(crate) mod doors;
pub(crate) mod npc_chat;
use attackable::{cursed_weapon_blocks_attack, is_auto_attackable, is_targeting};
use doors::{door_click_interact, read_static_object};
use npc_chat::interact_with_npc;

pub(crate) const INTERACTION_DISTANCE: f64 = 250.0;

pub(crate) fn handle_action(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::Action::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let shift = pkt.action_id == 1;

    if crate::game_loop::space::observation::refuse_spectator(world, client_id, object_id) {
        return;
    }

    if crate::game_loop::moderation::bot_report::is_action_blocked(world, object_id, -4) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_SO_YOUR_ACTIONS_HAVE_BEEN_RESTRICTED,
            &[],
        );
        return;
    }

    // The airship helm is no object of its own: its id stands for the ship.
    let helm_ship = crate::game_loop::space::airships::helm_ship(world, object_id, pkt.object_id);
    let clicked = helm_ship.unwrap_or(pkt.object_id);

    if maybe_position(world, clicked).is_none() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // An NPC template's `targetable="false"` is checked in the NPC branch
    // below, where a GM is refused too.
    if (world
        .objects
        .get_component::<components::player::AdminFlags>(&clicked)
        .is_some_and(|f| f.untargetable)
        || crate::game_loop::skills::abnormal::is_untargetable(world, clicked)
        || crate::game_loop::skills::abnormal::is_targeting_disabled(world, object_id))
        && !helpers::is_gm(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if helpers::instance_of(world, clicked) != helpers::instance_of(world, object_id)
        || (world.objects.has_component::<model::Player>(&clicked)
            && crate::game_loop::space::visibility::char_info_sight(world, clicked, object_id)
                .is_none())
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if crate::game_loop::character::requests::active_requester(world, object_id).is_some() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    // Must follow every gate above: a refused click must not end spawn
    // protection.
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);

    if helm_ship.is_some() {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if pkt.action_id > 1 {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if shift
        && helpers::is_gm(world, object_id)
        && crate::game_loop::admin::shift_click::on_action_shift(
            world,
            client_id,
            object_id,
            pkt.object_id,
        )
    {
        helpers::send_action_failed(world, client_id);
        return;
    }

    on_action(world, client_id, object_id, pkt.object_id, shift);
}

pub(crate) fn on_action(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target: i32,
    shift: bool,
) {
    let clicked_npc = world.objects.has_component::<npc::Npc>(&target);
    let clicked_player = world.objects.has_component::<model::Player>(&target);
    if crate::game_loop::skills::abnormal::is_control_blocked(world, object_id)
        && (clicked_player
            || (clicked_npc
                && crate::game_loop::servitor::owner_of(world, target).is_none()
                && crate::game_loop::npc::decoy::owner_of(world, target).is_none()
                && !crate::game_loop::skills::trap::is_trap(world, target)))
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // A taunted playable may not click away from the taunter; only items, doors
    // and static objects are exempt.
    if let Some(locked) = world
        .objects
        .get_component::<components::combat::LockedTarget>(&object_id)
        .map(|l| l.0)
        && locked != target
        && (clicked_npc || clicked_player)
    {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY,
            &[],
        );
        return;
    }
    let mut chat_terminated = false;
    if world
        .objects
        .has_component::<components::commerce::GroundItem>(&target)
    {
        // A mercenary ticket on castle grounds is refused to all but the owning
        // clan's `CS_MERCENARIES` holders, siege or not.
        let ticket_refused = (|| {
            let pos = world
                .objects
                .get_component::<components::space::Position>(&target)?;
            let castle_id = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z)?;
            let item_id = world
                .objects
                .get_component::<components::commerce::GroundItem>(&target)
                .map(|g| g.item_id)?;
            if !world
                .data
                .castle_siege_guards
                .is_ticket_of(castle_id, item_id)
            {
                return None;
            }
            let clan_id = world
                .objects
                .get_component::<model::Player>(&object_id)
                .map(|p| p.clan_id)?;
            let owns = clan_id != 0
                && world
                    .clans
                    .get(&clan_id)
                    .is_some_and(|c| c.castle_id == castle_id);
            let privileged = owns
                && crate::game_loop::clans::has_clan_privilege(
                    world,
                    object_id,
                    model::clan::CS_MERCENARIES,
                );
            (!privileged).then_some(())
        })()
        .is_some();
        if ticket_refused {
            helpers::send_sm_to_client(
                world,
                client_id,
                server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_CANCEL_MERCENARY_POSITIONING,
                &[],
            );
            // Selecting an item sends nothing; the old target is released
            // silently.
            let item_pos = world
                .objects
                .get_component::<components::space::Position>(&target)
                .map(|p| (p.x, p.y, p.z, p.heading));
            let player_z = maybe_position(world, object_id).map(|p| p.z);
            match (item_pos, player_z) {
                (Some((ix, iy, iz, heading)), Some(pz)) if (iz - pz).abs() <= 3000 => {
                    let same = world
                        .objects
                        .get_component::<components::combat::ItemTargetRef>(&object_id)
                        .is_some_and(|t| t.0 == target);
                    if same {
                        helpers::send_to_client(
                            world,
                            client_id,
                            server_packets::validate_location(target, ix, iy, iz, heading),
                        );
                    } else {
                        set_ref(world, object_id, None);
                        world
                            .objects
                            .add_components(&object_id, components::combat::ItemTargetRef(target));
                    }
                }
                _ => drop_target_notify(world, object_id),
            }
            helpers::send_action_failed(world, client_id);
            crate::game_loop::combat::set_player_idle_intention(world, object_id);
        } else if !world
            .objects
            .get_component::<model::Player>(&object_id)
            .is_some_and(model::Player::is_flying)
        {
            crate::game_loop::combat::start_pickup_intent(world, object_id, target);
        }
    } else if world.objects.has_component::<model::Player>(&target) {
        let already_targeted = is_targeting(world, object_id, target);
        // Test the sell-buff shop before the ordinary store: a buff seller
        // wears the `PACKAGE_SELL` type.
        if already_targeted
            && target != object_id
            && crate::game_loop::commerce::sell_buffs::on_action(
                world, client_id, object_id, target,
            )
        {
        } else if already_targeted
            && target != object_id
            && !shift
            && (crate::game_loop::commerce::private_store::sell::is_store_owner(world, target)
                || crate::game_loop::commerce::private_store::buy::is_buy_store_owner(
                    world, target,
                )
                || crate::game_loop::commerce::crafting::is_manufacture_owner(world, target))
        {
            crate::game_loop::combat::start_interact_intent(world, object_id, target);
        } else if already_targeted
            && target != object_id
            && !shift
            && is_auto_attackable(world, object_id, target)
        {
            if !cursed_weapon_blocks_attack(world, object_id, target) {
                crate::game_loop::combat::start_attack_intent(world, client_id, object_id, target);
            }
        } else if already_targeted && target != object_id && !shift {
            helpers::send_action_failed(world, client_id);
            chat_terminated = true;
            crate::game_loop::combat::start_follow_intent(world, object_id, target);
        } else {
            set_target(world, client_id, object_id, Some(target));
        }
    } else if let Some(npc) = world.objects.get_component::<npc::Npc>(&target) {
        let targetable = npc.template(&world.data).is_none_or(|t| t.targetable);
        let effect_point = npc
            .template(&world.data)
            .is_some_and(|t| t.type_name == "EffectPoint");
        if effect_point {
            helpers::send_action_failed(world, client_id);
        } else if crate::game_loop::skills::trap::is_trap(world, target)
            || crate::game_loop::npc::decoy::owner_of(world, target).is_some()
        {
            set_target(world, client_id, object_id, Some(target));
        } else if npc
            .template(&world.data)
            .is_some_and(|t| matches!(t.type_name.as_str(), "TerrainObject" | "FlyTerrainObject"))
            && !(shift && helpers::is_gm(world, object_id))
        {
            helpers::send_action_failed(world, client_id);
        } else if targetable {
            world
                .objects
                .add_components(&object_id, components::player::LastFolkNpc(target));
            let is_gm = world
                .objects
                .get_component::<model::Player>(&object_id)
                .is_some_and(|p| p.is_gm(&world.data));
            if shift && is_gm {
                set_target(world, client_id, object_id, Some(target));
                crate::game_loop::admin::npc_info::send_npc_info(
                    world, client_id, object_id, target,
                );
            } else if shift
                && world.cfg.npc.alt_game_view_npc
                && crate::game_loop::servitor::owner_of(world, target).is_none()
                && crate::game_loop::npc::decoy::owner_of(world, target).is_none()
                && crate::game_loop::npc::fake_player::info(world, target).is_none()
            {
                set_target(world, client_id, object_id, Some(target));
                if !helpers::is_dead(world, target) {
                    view::send_npc_view(world, client_id, target);
                }
            } else {
                let already_targeted = is_targeting(world, object_id, target);
                // A shift-click only selects, it never attacks or talks. Any
                // click on your own targeted servitor opens its status window.
                let own_servitor = crate::game_loop::servitor::owner_of(world, target)
                    == Some(object_id)
                    && !world
                        .objects
                        .has_component::<components::summons::PetOf>(&target);
                let decoy = crate::game_loop::npc::decoy::owner_of(world, target).is_some();
                // A fake-player guard in combat is attacked on any click, the
                // selecting one and shift-click included.
                if (!already_targeted || shift)
                    && npc_template(world, target)
                        .is_some_and(data::npc_data::NpcTemplate::is_guard)
                    && ((crate::game_loop::npc::fake_player::is_fake(world, target)
                        && crate::game_loop::combat::has_attack_stance(world, target))
                        || pvp::faction_guard_hostile(world, object_id, target))
                {
                    crate::game_loop::combat::attack_intent(
                        world, client_id, object_id, target, true,
                    );
                }
                if !already_targeted || decoy {
                    set_target(world, client_id, object_id, Some(target));
                } else if !shift || own_servitor {
                    // The chat window sends its own `ActionFailed`, so the tail
                    // one is skipped.
                    chat_terminated = interact_with_npc(world, client_id, object_id, target);
                }
            }
        }
    } else if world
        .objects
        .has_component::<model::static_object::StaticObj>(&target)
    {
        if !is_targeting(world, object_id, target) {
            set_target(world, client_id, object_id, Some(target));
        } else if !shift {
            let near = positions_of(world, object_id, target)
                .is_some_and(|(a, b)| a.distance_2d(&b) <= INTERACTION_DISTANCE);
            if near {
                read_static_object(world, client_id, target);
            } else {
                crate::game_loop::combat::start_interact_intent(world, object_id, target);
            }
        }
    } else if world.objects.has_component::<model::door::Door>(&target) {
        let already_targeted = is_targeting(world, object_id, target);
        let z_ok = positions_of(world, object_id, target)
            .is_some_and(|(player_at, door_at)| (player_at.z - door_at.z).abs() < 400);
        if !already_targeted {
            set_target(world, client_id, object_id, Some(target));
        } else if !shift {
            if is_auto_attackable(world, object_id, target) {
                if z_ok && !cursed_weapon_blocks_attack(world, object_id, target) {
                    crate::game_loop::combat::start_attack_intent(
                        world, client_id, object_id, target,
                    );
                }
            } else {
                door_click_interact(world, client_id, object_id, target);
            }
        }
    }
    if !chat_terminated {
        helpers::send_action_failed(world, client_id);
    }
}

/// The client also sends this on a plain target switch, so a walk-to-cast must
/// survive it; only the attack loop ends, and only when the target is cleared.
pub(crate) fn handle_request_target_canceld(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestTargetCanceld::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if world
        .objects
        .has_component::<components::combat::LockedTarget>(&object_id)
    {
        helpers::send_sm_to_client(
            world,
            client_id,
            server_packets::sm_ids::FAILED_TO_REMOVE_ENMITY,
            &[],
        );
        return;
    }
    crate::game_loop::combat::forget_queued_skill(world, object_id);
    abort_all_skill_casters(world, object_id);
    if pkt.target_lost {
        drop_target(world, client_id, object_id);
    }
    if crate::game_loop::space::airships::in_air_ship(world, object_id)
        && let Some(p) = crate::game_loop::space::position::maybe_position(world, object_id)
    {
        crate::game_loop::net::broadcast::broadcast_including_self(
            world,
            object_id,
            &network::server_packets::target_unselected(object_id, p.x, p.y, p.z),
        );
    }
}

fn drop_target(world: &mut World, client_id: u32, object_id: i32) {
    crate::game_loop::combat::drop_attack_intent(world, object_id);
    set_target(world, client_id, object_id, None);
}

struct TargetInfo {
    z: i32,
    max_hp: i32,
    cur_hp: i32,
    color: i16,
    heading: i32,
    x: i32,
    y: i32,
}

fn target_info(
    world: &World,
    viewer_oid: i32,
    viewer_level: i32,
    target_id: i32,
) -> Option<TargetInfo> {
    if let Some(target) = world.objects.get_component::<model::Player>(&target_id) {
        let pos = world.comp_opt::<components::space::Position>(target_id)?;
        let vitals = world.comp_opt::<components::stats::Vitals>(target_id)?;
        let color = if crate::game_loop::combat::pvp::is_player_auto_attackable(
            world, viewer_oid, target_id,
        ) {
            (viewer_level - target.level).to_i16()
        } else {
            0
        };
        return Some(TargetInfo {
            z: pos.z,
            max_hp: vitals.max_hp,
            cur_hp: vitals.cur_hp.to_i32(),
            color,
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    if let Some(door) = world.objects.get_component::<model::door::Door>(&target_id) {
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        let max_hp = crate::game_loop::npc::doors::door_max_hp(world, door);
        return Some(TargetInfo {
            z: pos.z,
            max_hp,
            cur_hp: door.current_hp,
            color: if is_auto_attackable(world, viewer_oid, target_id) {
                viewer_level.to_i16()
            } else {
                0
            },
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    if world
        .objects
        .has_component::<model::static_object::StaticObj>(&target_id)
    {
        let pos = world
            .objects
            .get_component::<components::space::Position>(&target_id)?;
        return Some(TargetInfo {
            z: pos.z,
            max_hp: 1,
            cur_hp: 1,
            color: 0,
            heading: pos.heading,
            x: pos.x,
            y: pos.y,
        });
    }
    let npc = world.objects.get_component::<npc::Npc>(&target_id)?;
    let pos = world.comp_opt::<components::space::Position>(target_id)?;
    let vitals = world.comp_opt::<components::stats::Vitals>(target_id)?;
    let t = npc.template(&world.data)?;
    Some(TargetInfo {
        z: pos.z,
        max_hp: vitals.max_hp,
        cur_hp: vitals.cur_hp.to_i32(),
        color: if is_auto_attackable(world, viewer_oid, target_id) {
            (viewer_level - t.level).to_i16()
        } else {
            0
        },
        heading: pos.heading,
        x: pos.x,
        y: pos.y,
    })
}

pub(crate) fn set_target(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    new_target: Option<i32>,
) {
    let Some(player) = world.objects.get_component::<model::Player>(&object_id) else {
        return;
    };
    let previous = current(world, object_id);
    let viewer_level = player.level;

    let Some(ppos) = maybe_position(world, object_id) else {
        return;
    };
    // Anti-`/target` exploit: a target over 3000 away in Z is dropped unless it
    // is a party member.
    let new_target = new_target.filter(|&t| {
        let party_member = t != object_id
            && world.objects.has_component::<model::Player>(&t)
            && crate::game_loop::party::same_party(world, object_id, t);
        target_info(world, object_id, viewer_level, t)
            .is_some_and(|i| party_member || (i.z - ppos.z).abs() <= 3000)
    });
    if previous == new_target {
        if let Some(t) = new_target.filter(|&t| t != object_id)
            && let Some(info) = target_info(world, object_id, viewer_level, t)
        {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::validate_location(t, info.x, info.y, info.z, info.heading),
            );
        }
        return;
    }

    let (px, py, pz) = (ppos.x, ppos.y, ppos.z);
    if let Some(t) = new_target {
        let Some(info) = target_info(world, object_id, viewer_level, t) else {
            return;
        };
        if t != object_id {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::validate_location(t, info.x, info.y, info.z, info.heading),
            );
        }
        helpers::send_to_client(
            world,
            client_id,
            server_packets::my_target_selected(t, info.color),
        );
        helpers::send_to_client(
            world,
            client_id,
            server_packets::status_update(
                t,
                helpers::is_playable(world, t),
                0,
                &[
                    (server_packets::status_update_type::MAX_HP, info.max_hp),
                    (server_packets::status_update_type::CUR_HP, info.cur_hp),
                ],
            ),
        );
        broadcast::broadcast_to_others(
            world,
            object_id,
            &server_packets::target_selected(object_id, t, px, py, pz),
        );
        // Sent even when empty: it clears the previous target's buff row.
        let now = world.tick;
        let empty = components::skills::Buffs::default();
        let buffs = world
            .objects
            .get_component::<components::skills::Buffs>(&t)
            .unwrap_or(&empty);
        helpers::send_to_client(
            world,
            client_id,
            network::enter_world::ex_abnormal_status_update_from_target(
                t,
                buffs,
                &world.data.skill_data,
                now,
            ),
        );
    } else {
        // The deselecting client must get `TargetUnselected` too, or its UI
        // keeps the target locked.
        let pkt = server_packets::target_unselected(object_id, px, py, pz);
        helpers::send_to_client(world, client_id, pkt.clone());
        broadcast::broadcast_to_others(world, object_id, &pkt);
    }

    set_ref(world, object_id, new_target);
}

/// The holder's own client must be told too, or it keeps the deleted id
/// selected. Call before sending the target's `DeleteObject`.
pub(crate) fn drop_target_notify(world: &mut World, holder_object_id: i32) {
    if current(world, holder_object_id).is_none()
        && !world
            .objects
            .has_component::<components::combat::ItemTargetRef>(&holder_object_id)
    {
        return;
    }
    set_ref(world, holder_object_id, None);
    let Some(pos) = maybe_position(world, holder_object_id) else {
        return;
    };
    let pkt = server_packets::target_unselected(holder_object_id, pos.x, pos.y, pos.z);
    helpers::send_to_player(world, holder_object_id, pkt.clone());
    broadcast::broadcast_to_others(world, holder_object_id, &pkt);
}

/// Includes ground items, which are held in `ItemTargetRef`.
pub(crate) fn players_targeting(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut holders: Vec<i32> = Vec::new();
    world.objects.for_each_mut::<(
        &model::Player,
        Option<&components::combat::TargetRef>,
        Option<&components::combat::ItemTargetRef>,
    )>(|(p, t, item)| {
        if t.is_some_and(|t| t.0 == Some(object_id)) || item.is_some_and(|i| i.0 == object_id) {
            holders.push(p.object_id);
        }
    });
    holders
}

/// Skips the object itself (a self-targeted GM going invisible). Call before
/// broadcasting its `DeleteObject`.
pub(crate) fn release_target_holders(world: &mut World, object_id: i32) -> Vec<i32> {
    let mut holders = players_targeting(world, object_id);
    holders.retain(|&h| h != object_id);
    for &holder_oid in &holders {
        drop_target_notify(world, holder_oid);
    }
    holders
}

/// Only holders in surrounding regions are released; farther ones keep the gone
/// object selected. A holder with no `RegionCell` counts as near.
pub(crate) fn release_target_holders_around(
    world: &mut World,
    object_id: i32,
    view_region: data::model::region::RegionKey,
) -> Vec<i32> {
    let mut holders = players_targeting(world, object_id);
    holders.retain(|&h| {
        h != object_id
            && crate::game_loop::space::position::region_cell_of(world, h)
                .is_none_or(|r| data::model::region::regions_adjacent(view_region, r))
    });
    for &holder_oid in &holders {
        drop_target_notify(world, holder_oid);
    }
    holders
}

pub(crate) fn current(world: &World, object_id: i32) -> Option<i32> {
    world.comp_opt::<TargetRef>(object_id).and_then(|t| t.0)
}

/// Does not tell the client; use `set_target` or `drop_target_notify` if it
/// must know.
pub(in crate::game_loop) fn set_ref(world: &mut World, object_id: i32, new_target: Option<i32>) {
    world
        .objects
        .remove_component::<components::combat::ItemTargetRef>(&object_id);
    if let Some(t) = world
        .objects
        .get_component_mut::<components::combat::TargetRef>(&object_id)
    {
        t.0 = new_target;
    }
}

pub(crate) fn current_player(world: &World, object_id: i32) -> Option<i32> {
    current(world, object_id).filter(|oid| world.objects.has_component::<model::Player>(oid))
}

pub(crate) fn current_npc(world: &World, object_id: i32) -> Option<i32> {
    current(world, object_id).filter(|oid| world.objects.has_component::<npc::Npc>(oid))
}

pub(crate) fn handle_request_target_action_menu(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, target)) = helpers::player_and_fields::<i32>(world, client_id, body) else {
        return;
    };
    if crate::game_loop::skills::abnormal::is_targeting_disabled(world, player) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    let Some(cell) = crate::game_loop::space::position::region_cell_of(world, player) else {
        return;
    };
    let visible = target != player
        && (world
            .players_visible_from(cell)
            .chain(world.npcs_visible_from(cell))
            .any(|oid| oid == target)
            || world.doors_visible_from(cell).contains(&target));
    if !visible {
        helpers::send_action_failed(world, client_id);
        return;
    }
    if is_targetable(world, target) && is_auto_attackable(world, player, target) {
        set_target(world, client_id, player, Some(target));
    }
}

pub(crate) fn is_targetable(world: &World, object_id: i32) -> bool {
    let flags = world
        .objects
        .get_component::<components::player::AdminFlags>(&object_id);
    let flagged = flags.is_some_and(|f| f.untargetable);
    let template_off = !flags.is_some_and(|f| f.targetable_forced)
        && world
            .objects
            .get_component::<npc::Npc>(&object_id)
            .is_some_and(|n| n.template(&world.data).is_some_and(|t| !t.targetable));
    !flagged
        && !template_off
        && !crate::game_loop::skills::abnormal::is_untargetable(world, object_id)
}
