use crate::game_loop::helpers::send_to_player;
use commons::number::ToNumber;

use crate::game_loop::space::distance::within_2d_xy;

use data::model::Player;

use crate::game_loop::scheduler::ScheduledTask;
use data::model::components::social::PartyRef;
use data::model::components::space::Position;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::party::Party;
use network::server_packets::{self, PartyMemberView};

use crate::game_loop::world::World;

pub(crate) const REQUEST_TIMEOUT_TICKS: u64 = 15 * 10;
/// Extra ticks a party invite stays open past the time shown: the client
/// declines when its bar runs out, and that answer must still find the invite.
const PARTY_INVITE_GRACE_TICKS: u64 = 10;
const POSITION_BROADCAST_TICKS: u64 = 12 * 10;
const LOOT_CHANGE_TIMEOUT_TICKS: u64 = 15 * 10;

pub(crate) fn find_player_by_name(world: &World, name: &str) -> Option<(u32, i32)> {
    world.in_game_clients().find(|&(_, oid)| {
        world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.name.eq_ignore_ascii_case(name))
    })
}

pub(crate) fn party_of(world: &World, object_id: i32) -> Option<(u32, &Party)> {
    let party_id = world.comp_opt::<PartyRef>(object_id)?.0;
    Some((party_id, world.parties.get(&party_id)?))
}

pub(crate) fn member_positions(world: &World, party: &Party) -> Vec<(i32, i32, i32, i32)> {
    party
        .members
        .iter()
        .filter_map(|&m| world.comp_opt::<Position>(m).map(|p| (m, p.x, p.y, p.z)))
        .collect()
}

pub(crate) fn member_view(world: &World, object_id: i32) -> Option<PartyMemberView> {
    let p = world.objects.get_component::<Player>(&object_id)?;
    let v = world.objects.get_component::<Vitals>(&object_id)?;
    let pv = world.objects.get_component::<PlayerVitals>(&object_id)?;
    Some(PartyMemberView {
        object_id,
        name: p.name.clone(),
        cp: pv.cur_cp.to_i32(),
        max_cp: pv.max_cp,
        hp: v.cur_hp.to_i32(),
        max_hp: v.max_hp,
        mp: v.cur_mp.to_i32(),
        max_mp: v.max_mp,
        vitality: p.vitality_points,
        level: p.level,
        class_id: p.class_id,
        race: p.race,
        summons: summon_views(world, object_id),
    })
}

/// The pet first, then servitors; summon type: pet 2, servitor 1.
fn summon_views(world: &World, owner_oid: i32) -> Vec<server_packets::PartySummonView> {
    use crate::game_loop::servitor::{pet_of, servitors_of};
    pet_of(world, owner_oid)
        .map(|oid| (oid, 2u8))
        .into_iter()
        .chain(
            servitors_of(world, owner_oid)
                .into_iter()
                .map(|oid| (oid, 1u8)),
        )
        .filter_map(|(oid, summon_type)| {
            let npc = world.objects.get_component::<data::model::npc::Npc>(&oid)?;
            let v = world.objects.get_component::<Vitals>(&oid)?;
            let template = npc.template(&world.data);
            let name = crate::game_loop::servitor::pet::summon_display_name(
                world,
                oid,
                template.map_or("", |t| t.name.as_str()),
            );
            let level = world
                .objects
                .get_component::<data::model::components::summons::PetOf>(&oid)
                .map(|p| p.level)
                .or_else(|| template.map(|t| t.level))
                .unwrap_or(1);
            Some(server_packets::PartySummonView {
                object_id: oid,
                npc_id: npc.npc_id,
                summon_type,
                name,
                hp: v.cur_hp.to_i32(),
                max_hp: v.max_hp,
                mp: v.cur_mp.to_i32(),
                max_mp: v.max_mp,
                level,
            })
        })
        .collect()
}

pub(crate) fn broadcast_to_party(
    world: &World,
    party_id: u32,
    packet: &[u8],
    exclude: Option<i32>,
) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    for &m in &party.members {
        if exclude == Some(m) {
            continue;
        }
        send_to_player(world, m, packet.to_vec());
    }
}

pub(crate) mod command_channel;
pub(crate) mod divide_adena;
mod invite;
mod loot;
pub(crate) mod membership;
mod rewards;
pub(in crate::game_loop) mod rooms;
mod tactical;

pub(crate) use invite::{
    clear_linked_partner_request, clear_linked_request, handle_request_answer_join_party,
    handle_request_join_party, handle_request_timeout, install_request, partner_request,
};

pub(crate) use loot::{
    distribute_item, handle_answer_party_loot_modification, handle_loot_change_timeout,
    handle_request_party_loot_modification, item_looter,
};
pub(crate) use membership::{
    LeaveType, add_party_member, handle_request_change_party_leader,
    handle_request_oust_party_member, handle_request_withdrawal_party, on_player_leave_world,
    remove_party_member,
};
pub(crate) use rewards::distribute_xp_and_sp;
pub(crate) use tactical::{
    apply_tactical_signs, handle_tactical_sign_target, handle_tactical_sign_use,
};

pub(crate) fn handle_position_broadcast(world: &mut World, party_id: u32, seq: u64) {
    let Some(party) = world.parties.get(&party_id) else {
        return;
    };
    if party.seq != seq {
        return;
    }
    let pkt = server_packets::party_member_position(&member_positions(world, party));
    broadcast_to_party(world, party_id, &pkt, None);
    world.scheduler.schedule(
        world.tick + POSITION_BROADCAST_TICKS,
        ScheduledTask::PartyPositionBroadcast { party_id, seq },
    );
}

