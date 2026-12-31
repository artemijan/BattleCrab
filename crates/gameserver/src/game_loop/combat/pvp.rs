use crate::game_loop::character::inventory;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::combat::PvpState;
use data::model::region::regions_adjacent;
use network::server_packets;

use crate::game_loop::character::{good_evil, player_info};
use crate::game_loop::helpers::{
    are_two_players, client_for_player, send_sm_to_player, send_to_client,
};
use crate::game_loop::items::cursed_weapon;
use crate::game_loop::net::broadcast;
use crate::game_loop::party::command_channel;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::{clans, combat, siege};

pub(crate) const RELATION_INSIEGE: i32 = 0x200;
pub(crate) const RELATION_ENEMY: i32 = 0x1000;
pub(crate) const RELATION_ALLY: i32 = 0x800;
pub(crate) const RELATION_ATTACKER: i32 = 0x400;
const ATTACKER_SIDE: u8 = 1;

/// The flag blinks (value 2) over its final 20 s.
const PVP_BLINK_TICKS: u64 = 200;

pub(crate) fn is_pk(world: &World, oid: i32) -> bool {
    world.comp_is::<Player>(oid, |p| p.reputation < 0)
}

pub(crate) fn flag_of(world: &World, oid: i32) -> u8 {
    world.comp_or(oid, 0, |s: &PvpState| s.flag)
}

fn in_peace(world: &World, oid: i32) -> bool {
    crate::game_loop::space::zones::has_zone_flag(world, oid, data::zone_data::ZoneKind::Peace)
        || crate::game_loop::space::zones::in_no_pvp(world, oid)
}

/// In an arena: free for all, and no flag is raised. False where a peace zone
/// overlaps the arena.
pub(crate) fn in_pvp_zone(world: &World, oid: i32) -> bool {
    use crate::game_loop::space::zones::has_zone_flag;
    use data::zone_data::ZoneKind;
    has_zone_flag(world, oid, ZoneKind::Pvp) && !has_zone_flag(world, oid, ZoneKind::Peace)
}

/// An arena or a running siege zone; an overlapping peace or no-PvP zone turns
/// it off. Deaths and kills read this; `in_pvp_zone` is only the arena half.
pub(crate) fn inside_pvp_zone(world: &World, oid: i32) -> bool {
    in_pvp_zone(world, oid)
        || (active_siege_residence(world, oid).is_some() && !in_peace(world, oid))
}

pub(crate) fn active_siege_residence(world: &World, oid: i32) -> Option<i32> {
    let pos = world
        .objects
        .get_component::<data::model::components::space::Position>(&oid)?;
    siege::active_siege_residence_at(world, pos.x, pos.y, pos.z)
}

/// Set for a registered participant wherever they stand, unlike `is_in_siege`,
/// which also requires the siege zone; `PeaceZoneMode = 1` depends on that.
pub(crate) fn has_siege_state(world: &World, oid: i32) -> bool {
    let clan_id = clan_of_or_zero(world, oid);
    clan_id != 0
        && world
            .sieges
            .values()
            .any(|s| s.in_progress && s.is_registered(clan_id))
}

pub(crate) fn is_in_siege(world: &World, oid: i32) -> bool {
    let Some(castle_id) = active_siege_residence(world, oid) else {
        return false;
    };
    let clan_id = clan_of_or_zero(world, oid);
    clan_id != 0
        && world
            .sieges
            .get(&castle_id)
            .is_some_and(|s| s.is_registered(clan_id))
}

fn in_active_siege_together(world: &World, a_oid: i32, b_oid: i32) -> bool {
    matches!(
        (active_siege_residence(world, a_oid), active_siege_residence(world, b_oid)),
        (Some(a), Some(b)) if a == b
    )
}

pub(crate) fn is_on_dark_side(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&object_id)
        .and_then(|p| world.clans.get(&p.clan_id))
        .filter(|c| c.castle_id != 0)
        .and_then(|c| world.castle(c.castle_id))
        .is_some_and(|c| c.side == data::model::castle::CastleSide::Dark)
}

