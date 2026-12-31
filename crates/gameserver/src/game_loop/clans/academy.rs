//! `lvl_joined_academy > 0` is what makes an academy member, and the graduation
//! reward scales off that joining level. Apprentice and sponsor rows are
//! written straight to the DB even while both are online, since they must
//! match.

use crate::game_loop::character::inventory;
use crate::game_loop::clans::clan_of;
use tracing::info;

use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::clan::SUBUNIT_ACADEMY;
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};

const ACADEMY_CIRCLET: i32 = 8181;

/// Not the same as sitting in the academy sub-pledge: this level outlives a
/// sub-pledge move.
pub(crate) fn is_academy_member(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.lvl_joined_academy > 0)
}

pub(crate) fn member_is_academy(world: &World, clan_id: i32, char_id: i32) -> bool {
    if is_academy_member(world, char_id) {
        return true;
    }
    world
        .clans
        .get(&clan_id)
        .and_then(|c| c.members.iter().find(|m| m.char_id == char_id))
        .is_some_and(|m| m.pledge_type == SUBUNIT_ACADEMY)
}

pub(crate) fn on_join(world: &mut World, player_oid: i32, pledge_type: i32) {
    if pledge_type != SUBUNIT_ACADEMY {
        return;
    }
    let level = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.level);
    set_academy_level(world, player_oid, level);
}

pub(crate) fn on_leave_clan(world: &mut World, player_oid: i32) {
    let (was_academy, apprentice, sponsor) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or((false, 0, 0), |p| {
            (p.lvl_joined_academy > 0, p.apprentice, p.sponsor)
        });
    if was_academy {
        set_academy_level(world, player_oid, 0);
    }
    if apprentice != 0 || sponsor != 0 {
        clear_mentorship(world, player_oid, apprentice, sponsor);
    }
}

fn set_academy_level(world: &mut World, player_oid: i32, level: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.lvl_joined_academy = level;
    }
    let _ = world.db.send(DbCommand::UpdateCharAcademyLevel {
        char_id: player_oid,
        lvl_joined_academy: level,
    });
}

/// Must run before the class actually changes. Returns `true` when a graduation
/// happened.
pub(crate) fn graduate(world: &mut World, player_oid: i32) -> bool {
    let (clan_id, joined_at, name) = match world.objects.get_component::<Player>(&player_oid) {
        Some(p) => (p.clan_id, p.lvl_joined_academy, p.name.clone()),
        None => return false,
    };
    if joined_at == 0 || clan_id == 0 || !world.clans.contains_key(&clan_id) {
        return false;
    }

    // Reward: max at joining level 16 or below, min at 39 or above, `max -
    // (joined - 16) * 20` between. Folding the ends into the middle formula
    // changes the value at 39 and up.
    let cfg = &world.cfg.feature;
    let points = if joined_at <= 16 {
        cfg.complete_academy_max_points
    } else if joined_at >= 39 {
        cfg.complete_academy_min_points
    } else {
        cfg.complete_academy_max_points - (joined_at - 16) * 20
    };
    crate::game_loop::clans::add_clan_reputation(world, clan_id, points);

    set_academy_level(world, player_oid, 0);

    let expelled = server_packets::system_message_with(
        sm_ids::S1_HAS_BEEN_DISMISSED,
        &[SmParam::Text(name.clone())],
    );
    crate::game_loop::clans::broadcast_to_clan(world, clan_id, &expelled);
    crate::game_loop::clans::broadcast_to_clan(
        world,
        clan_id,
        &server_packets::pledge_show_member_list_delete(&name),
    );

    crate::game_loop::clans::remove_clan_member_for_academy(world, clan_id, player_oid);

    send_sm_bare_to_player(
        world,
        player_oid,
        sm_ids::CONGRATULATIONS_YOU_WILL_NOW_GRADUATE_FROM_THE_CLAN_ACADEMY_AND_LEAVE_YOUR_CURRENT_CLAN_YOU_CAN_NOW_JOIN_A_CLAN_WITHOUT_BEING_SUBJECT_TO_ANY_PENALTIES,
    );
    let _ = inventory::add_inventory_item(world, player_oid, ACADEMY_CIRCLET, 1);

    info!("GameLoop: '{name}' graduated from clan {clan_id}'s academy (+{points} rep).");
    true
}

fn set_mentorship(world: &mut World, char_id: i32, apprentice: i32, sponsor: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&char_id) {
        p.apprentice = apprentice;
        p.sponsor = sponsor;
    }
    for clan in world.clans.values_mut() {
        if let Some(m) = clan.members.iter_mut().find(|m| m.char_id == char_id) {
            m.apprentice = apprentice;
            m.sponsor = sponsor;
        }
    }
    let _ = world.db.send(DbCommand::UpdateCharApprenticeSponsor {
        char_id,
        apprentice,
        sponsor,
    });
}

fn clear_mentorship(world: &mut World, player_oid: i32, apprentice: i32, sponsor: i32) {
    set_mentorship(world, player_oid, 0, 0);
    for partner in [apprentice, sponsor] {
        if partner != 0 {
            set_mentorship(world, partner, 0, 0);
        }
    }
}

