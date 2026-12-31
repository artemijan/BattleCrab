//! Port of the party flows: `RequestJoinParty`/`RequestAnswerJoinParty`/
//! `RequestWithDrawalParty`/`RequestOustPartyMember`/`RequestChangePartyLeader`
//! + `Party`'s member management, loot-rule voting, the 12 s position
//!   broadcast, and the `PartySmallWindowUpdate` vitals piggyback.
//!   Out of scope (`PLAN_G10_SOCIAL.md)`: duels, block list.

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

/// `Player.REQUEST_TIMEOUT` (15 s) in ticks — the clan and alliance invite
/// timeout.
pub(crate) const REQUEST_TIMEOUT_TICKS: u64 = 15 * 10;
/// How much longer than the time shown to the invited player a party invite
/// stays open, in ticks: their client declines when its bar runs out, and that
/// answer must still find the invite for the inviter to hear of it.
const PARTY_INVITE_GRACE_TICKS: u64 = 10;
/// `PARTY_POSITION_BROADCAST_INTERVAL` (12 s) in ticks.
const POSITION_BROADCAST_TICKS: u64 = 12 * 10;
/// `PARTY_DISTRIBUTION_TYPE_REQUEST_TIMEOUT` (15 s) in ticks.
const LOOT_CHANGE_TIMEOUT_TICKS: u64 = 15 * 10;

// ---------------------------------------------------------------------------
// Small lookups
// ---------------------------------------------------------------------------

/// `World.getPlayer(name)` — case-insensitive scan over in-game players.
pub(crate) fn find_player_by_name(world: &World, name: &str) -> Option<(u32, i32)> {
    world.in_game_clients().find(|&(_, oid)| {
        world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.name.eq_ignore_ascii_case(name))
    })
}

/// The party `object_id` is in, with its id.
pub(crate) fn party_of(world: &World, object_id: i32) -> Option<(u32, &Party)> {
    let party_id = world.comp_opt::<PartyRef>(object_id)?.0;
    Some((party_id, world.parties.get(&party_id)?))
}

/// Where each member stands, as `PartyMemberPosition` lists them.
pub(crate) fn member_positions(world: &World, party: &Party) -> Vec<(i32, i32, i32, i32)> {
    party
        .members
        .iter()
        .filter_map(|&m| world.comp_opt::<Position>(m).map(|p| (m, p.x, p.y, p.z)))
        .collect()
}

/// The member fields the party-window packets carry.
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

/// A member's pet and servitor as party-window rows (Java writes the pet
/// first, then servitors; `getSummonType()`: pet 2, servitor 1). Reads the owner's `SummonRef` link rather than
/// sweeping — which is what makes this callable from `&World`.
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
            // `getName()`: a pet's own name (empty until named), a servitor's
            // template name (the summon effects `setName(template.getName())`).
            let name = crate::game_loop::servitor::pet::summon_display_name(
                world,
                oid,
                template.map_or("", |t| t.name.as_str()),
            );
            // `getLevel()`: a pet's own level (`PetStat`), a servitor's
            // template level.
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

/// `Party.broadcastPacket` — every member, or all but `exclude`.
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
    handle_request_party_loot_modification, spoil_looter,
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

// ---------------------------------------------------------------------------
// Position broadcast + vitals piggyback
// ---------------------------------------------------------------------------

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

/// The `PartySmallWindowUpdate` piggyback: whenever a party member's vitals
/// `StatusUpdate` goes out, the other members' windows refresh too (Java
/// `Player.broadcastStatusUpdate`). Only the bars that left their pixel
/// bracket (`needCpUpdate`/`needHpUpdate`/`needMpUpdate`) are sent, each with
/// its max; nothing when none did.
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
    // The Olympiad audience and, in a duel, the other side's panel hear of
    // a CP or HP move only ("In duel MP updated only with CP or HP").
    if need_combat || need_hp {
        crate::game_loop::olympiad::stadium::broadcast_status(world, object_id);
        crate::game_loop::combat::duel::broadcast_status_to_opposite_team(world, object_id);
    }
}