/// A legitimate `PvP` target (shorter flag, no karma on kill): a PK, flagged, or
/// of a dark-side clan. Party mates never are; a mutual clan war is.
pub(crate) fn check_if_pvp(world: &World, self_oid: i32, target_oid: i32) -> bool {
    if self_oid == target_oid {
        return false;
    }
    if is_pk(world, target_oid)
        || flag_of(world, target_oid) > 0
        || is_on_dark_side(world, target_oid)
    {
        return true;
    }
    let party = |oid: i32| command_channel::party_id_of(world, oid);
    if party(self_oid).is_some() && party(self_oid) == party(target_oid) {
        return false;
    }
    // Academy members (pledge type -1) on either side are left out of the
    // clan-war leg.
    let clan_of = |oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .filter(|p| p.pledge_type != -1)
            .map_or(0, |p| p.clan_id)
    };
    clans::mutual_war_between(world, clan_of(self_oid), clan_of(target_oid))
}

fn same_command_channel(world: &World, a_oid: i32, b_oid: i32) -> bool {
    let cc = |oid: i32| {
        command_channel::party_id_of(world, oid)
            .and_then(|pid| command_channel::cc_id_of_party(world, pid))
    };
    match (cc(a_oid), cc(b_oid)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// `attacker` may be a player, a summon or an NPC; the order of the checks
/// below matters.
pub(crate) fn is_player_auto_attackable(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    use crate::game_loop::npc::npc_template;
    use crate::game_loop::servitor::owner_of;

    if world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&target_oid)
        .is_some_and(|f| f.hidden)
        || crate::game_loop::skills::abnormal::is_untargetable(world, target_oid)
    {
        return false;
    }
    if attacker_oid == target_oid || owner_of(world, attacker_oid) == Some(target_oid) {
        return false;
    }
    let template = npc_template(world, attacker_oid);
    if template.is_some_and(|t| t.type_name == "FriendlyMob") {
        return false;
    }
    let playable = crate::game_loop::helpers::is_playable(world, attacker_oid);
    if !playable
        && combat::is_npc_oid(attacker_oid)
        && template.is_none_or(data::npc_data::NpcTemplate::is_monster)
    {
        return true;
    }
    let attacker_player = acting_player(world, attacker_oid);
    let attacker_is_player = world.objects.has_component::<Player>(&attacker_oid);
    if playable && combat::duel::duelling_each_other(world, target_oid, attacker_player) {
        return true;
    }
    let party = |oid: i32| command_channel::party_id_of(world, oid);
    if attacker_is_player && party(target_oid).is_some() && party(target_oid) == party(attacker_oid)
    {
        return false;
    }
    if attacker_is_player && crate::game_loop::olympiad::in_match(world, attacker_oid) {
        return crate::game_loop::olympiad::matches::is_fighting(world, target_oid)
            && crate::game_loop::olympiad::matches::same_match(world, attacker_oid, target_oid);
    }
    let team = |oid: i32| world.comp_or(oid, 0, |p: &Player| p.team);
    if crate::game_loop::events::tvt::is_on_event(world, target_oid) {
        let solo = world
            .objects
            .get_component::<Player>(&target_oid)
            .is_some_and(|p| p.on_solo_event);
        return solo || team(target_oid) != team(attacker_oid);
    }
    if playable {
        if in_peace(world, target_oid) {
            return false;
        }
        if world.cfg.character.alt_command_channel_friends
            && same_command_channel(world, attacker_player, target_oid)
        {
            return false;
        }
        let target_clan = clan_of_or_zero(world, target_oid);
        let attacker_clan = clan_of_or_zero(world, attacker_player);
        if target_clan != 0 && attacker_clan != 0 {
            if target_clan != attacker_clan
                && let Some(castle_id) = active_siege_residence(world, target_oid)
                    .filter(|&id| !data::zone_data::is_fort(id))
                && let Some(siege) = world.sieges.get(&castle_id)
            {
                if siege.is_defender(attacker_clan) && siege.is_defender(target_clan) {
                    return false;
                }
                if siege.is_attacker(attacker_clan) && siege.is_attacker(target_clan) {
                    return world
                        .castles
                        .iter()
                        .find(|c| c.id == castle_id)
                        .is_some_and(|c| c.first_mid_victory);
                }
            }
            let academy = world
                .objects
                .get_component::<Player>(&target_oid)
                .is_some_and(|p| p.pledge_type == -1);
            if !academy
                && let Some(war) = clans::wars::war_between(world, attacker_clan, target_clan)
            {
                use data::model::clan::ClanWarState;
                let declared = matches!(
                    war.state,
                    ClanWarState::Declaration | ClanWarState::BloodDeclaration
                );
                if war.state == ClanWarState::Mutual || (declared && war.attacker_id == target_clan)
                {
                    return true;
                }
            }
        }
        let in_siege = |oid: i32| active_siege_residence(world, oid).is_some();
        let both_pvp =
            inside_pvp_zone(world, target_oid) && inside_pvp_zone(world, attacker_player);
        let both_siege = in_siege(target_oid) && in_siege(attacker_player);
        if both_pvp && !both_siege {
            return true;
        }
        if attacker_is_player && target_clan != 0 && target_clan == attacker_clan {
            return false;
        }
        let ally = |oid: i32| world.comp_or(oid, 0, |p: &Player| p.ally_id);
        if attacker_is_player && ally(target_oid) != 0 && ally(target_oid) == ally(attacker_oid) {
            return false;
        }
        if both_pvp && both_siege {
            return true;
        }
        if good_evil::enabled(world) && good_evil::opposed(world, target_oid, attacker_player) {
            return true;
        }
    }
    if let Some(t) = template.filter(|_| !playable) {
        if t.type_name == "Defender" {
            let clan = clan_of_or_zero(world, target_oid);
            return clan != 0
                && active_siege_residence(world, target_oid)
                    .filter(|&id| !data::zone_data::is_fort(id))
                    .and_then(|id| world.sieges.get(&id))
                    .is_some_and(|s| s.is_attacker(clan));
        }
        if t.is_guard() {
            return faction_guard_hostile(world, target_oid, attacker_oid)
                || is_pk(world, target_oid);
        }
    }
    is_pk(world, target_oid) || flag_of(world, target_oid) > 0
}

/// The caller has already checked that the NPC is a `Guard`.
pub(crate) fn faction_guard_hostile(world: &World, player_oid: i32, guard_oid: i32) -> bool {
    let cfg = &world.cfg.custom_misc;
    if !cfg.faction_system_enabled || !cfg.faction_guards_enabled {
        return false;
    }
    let Some(player) = world.objects.get_component::<Player>(&player_oid) else {
        return false;
    };
    let Some(template) = crate::game_loop::npc::npc_template(world, guard_oid) else {
        return false;
    };
    (player.is_good && template.is_clan(std::slice::from_ref(&cfg.faction_evil_team_name)))
        || (player.is_evil && template.is_clan(std::slice::from_ref(&cfg.faction_good_team_name)))
}

/// The player behind an actor: a summon's or symbol totem's owner; anything
/// else is returned unchanged.
pub(crate) fn protection_blessing_blocks(world: &World, actor: i32, target: i32) -> bool {
    let Some((ap, tp)) = acting_players(world, actor, target) else {
        return false;
    };
    let (a, t) = (ap.object_id, tp.object_id);
    if crate::game_loop::space::zones::has_zone_flag(world, t, data::zone_data::ZoneKind::Pvp) {
        return false;
    }
    let blessed =
        |oid: i32| crate::game_loop::skills::abnormal::has_abnormal_type(world, oid, "PK_PROTECT");
    (blessed(t) && ap.level - tp.level >= 10 && ap.reputation < 0)
        || (blessed(a) && tp.level - ap.level >= 10 && tp.reputation < 0)
}

/// Blessing of Protection: a chaotic character 10+ levels above a blessed
/// newbie and that newbie cannot touch each other. A `PvP` zone on the target
/// suspends it.
pub(crate) fn cursed_weapon_blocks(world: &World, actor: i32, target: i32, cast: bool) -> bool {
    let Some((ap, tp)) = acting_players(world, actor, target) else {
        return false;
    };
    let target_cursed = tp.cursed_weapon_equipped_id != 0;
    if cast {
        target_cursed && (ap.level <= 20 || tp.level <= 20)
    } else {
        (target_cursed && ap.level <= 20) || (ap.cursed_weapon_equipped_id != 0 && tp.level <= 20)
    }
}

/// Attacks and casts differ on purpose: a cast only refuses an attack on a
/// wielder, but does so when either side is level 20 or below.
fn acting_players(world: &World, actor: i32, target: i32) -> Option<(&Player, &Player)> {
    Some((
        world.comp_opt(acting_player(world, actor))?,
        world.comp_opt(acting_player(world, target))?,
    ))
}

pub(crate) fn acting_player(world: &World, object_id: i32) -> i32 {
    crate::game_loop::servitor::owner_of(world, object_id)
        .or_else(|| {
            world
                .objects
                .get_component::<data::model::components::summons::SummonerRef>(&object_id)
                .map(|s| s.0)
        })
        .unwrap_or(object_id)
}

pub(crate) fn update_pvp_status(world: &mut World, object_id: i32) {
    if in_pvp_zone(world, object_id) || active_siege_residence(world, object_id).is_some() {
        return;
    }
    let ticks = world.cfg.pvp.normal_ticks();
    set_flag_lasts(world, object_id, ticks);
}

pub(crate) fn update_pvp_status_target(world: &mut World, object_id: i32, target_oid: i32) {
    let object_id = acting_player(world, object_id);
    // Hitting a summon flags like hitting its owner, but the zone tests stay on
    // the target itself.
    let target_player = acting_player(world, target_oid);

    if object_id == target_player || !world.objects.has_component::<Player>(&target_player) {
        return;
    }
    // Fighting the other faction raises no flag, but hitting its servitor still
    // does.
    if good_evil::enabled(world)
        && target_oid == target_player
        && good_evil::opposed(world, object_id, target_player)
    {
        return;
    }
    if combat::duel::are_dueling(world, object_id, target_player) {
        return;
    }
    // A summon carries no cached zone flags, so its arena test asks the zone
    // index.
    let target_in_arena = if target_oid == target_player {
        in_pvp_zone(world, target_oid)
    } else {
        crate::game_loop::space::zones::in_zone(world, target_oid, data::zone_data::ZoneKind::Pvp)
    };
    if in_pvp_zone(world, object_id) && target_in_arena {
        return;
    }
    if in_active_siege_together(world, object_id, target_oid) {
        return;
    }
    if is_pk(world, target_player) {
        return;
    }
    let ticks = if check_if_pvp(world, object_id, target_player) {
        world.cfg.pvp.pvp_ticks()
    } else {
        world.cfg.pvp.normal_ticks()
    };
    set_flag_lasts(world, object_id, ticks);
}

/// Argument order matters: the bits describe the subject; only ENEMY versus
/// ALLY is symmetric.
fn siege_relation_bits(world: &World, subject_oid: i32, other_oid: i32) -> i32 {
    let subject_state = siege_state_of(world, subject_oid);
    if subject_state == 0 {
        return 0;
    }
    let mut bits = RELATION_INSIEGE;
    if subject_state == siege_state_of(world, other_oid) {
        bits |= RELATION_ALLY;
    } else {
        bits |= RELATION_ENEMY;
    }
    if subject_state == ATTACKER_SIDE {
        bits |= RELATION_ATTACKER;
    }
    bits
}

fn siege_state_of(world: &World, object_id: i32) -> u8 {
    world.comp_or(object_id, 0, |p: &Player| p.siege_state)
}

pub(crate) fn is_siege_friend(world: &World, player_oid: i32, target_oid: i32) -> bool {
    let Some((state, side)) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| (p.siege_state, p.siege_side))
    else {
        return false;
    };
    if state == 0 || active_siege_residence(world, player_oid).is_none() {
        return false;
    }
    let Some(first_mid_victory) = world
        .castles
        .iter()
        .find(|c| c.id == side)
        .map(|c| c.first_mid_victory)
    else {
        return false;
    };
    if target_oid == player_oid {
        return false;
    }
    let Some(target) = world.objects.get_component::<Player>(&target_oid) else {
        return false;
    };
    if target.siege_side != side || target.siege_state != state {
        return false;
    }
    if state == ATTACKER_SIDE {
        if !first_mid_victory {
            return true;
        }
        return siege::owner_clan_id_opt(world, side).is_none();
    }
    true
}