/// The packet names the two players in either order: the one in the academy is
/// the apprentice. `set` is 1 to pair, 0 to unpair.
pub(crate) fn handle_set_academy_master(world: &mut World, client_id: u32, body: &[u8]) {
    use commons::network::PacketReader;

    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(set), Some(current_name), Some(target_name)) =
        (r.read_i32(), r.read_string(), r.read_string())
    else {
        return;
    };
    let Some(clan_id) = clan_of(world, player_oid) else {
        return;
    };
    if !crate::game_loop::clans::has_clan_privilege(
        world,
        player_oid,
        data::model::clan::CL_APPRENTICE,
    ) {
        send_sm_bare_to_player(
            world,
            player_oid,
            sm_ids::YOU_DO_NOT_HAVE_THE_RIGHT_TO_DISMISS_AN_APPRENTICE,
        );
        return;
    }
    let find = |world: &World, name: &str| -> Option<(i32, i32, String)> {
        let member = world.clans.get(&clan_id)?.member_by_name(name)?;
        Some((member.char_id, member.pledge_type, member.name.clone()))
    };
    let (Some(current), Some(target)) = (find(world, &current_name), find(world, &target_name))
    else {
        return;
    };
    let ((apprentice, _, apprentice_name), (sponsor, _, sponsor_name)) =
        if current.1 == SUBUNIT_ACADEMY {
            (current, target)
        } else {
            (target, current)
        };

    let links_of = |world: &World, id: i32| -> (i32, i32) {
        match world.objects.get_component::<Player>(&id) {
            Some(p) => (p.apprentice, p.sponsor),
            None => world
                .clans
                .get(&clan_id)
                .and_then(|c| c.member(id))
                .map_or((0, 0), |m| (m.apprentice, m.sponsor)),
        }
    };

    let message = if set == 0 {
        let (a_app, a_spon) = links_of(world, apprentice);
        let (s_app, s_spon) = links_of(world, sponsor);
        clear_mentorship(world, apprentice, a_app, a_spon);
        clear_mentorship(world, sponsor, s_app, s_spon);
        server_packets::system_message_with(
            sm_ids::S2_CLAN_MEMBER_C1_S_APPRENTICE_HAS_BEEN_REMOVED,
            &[
                SmParam::Text(sponsor_name.clone()),
                SmParam::Text(apprentice_name.clone()),
            ],
        )
    } else {
        let (a_app, a_spon) = links_of(world, apprentice);
        let (s_app, s_spon) = links_of(world, sponsor);
        if a_spon != 0 || s_app != 0 || a_app != 0 || s_spon != 0 {
            crate::game_loop::clans::send_to_member(
                world,
                player_oid,
                server_packets::system_message_with(
                    sm_ids::S1_2,
                    &[SmParam::Text("Remove previous connections first.".into())],
                ),
            );
            return;
        }
        set_mentorship(world, apprentice, 0, sponsor);
        set_mentorship(world, sponsor, apprentice, 0);
        server_packets::system_message_with(
            sm_ids::S2_HAS_BEEN_DESIGNATED_AS_THE_APPRENTICE_OF_CLAN_MEMBER_S1,
            &[
                SmParam::Text(sponsor_name.clone()),
                SmParam::Text(apprentice_name.clone()),
            ],
        )
    };

    if player_oid != sponsor && player_oid != apprentice {
        crate::game_loop::clans::send_to_member(world, player_oid, message.clone());
    }
    crate::game_loop::clans::send_to_member(world, sponsor, message.clone());
    crate::game_loop::clans::send_to_member(world, apprentice, message);
}

pub(crate) fn notify_partner_on_login(world: &mut World, player_oid: i32) {
    let (apprentice, sponsor, name) = match world.objects.get_component::<Player>(&player_oid) {
        Some(p) => (p.apprentice, p.sponsor, p.name.clone()),
        None => return,
    };
    if sponsor != 0 {
        let msg = server_packets::system_message_with(
            sm_ids::YOUR_APPRENTICE_S1_HAS_LOGGED_IN,
            &[SmParam::Text(name)],
        );
        crate::game_loop::clans::send_to_member(world, sponsor, msg);
    } else if apprentice != 0 {
        let msg = server_packets::system_message_with(
            sm_ids::YOUR_SPONSOR_C1_HAS_LOGGED_IN,
            &[SmParam::Text(name)],
        );
        crate::game_loop::clans::send_to_member(world, apprentice, msg);
    }
}

pub(crate) fn partner_name(world: &World, clan_id: i32, char_id: i32) -> String {
    let (apprentice, sponsor) = match world.objects.get_component::<Player>(&char_id) {
        Some(p) => (p.apprentice, p.sponsor),
        None => world
            .clans
            .get(&clan_id)
            .and_then(|c| c.members.iter().find(|m| m.char_id == char_id))
            .map_or((0, 0), |m| (m.apprentice, m.sponsor)),
    };
    let partner = if apprentice != 0 { apprentice } else { sponsor };
    if partner == 0 {
        return String::new();
    }
    world
        .clans
        .get(&clan_id)
        .and_then(|c| c.members.iter().find(|m| m.char_id == partner))
        .map_or_else(|| "Error".to_string(), |m| m.name.clone())
}