/// `needCpUpdate()`, `needHpUpdate()`, `needMpUpdate()` in Java's order, each
/// moving its bracket. `None` for a non-player.
fn need_bar_updates(world: &mut World, object_id: i32) -> Option<(bool, bool, bool)> {
    use data::model::components::stats::{BarCheck, BarUpdateChecks, PlayerVitals, Vitals};
    let vitals = *world.objects.get_component::<Vitals>(&object_id)?;
    let cp = *world.objects.get_component::<PlayerVitals>(&object_id)?;
    if !world.objects.has_component::<BarUpdateChecks>(&object_id) {
        // The constructor's level-1, gearless maxima of the class template.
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

/// The all-flags variant, `PartySmallWindowUpdate(this, true)`: level changes
/// (J, fixed: Java never refreshes the level there) and class changes.
pub(crate) fn notify_party_all(world: &World, object_id: i32) {
    notify_party_window(world, object_id, server_packets::party_window_flags::ALL);
}

/// The vitality-only variant (`PlayerStat.setVitalityPoints` adds just the
/// `VITALITY_POINTS` component type before broadcasting).
pub(crate) fn notify_party_vitality_points(world: &World, object_id: i32) {
    notify_party_window(
        world,
        object_id,
        server_packets::party_window_flags::VITALITY_POINTS,
    );
}

/// `setPlayerClass`'s `_party.broadcastPacket(new PartySmallWindowUpdate(this,
/// true))` reaches the changer too; the other members get theirs from
/// [`notify_party_all`] on the `set_level` the class change runs.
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

// ---------------------------------------------------------------------------
// Party chat (`ChatParty`)
// ---------------------------------------------------------------------------

/// Java `AbstractPlayerGroup.broadcastCreatureSay(cs, broadcaster)` on the
/// party: the line goes to every member (speaker included) except those for
/// whom `BlockList.isBlocked(member, broadcaster)`. Returns false when the
/// speaker has no party.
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

/// The members of `object_id`'s party, or `None` when they are not in one.
///
/// The honest lookup. What "solo" *means* differs by caller and the three
/// readings are not interchangeable, so the `Option` is deliberately left for
/// the call site to answer:
///
/// - a party of one — reach for [`group_or_self`];
/// - nobody at all — `.unwrap_or_default()`, e.g. quest kill credit, where a
///   solo killer is already handled separately;
/// - nothing happens — `else { return; }`, which is how Java's
///   `if (party == null)` guards read.
pub(crate) fn party_members(world: &World, object_id: i32) -> Option<Vec<i32>> {
    world
        .objects
        .get_component::<PartyRef>(&object_id)
        .and_then(|r| world.parties.get(&r.0))
        .map(|p| p.members.clone())
}

/// [`party_members`], counting an unpartied player as their own party of one.
///
/// Java's reading wherever a group effect must still reach a solo caster — the
/// trigger skills and the party-affect scope.
pub(crate) fn group_or_self(world: &World, object_id: i32) -> Vec<i32> {
    party_members(world, object_id).unwrap_or_else(|| vec![object_id])
}

/// `(leader, members)` of `object_id`'s party, `None` when solo.
///
/// The shape the raid-entry gates want: they check the leader carries the
/// portal item and then admit the whole group.
pub(crate) fn leader_and_members(world: &World, object_id: i32) -> Option<(i32, Vec<i32>)> {
    let (_, party) = party_of(world, object_id)?;
    Some((party.leader(), party.members.clone()))
}

/// Whether `a` and `b` are in the same party (`Player.isInLooterParty` half —
/// the party-membership test, minus the online/proximity filtering the caller
/// doesn't need for the spoil-owner check).
pub(crate) fn same_party(world: &World, a: i32, b: i32) -> bool {
    world.comp_shared::<PartyRef>(a, b)
}

/// `Party.getActualLooter(sweeper, itemId, spoil=true, corpse)` — who receives
/// a Sweeper loot item. Solo (or a party rule that doesn't spread spoil) → the
/// sweeper. `*_INCLUDING_SPOIL` rules pick a random / by-turn member in loot
/// range of the corpse, falling back to the sweeper when none qualifies.
/// The party members standing within `range` (2D) of a corpse — Java's
/// `getPartyMembersInRange` check that gates both spoil and drop distribution.
fn members_within(world: &World, members: &[i32], corpse: (i32, i32), range: f64) -> Vec<i32> {
    members
        .iter()
        .copied()
        .filter(|&m| within_2d_xy(world, m, corpse.0, corpse.1, range))
        .collect()
}