pub(crate) fn full_relation(world: &World, subject_oid: i32, viewer_oid: i32) -> i32 {
    player_info::relation_to(world, subject_oid, viewer_oid)
        | siege_relation_bits(world, subject_oid, viewer_oid)
        | clans::war_relation_bits(world, subject_oid, viewer_oid)
}

/// Summons report their owner's relation, reputation and flag. An invisible
/// player is left out, its summons are not.
fn relation_packet(
    world: &World,
    subject_oid: i32,
    relation: i32,
    auto_attackable: bool,
) -> Vec<u8> {
    let (reputation, pvp_flag) = relation_parts(world, subject_oid);
    let hidden = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&subject_oid)
        .is_some_and(|f| f.hidden);
    let summons = crate::game_loop::servitor::pet::pet_of(world, subject_oid)
        .into_iter()
        .chain(crate::game_loop::servitor::servitors_of(world, subject_oid));
    let entries: Vec<server_packets::Relation> = (!hidden)
        .then_some(subject_oid)
        .into_iter()
        .chain(summons)
        .map(|object_id| server_packets::Relation {
            object_id,
            relation,
            auto_attackable,
            reputation,
            pvp_flag,
        })
        .collect();
    server_packets::relation_changed_multi(&entries)
}

/// `CharInfo` has no clan-leader field, so the crown rides `RelationChanged`:
/// send this next to every `CharInfo`.
pub(crate) fn sendinfo_relation_changed(
    world: &World,
    subject_oid: i32,
    viewer_oid: i32,
) -> Vec<u8> {
    relation_packet(
        world,
        subject_oid,
        full_relation(world, subject_oid, viewer_oid),
        is_player_auto_attackable(world, viewer_oid, subject_oid),
    )
}