pub(crate) fn notify_party_vitals(world: &mut World, object_id: i32) {
    use server_packets::party_window_flags as f;
    let Some((need_combat, need_hp, need_mana)) = need_bar_updates(world, object_id) else {
        return;
    };
    let flags = if need_combat {
        f::CURRENT_CP | f::MAX_CP
    } else {
        0
    } | if need_hp {
        f::CURRENT_HP | f::MAX_HP
    } else {
        0
    } | if need_mana {
        f::CURRENT_MP | f::MAX_MP
    } else {
        0
    };
    if flags != 0 {
        notify_party_window(world, object_id, flags);
    }
    // The Olympiad audience and a duel opponent hear of CP or HP moves only,
    // not MP.
    if need_combat || need_hp {
        crate::game_loop::olympiad::stadium::broadcast_status(world, object_id);
        crate::game_loop::combat::duel::broadcast_status_to_opposite_team(world, object_id);
    }
}

/// Each check also moves its bracket. `None` for a non-player.
fn need_bar_updates(world: &mut World, object_id: i32) -> Option<(bool, bool, bool)> {
    use data::model::components::stats::{BarCheck, BarUpdateChecks, PlayerVitals, Vitals};
    let vitals = *world.objects.get_component::<Vitals>(&object_id)?;
    let cp = *world.objects.get_component::<PlayerVitals>(&object_id)?;
    if !world.objects.has_component::<BarUpdateChecks>(&object_id) {
        let class_id = world
            .objects
            .get_component::<data::model::Player>(&object_id)?
            .class_id;
        let template = world.data.player_templates.get(class_id)?;
        let stats = data::model::components::stats::BaseStats::from_template(template);
        let mods = data::model::components::stats::StatModifiers::default();
        let checks = BarUpdateChecks {
            cp: BarCheck::new(data::model::max_vitals::calc_max_cp(
                &world.data,
                template,
                &stats,
                1,
                &mods,
            )),
            hp: BarCheck::new(data::model::max_vitals::calc_max_hp(
                &world.data,
                template,
                &stats,
                1,
                None,
                &mods,
            )),
            mp: BarCheck::new(data::model::max_vitals::calc_max_mp(
                &world.data,
                template,
                &stats,
                1,
                None,
                &mods,
            )),
        };
        world.objects.add_components(&object_id, checks);
    }
    let checks = world
        .objects
        .get_component_mut::<BarUpdateChecks>(&object_id)?;
    let need_combat = checks.cp.need(cp.cur_cp, f64::from(cp.max_cp));
    let need_hp = checks.hp.need(vitals.cur_hp, f64::from(vitals.max_hp));
    let need_mana = checks.mp.need(vitals.cur_mp, f64::from(vitals.max_mp));
    Some((need_combat, need_hp, need_mana))
}

pub(crate) fn notify_party_all(world: &World, object_id: i32) {
    notify_party_window(world, object_id, server_packets::party_window_flags::ALL);
}

pub(crate) fn notify_party_vitality_points(world: &World, object_id: i32) {
    notify_party_window(
        world,
        object_id,
        server_packets::party_window_flags::VITALITY_POINTS,
    );
}

/// Only to the changer: the others get theirs from `notify_party_all` when the
/// class change sets the level.
pub(crate) fn notify_party_all_to_self(world: &World, object_id: i32) {
    if !world.objects.has_component::<PartyRef>(&object_id) {
        return;
    }
    let Some(view) = member_view(world, object_id) else {
        return;
    };
    let pkt =
        server_packets::party_small_window_update(&view, server_packets::party_window_flags::ALL);
    crate::game_loop::helpers::send_to_player(world, object_id, pkt);
}

fn notify_party_window(world: &World, object_id: i32, flags: u16) {
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&object_id).copied()
    else {
        return;
    };
    let Some(view) = member_view(world, object_id) else {
        return;
    };
    let pkt = server_packets::party_small_window_update(&view, flags);
    broadcast_to_party(world, party_id, &pkt, Some(object_id));
}

pub(crate) fn party_say(
    world: &World,
    speaker: i32,
    line: &crate::game_loop::social::chat::snoop::ChatLine,
) -> bool {
    let Some(PartyRef(party_id)) = world.objects.get_component::<PartyRef>(&speaker).copied()
    else {
        return false;
    };
    let Some(party) = world.parties.get(&party_id) else {
        return true;
    };
    for &m in &party.members {
        if crate::game_loop::social::chat::block_list::is_blocked(world, m, speaker) {
            continue;
        }
        line.send_to(world, m);
    }
    true
}

pub(crate) fn party_members(world: &World, object_id: i32) -> Option<Vec<i32>> {
    world
        .objects
        .get_component::<PartyRef>(&object_id)
        .and_then(|r| world.parties.get(&r.0))
        .map(|p| p.members.clone())
}

pub(crate) fn group_or_self(world: &World, object_id: i32) -> Vec<i32> {
    party_members(world, object_id).unwrap_or_else(|| vec![object_id])
}

pub(crate) fn leader_and_members(world: &World, object_id: i32) -> Option<(i32, Vec<i32>)> {
    let (_, party) = party_of(world, object_id)?;
    Some((party.leader(), party.members.clone()))
}

pub(crate) fn same_party(world: &World, a: i32, b: i32) -> bool {
    world.comp_shared::<PartyRef>(a, b)
}

fn members_within(world: &World, members: &[i32], corpse: (i32, i32), range: f64) -> Vec<i32> {
    members
        .iter()
        .copied()
        .filter(|&m| within_2d_xy(world, m, corpse.0, corpse.1, range))
        .collect()
}