/// The relation bitmask depends on the viewer, so it must never be computed
/// outside the per-viewer loop.
fn relation_parts(world: &World, oid: i32) -> (i32, u8) {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return (0, 0);
    };
    (p.reputation, flag_of(world, oid))
}

pub(crate) fn broadcast_siege_relation(world: &World, object_id: i32) {
    let Some(my_region) = region_cell_of(world, object_id) else {
        return;
    };
    let my_client = client_for_player(world, object_id);
    for cs in world.clients.values() {
        let ClientSession::InGame(s) = cs else {
            continue;
        };
        let viewer = s.player_object_id();
        if viewer == object_id {
            continue;
        }
        let Some(vr) = region_cell_of(world, viewer) else {
            continue;
        };
        if !regions_adjacent(my_region, vr) {
            continue;
        }
        cs.send(sendinfo_relation_changed(world, object_id, viewer));
        if let Some(mc) = my_client {
            send_to_client(
                world,
                mc,
                sendinfo_relation_changed(world, viewer, object_id),
            );
        }
    }
}

/// Leaving an active siege zone flags an unflagged player; an already flagged
/// one keeps its timer unrefreshed.
pub(crate) fn start_pvp_flag_on_siege_exit(world: &mut World, object_id: i32) {
    if flag_of(world, object_id) == 0 {
        let ticks = world.cfg.pvp.normal_ticks();
        set_flag_lasts(world, object_id, ticks);
    }
}

fn set_flag_lasts(world: &mut World, object_id: i32, ticks: u64) {
    let expires = world.tick + ticks;
    let Some(st) = world.objects.get_component_mut::<PvpState>(&object_id) else {
        return;
    };
    st.expires_tick = expires;
    if st.flag == 0 {
        update_pvp_flag(world, object_id, 1);
    }
}

pub(crate) fn update_pvp_flag(world: &mut World, object_id: i32, value: u8) {
    {
        let Some(st) = world.objects.get_component_mut::<PvpState>(&object_id) else {
            return;
        };
        if st.flag == value {
            return;
        }
        st.flag = value;
    }
    crate::game_loop::npc::doppelganger::sync_pvp_flag(world, object_id, value);
    let reputation = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(0, |p| p.reputation);
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::status_update(
            object_id,
            true,
            0,
            &[(
                server_packets::status_update_type::PVP_FLAG,
                i32::from(value),
            )],
        ),
    );
    let own_summons: Vec<server_packets::Relation> =
        crate::game_loop::servitor::pet::pet_of(world, object_id)
            .into_iter()
            .chain(crate::game_loop::servitor::servitors_of(world, object_id))
            .map(|summon| server_packets::Relation {
                object_id: summon,
                relation: full_relation(world, object_id, object_id),
                auto_attackable: false,
                reputation,
                pvp_flag: value,
            })
            .collect();
    if !own_summons.is_empty() {
        crate::game_loop::helpers::send_to_player(
            world,
            object_id,
            server_packets::relation_changed_multi(&own_summons),
        );
    }
    crate::game_loop::character::player_info::refresh_relations_to_onlookers(world, object_id);
}

pub(crate) fn pvp_flag_tick(world: &mut World) {
    let now = world.tick;
    let mut ended: Vec<i32> = Vec::new();
    let mut blink: Vec<i32> = Vec::new();
    let mut solid: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Player, &PvpState)>(|(p, st)| {
            if st.flag == 0 {
                return;
            }
            if now >= st.expires_tick {
                ended.push(p.object_id);
            } else if now >= st.expires_tick.saturating_sub(PVP_BLINK_TICKS) {
                if st.flag != 2 {
                    blink.push(p.object_id);
                }
            } else if st.flag != 1 {
                solid.push(p.object_id);
            }
        });
    for oid in ended {
        // The expiry stays; flag 0 is the "not flagged" state.
        update_pvp_flag(world, oid, 0);
    }
    for oid in blink {
        update_pvp_flag(world, oid, 2);
    }
    for oid in solid {
        update_pvp_flag(world, oid, 1);
    }
}

/// Reputation is stored negative, so the caller subtracts this.
pub(crate) fn calculate_karma_gain(pk_count: i32) -> i32 {
    if pk_count < 99 {
        (((f64::from(pk_count) * 0.5) + 1.0) * 60.0 * 12.0).to_i32()
    } else if pk_count < 180 {
        (((f64::from(pk_count) * 0.125) + 37.75) * 60.0 * 12.0).to_i32()
    } else {
        43_200
    }
}

pub(crate) fn calculate_summon_karma_gain(pk_count: i32) -> i32 {
    ((((f64::from(pk_count) * 0.375) + 1.0) * 60.0 * 4.0).to_i32() - 150).min(10_800)
}

pub(crate) fn get_killer_rep_and_pk(world: &mut World, killer_oid: i32) -> Option<(i32, i32)> {
    let p = world.objects.get_component::<Player>(&killer_oid)?;
    Some((p.reputation, p.pk_kills))
}
/// Counters and title move only when the victim is the player itself; a slain
/// summon moves reputation alone.
pub(crate) fn on_kill_update_pvp_reputation(world: &mut World, killer_oid: i32, victim_oid: i32) {
    let killer_oid = acting_player(world, killer_oid);
    let target_is_player = world.objects.has_component::<Player>(&victim_oid);
    let killed_player = if target_is_player {
        victim_oid
    } else {
        match crate::game_loop::servitor::owner_of(world, victim_oid) {
            Some(owner) => owner,
            None => return,
        }
    };
    if !are_two_players(world, killer_oid, killed_player) {
        return;
    }
    // Must stay ahead of the olympiad, duel, siege and PvP-zone bails: a
    // cursed-weapon kill scores everywhere and gives no PvP, PK or karma.
    if cursed_weapon::on_player_kill(world, killer_oid, victim_oid) {
        return;
    }
    if crate::game_loop::olympiad::in_match(world, killer_oid)
        || crate::game_loop::olympiad::in_match(world, killed_player)
    {
        return;
    }
    if combat::duel::is_in_duel(world, killer_oid) && combat::duel::is_in_duel(world, killed_player)
    {
        return;
    }
    if target_is_player
        && active_siege_residence(world, killer_oid).is_some()
        && active_siege_residence(world, killed_player).is_some()
    {
        if !is_siege_friend(world, killer_oid, killed_player) {
            let (killer_clan, victim_clan) = (
                clan_of_or_zero(world, killer_oid),
                clan_of_or_zero(world, killed_player),
            );
            if killer_clan != 0 && victim_clan != 0 {
                world.siege_kill_counts.entry(killer_clan).or_default().0 += 1;
                world.siege_kill_counts.entry(victim_clan).or_default().1 += 1;
            }
        }
        return;
    }
    if inside_pvp_zone(world, killer_oid)
        || inside_pvp_zone(world, victim_oid)
        || (!target_is_player
            && crate::game_loop::space::zones::in_zone(
                world,
                victim_oid,
                data::zone_data::ZoneKind::Pvp,
            ))
    {
        return;
    }

    let legitimate = check_if_pvp(world, killer_oid, killed_player);

    let Some((killer_rep, killer_pk)) = get_killer_rep_and_pk(world, killer_oid) else {
        return;
    };
    let victim_rep = world
        .objects
        .get_component::<Player>(&killed_player)
        .map_or(0, |p| p.reputation);
    let level_diff = {
        let v = world
            .objects
            .get_component::<Player>(&killed_player)
            .map_or(0, |p| p.level);
        let k = world
            .objects
            .get_component::<Player>(&killer_oid)
            .map_or(0, |p| p.level);
        v - k
    };

    let reputation_increase = world.cfg.pvp.reputation_increase;
    if legitimate {
        if victim_rep < 0 && killer_rep >= 0 && level_diff < 11 && level_diff > -11 {
            set_reputation(world, killer_oid, killer_rep + reputation_increase);
        }
        if target_is_player {
            if let Some(p) = world.objects.get_component_mut::<Player>(&killer_oid) {
                p.pvp_kills = p.pvp_kills.saturating_add(1);
            }
            // Only a PvP kill updates the title; a PK kill does not.
            update_pvp_title_and_color(world, killer_oid, false);
        }
    } else {
        let counts_as_pk = if killer_rep > 0 && killer_pk == 0 {
            set_reputation(world, killer_oid, 0);
            true
        } else if !good_evil::enabled(world)
            || good_evil::same_side(world, killer_oid, killed_player)
        {
            let gain = if target_is_player {
                calculate_karma_gain(killer_pk)
            } else {
                calculate_summon_karma_gain(killer_pk)
            };
            set_reputation(world, killer_oid, killer_rep.saturating_sub(gain));
            true
        } else {
            false
        };
        if counts_as_pk
            && target_is_player
            && let Some(p) = world.objects.get_component_mut::<Player>(&killer_oid)
        {
            p.pk_kills = p.pk_kills.saturating_add(1);
        }
    }

    player_info::broadcast_user_info_of(world, killer_oid, &[data::enums::UserInfoType::Social]);

    crate::game_loop::items::check_item_restriction(world, killer_oid);
}

/// Only ever raises the title: a player below the first rung keeps the one they
/// had.
pub(crate) fn update_pvp_title_and_color(world: &mut World, player_oid: i32, broadcast: bool) {
    if good_evil::enabled(world) {
        return;
    }
    let Some(kills) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.pvp_kills)
    else {
        return;
    };
    let Some(rank) = world.cfg.pvp_title_color.rank_for(kills) else {
        return;
    };
    let (title, color) = (
        data::model::player_title(&format!("® {} ®", rank.title)),
        rank.color,
    );
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.title = title;
        p.title_color = color;
    }
    if broadcast {
        player_info::broadcast_user_info_of(world, player_oid, &[data::enums::UserInfoType::Clan]);
    }
}

/// Kept apart from the reputation update, which returns early in `PvP` zones. The
/// victim's flag picks `PvP` or PK; the guards test the victim.
pub(crate) fn pay_kill_reward(world: &mut World, killer_oid: i32, victim_oid: i32) {
    let victim_flagged = world
        .objects
        .get_component::<PvpState>(&victim_oid)
        .is_some_and(|f| f.flag != 0);
    pay_kill_reward_item(world, killer_oid, victim_oid, victim_flagged);
}

pub(crate) fn pay_kill_reward_item(world: &mut World, killer_oid: i32, victim_oid: i32, pvp: bool) {
    let cfg = world.cfg.pvp_reward.clone();
    if !cfg.reward_pvp && !cfg.reward_pk {
        return;
    }
    if cfg.disable_in_instances
        && world
            .objects
            .get_component::<data::model::components::space::InstanceId>(&victim_oid)
            .is_some_and(|i| i.0 != 0)
    {
        return;
    }
    if cfg.disable_in_pvp_zones && inside_pvp_zone(world, victim_oid) {
        return;
    }
    let (enabled, item_id, amount, message) = if pvp {
        (
            cfg.reward_pvp,
            cfg.pvp_item_id,
            cfg.pvp_item_amount,
            cfg.pvp_message,
        )
    } else {
        (
            cfg.reward_pk,
            cfg.pk_item_id,
            cfg.pk_item_amount,
            cfg.pk_message,
        )
    };
    if !enabled || amount <= 0 {
        return;
    }
    inventory::add_inventory_item(world, killer_oid, item_id, amount);
    if message {
        send_sm_to_player(
            world,
            killer_oid,
            server_packets::sm_ids::YOU_HAVE_OBTAINED_S2_S1,
            &[
                server_packets::SmParam::ItemName(item_id),
                server_packets::SmParam::Long(amount),
            ],
        );
    }
}

/// The caller checks that the killer is not a GM.
pub(crate) fn announce_pk_pvp(world: &World, killer_name: &str, target_name: &str, pk: bool) {
    let cfg = &world.cfg.custom_misc;
    if !cfg.announce_pk_pvp {
        return;
    }
    let template = if pk {
        &cfg.announce_pk_msg
    } else {
        &cfg.announce_pvp_msg
    };
    let msg = template
        .replace("$killer", killer_name)
        .replace("$target", target_name);
    if cfg.announce_pk_pvp_normal_message {
        let sm = server_packets::system_message_with(
            server_packets::sm_ids::S1_3,
            &[server_packets::SmParam::Text(msg)],
        );
        world.broadcast_to_all_online(&sm);
    } else {
        let say =
            server_packets::creature_say(0, data::enums::ChatType::Announcement, "", &msg, None);
        world.broadcast_to_all_online(&say);
        crate::game_loop::social::chat::snoop::mirror_say_to_all_online(world, &say);
    }
}

pub(crate) fn set_reputation(world: &mut World, oid: i32, value: i32) {
    let value = value.min(world.cfg.pvp.max_reputation);
    let Some(p) = world.objects.get_component_mut::<data::model::Player>(&oid) else {
        return;
    };
    if p.reputation == value {
        return;
    }
    p.reputation = value;
    crate::game_loop::helpers::send_sm_to_player(
        world,
        oid,
        server_packets::sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1,
        &[server_packets::SmParam::Int(value)],
    );
    crate::game_loop::character::player_info::broadcast_reputation(world, oid);
}
