use super::CLAN_ADVENT_SKILL_ID;
use super::CLAN_ADVENT_SKILL_LEVEL;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::clan::Clan;
use data::model::components::skills::ClanSkills;
use db::DbCommand;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

pub(crate) fn online_members(world: &World, clan_id: i32) -> Vec<i32> {
    let Some(clan) = world.clans.get(&clan_id) else {
        return Vec::new();
    };
    clan.members
        .iter()
        .map(|m| m.char_id)
        .filter(|&oid| helpers::client_for_player(world, oid).is_some())
        .collect()
}

pub(super) fn sync_members(world: &mut World, clan_id: i32, copy: fn(&mut Player, &Clan)) {
    for oid in online_members(world, clan_id) {
        if let Some(clan) = world.clans.get(&clan_id)
            && let Some(player) = world.objects.get_component_mut::<Player>(&oid)
        {
            copy(player, clan);
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
}

pub(crate) fn apply_clan_advent(world: &mut World, object_id: i32) {
    let already = has_buff(world, object_id, CLAN_ADVENT_SKILL_ID);
    if already {
        return;
    }
    let Some(skill) = skill_by_id(world, CLAN_ADVENT_SKILL_ID, CLAN_ADVENT_SKILL_LEVEL) else {
        return;
    };
    crate::game_loop::skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
}

pub(crate) fn remove_clan_advent(world: &mut World, object_id: i32) {
    crate::game_loop::skills::effects::handle_buff_expire(world, object_id, CLAN_ADVENT_SKILL_ID);
}

pub(crate) fn apply_clan_advent_on_login(world: &mut World, clan_id: i32, object_id: i32) {
    let is_leader = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.leader_id == object_id);
    if is_leader {
        for oid in online_members(world, clan_id) {
            apply_clan_advent(world, oid);
        }
    } else {
        apply_clan_advent_with_leader(world, clan_id, object_id);
    }
}

pub(super) fn apply_clan_advent_with_leader(world: &mut World, clan_id: i32, object_id: i32) {
    let leader = world.clans.get(&clan_id).map(|c| c.leader_id);
    if leader.is_some_and(|leader| helpers::client_for_player(world, leader).is_some()) {
        apply_clan_advent(world, object_id);
    }
}

pub(crate) fn reapply_clan_advent_on_profession_change(world: &mut World, object_id: i32) {
    let Some(clan_id) = clan_of(world, object_id) else {
        return;
    };
    let Some(leader_id) = world.clans.get(&clan_id).map(|c| c.leader_id) else {
        return;
    };
    if leader_id == object_id || helpers::client_for_player(world, leader_id).is_some() {
        apply_clan_advent(world, object_id);
    }
}

fn member_qualifies_for_clan_skill(
    world: &World,
    clan_id: i32,
    member_oid: i32,
    skill_id: i32,
    level: i32,
) -> bool {
    let Some(req) = world
        .data
        .pledge_skill_trees
        .social_class_of(skill_id, level)
    else {
        return true;
    };
    let pledge_class = super::pledge_class_in(world, clan_id, member_oid);
    i32::from(pledge_class) + 1 >= i32::from(req)
}

/// Clan, residence and siege skills are transient, never written to
/// `character_skills`. A caller that changed something runs
/// [`refresh_clan_passives`] once after its batch.
fn apply_clan_skill_to_member(
    world: &mut World,
    member_oid: i32,
    skill_id: i32,
    level: i32,
) -> bool {
    let existing = world
        .objects
        .get_component::<ClanSkills>(&member_oid)
        .and_then(|c| c.0.get(&skill_id).copied());
    if existing == Some(level) {
        return false;
    }
    let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) else {
        return false;
    };
    c.0.insert(skill_id, level);
    true
}

fn refresh_clan_passives(world: &mut World, oid: i32) {
    let before = crate::game_loop::character::player_info::stat_snapshot(world, oid);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
    crate::game_loop::character::player_info::broadcast_modified_stats(world, oid, before);
}

pub(crate) fn clan_skill_pairs(world: &World, clan_id: i32) -> Vec<(i32, i32)> {
    world
        .clans
        .get(&clan_id)
        .map_or_default(|c| c.skills.iter().map(|(&k, &v)| (k, v)).collect())
}

pub(crate) fn apply_clan_skills_to_member(world: &mut World, clan_id: i32, member_oid: i32) {
    let mut applied = false;
    let mut changed = false;
    for (id, level) in clan_skill_pairs(world, clan_id) {
        // Residence skills come only from owning the residence; stored rows
        // must not apply them here.
        if world.data.pledge_skill_trees.is_residence_skill(id) {
            continue;
        }
        if member_qualifies_for_clan_skill(world, clan_id, member_oid, id, level) {
            changed |= apply_clan_skill_to_member(world, member_oid, id, level);
            applied = true;
        }
    }
    for (id, level) in member_sub_pledge_skills(world, clan_id, member_oid) {
        changed |= apply_clan_skill_to_member(world, member_oid, id, level);
        applied = true;
    }
    let castle_id = world.clans.get(&clan_id).map_or(0, |c| c.castle_id);
    if castle_id > 0 {
        let (any, moved) = record_residential_skills(world, member_oid, castle_id, clan_id);
        applied |= any;
        changed |= moved;
    }
    let fort_id = crate::game_loop::fort::fort_of(world, clan_id);
    if fort_id > 0 {
        let (any, moved) = record_residential_skills(world, member_oid, fort_id, clan_id);
        applied |= any;
        changed |= moved;
    }
    if changed {
        refresh_clan_passives(world, member_oid);
    }
    if applied {
        refresh_skill_list(world, member_oid);
    }
    if let Some(cid) = helpers::client_for_player(world, member_oid) {
        let pkt = pledge_skill_list_of(world, clan_id);
        helpers::send_to_client(world, cid, pkt);
    }
}

fn member_sub_pledge_skills(world: &World, clan_id: i32, member_oid: i32) -> Vec<(i32, i32)> {
    let Some(clan) = world.clans.get(&clan_id) else {
        return Vec::new();
    };
    let pledge_type = world
        .objects
        .get_component::<data::model::Player>(&member_oid)
        .map_or(0, |p| p.pledge_type);
    if pledge_type != 0 && !clan.sub_pledges.contains_key(&pledge_type) {
        return Vec::new();
    }
    clan.sub_pledge_skills
        .get(&pledge_type)
        .map_or_default(|skills| skills.iter().map(|(&id, &lvl)| (id, lvl)).collect())
}

pub(crate) fn pledge_skill_list_of(world: &World, clan_id: i32) -> Vec<u8> {
    let sub_skills: Vec<(i32, i32, i32)> = world.clans.get(&clan_id).map_or_default(|c| {
        c.sub_pledge_skills
            .iter()
            .flat_map(|(&sub, skills)| skills.iter().map(move |(&id, &lvl)| (sub, id, lvl)))
            .collect()
    });
    server_packets::pledge_skill_list(&clan_skill_pairs(world, clan_id), &sub_skills)
}

/// Build Advanced Headquarters (326) is left to the noble tree: removing it
/// with these would lose it for a noble until relog.
const SIEGE_SKILLS: [i32; 3] = [19034, 19035, 247];

pub(crate) fn apply_siege_skills_to_leader(world: &mut World, clan_id: i32, member_oid: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.leader_id != member_oid || clan.level < world.data.siege_settings.siege_clan_min_level {
        return;
    }
    for id in SIEGE_SKILLS {
        apply_clan_skill_to_member(world, member_oid, id, 1);
    }
    refresh_skill_list(world, member_oid);
}

pub(crate) fn remove_siege_skills(world: &mut World, member_oid: i32) {
    let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) else {
        return;
    };
    let mut removed = false;
    for id in SIEGE_SKILLS {
        removed |= c.0.remove(&id).is_some();
    }
    if removed {
        refresh_skill_list(world, member_oid);
    }
}

pub(crate) fn remove_clan_skills_from_member(world: &mut World, member_oid: i32) {
    let ids: Vec<i32> = world
        .objects
        .get_component::<ClanSkills>(&member_oid)
        .map_or_default(|c| c.0.keys().copied().collect());
    if ids.is_empty() {
        return;
    }
    // Cleared before the buffs go: each removal re-reads the passives, which
    // must no longer count these as held.
    if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
        c.0.clear();
    }
    for id in ids {
        crate::game_loop::skills::effects::handle_buff_expire(world, member_oid, id);
    }
    crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, member_oid);
    refresh_skill_list(world, member_oid);
}

pub(crate) fn give_residential_skills(
    world: &mut World,
    member_oid: i32,
    residence_id: i32,
    clan_id: i32,
) {
    let (applied, changed) = record_residential_skills(world, member_oid, residence_id, clan_id);
    if changed {
        refresh_clan_passives(world, member_oid);
    }
    if applied {
        refresh_skill_list(world, member_oid);
    }
}

fn record_residential_skills(
    world: &mut World,
    member_oid: i32,
    residence_id: i32,
    clan_id: i32,
) -> (bool, bool) {
    let skills: Vec<(i32, i32)> = world
        .data
        .pledge_skill_trees
        .available_residential_skills(residence_id)
        .iter()
        .map(|l| (l.skill_id, l.skill_level))
        .collect();
    let mut applied = false;
    let mut changed = false;
    for (id, level) in skills {
        if member_qualifies_for_clan_skill(world, clan_id, member_oid, id, level) {
            changed |= apply_clan_skill_to_member(world, member_oid, id, level);
            applied = true;
        }
    }
    for id in castle_side_skills(world, member_oid, residence_id) {
        changed |= apply_clan_skill_to_member(world, member_oid, id, 1);
        applied = true;
    }
    (applied, changed)
}

const CASTLE_SIDE_SKILLS: [i32; 4] = [32117, 32119, 32120, 32122];

fn castle_side_skills(world: &World, member_oid: i32, residence_id: i32) -> Vec<i32> {
    let [splendor, light, darkness, dark_protection] = CASTLE_SIDE_SKILLS;
    let Some(castle) = world.castle(residence_id) else {
        return Vec::new();
    };
    let Some(p) = world.objects.get_component::<Player>(&member_oid) else {
        return Vec::new();
    };
    let dark = castle.side == data::model::castle::CastleSide::Dark;
    let protection = if dark { dark_protection } else { light };
    if p.clan_leader || p.pledge_type == 100 {
        vec![if dark { darkness } else { splendor }, protection]
    } else {
        vec![protection]
    }
}

pub(crate) fn remove_residential_skills(world: &mut World, member_oid: i32, residence_id: i32) {
    let mut ids: Vec<i32> = world
        .data
        .pledge_skill_trees
        .available_residential_skills(residence_id)
        .iter()
        .map(|l| l.skill_id)
        .collect();
    if world.castle(residence_id).is_some() {
        ids.extend(CASTLE_SIDE_SKILLS);
    }
    let mut removed = false;
    for id in ids {
        let has = world
            .objects
            .get_component::<ClanSkills>(&member_oid)
            .is_some_and(|c| c.0.contains_key(&id));
        if !has {
            continue;
        }
        if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
            c.0.remove(&id);
        }
        crate::game_loop::skills::effects::handle_buff_expire(world, member_oid, id);
        removed = true;
    }
    if removed {
        crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, member_oid);
        refresh_skill_list(world, member_oid);
    }
}

pub(crate) fn set_residential_skills_of_clan(
    world: &mut World,
    clan_id: i32,
    residence_id: i32,
    granted: bool,
) {
    for member in online_members(world, clan_id) {
        if granted {
            give_residential_skills(world, member, residence_id, clan_id);
        } else {
            remove_residential_skills(world, member, residence_id);
        }
    }
}

pub(crate) fn force_new_leader(world: &mut World, clan_id: i32, new_leader: i32) -> bool {
    let Some(old_leader) = world.clans.get(&clan_id).map(|c| c.leader_id) else {
        return false;
    };
    if old_leader == new_leader {
        return false;
    }
    super::dismount_leader_wyvern(world, clan_id);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.leader_id = new_leader;
        c.new_leader_id = 0;
    }
    let _ = world.db.send(DbCommand::UpdateClanLeader {
        clan_id,
        leader_id: new_leader,
    });
    remove_siege_skills(world, old_leader);
    apply_siege_skills_to_leader(world, clan_id, new_leader);
    for (oid, is_leader) in [(old_leader, false), (new_leader, true)] {
        let pledge_class = super::pledge_class_in(world, clan_id, oid);
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.clan_leader = is_leader;
            p.clan_privs = if is_leader {
                data::model::clan::ALL_CLAN_PRIVILEGES
            } else {
                0
            };
            p.pledge_class = pledge_class;
        }
        if world.objects.has_component::<Player>(&oid) {
            crate::game_loop::items::check_item_restriction(world, oid);
            crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, oid);
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
        }
    }
    super::broadcast_clan_status(world, clan_id);
    let name = world
        .clans
        .get(&clan_id)
        .and_then(|c| c.member(new_leader))
        .map_or_else(
            || helpers::player_name_or_empty(world, new_leader),
            |m| m.name.clone(),
        );
    for oid in online_members(world, clan_id) {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1,
            &[SmParam::Text(name.clone())],
        );
    }
    true
}

pub(crate) fn add_clan_skill(world: &mut World, clan_id: i32, skill_id: i32, level: i32) {
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.skills.insert(skill_id, level);
    }
    let name = world
        .data
        .skill_data
        .get(skill_id, level)
        .map_or_default(|s| s.name.clone());
    let _ = world.db.send(DbCommand::SaveClanSkill {
        clan_id,
        skill_id,
        skill_level: level,
        skill_name: name,
    });
    for oid in online_members(world, clan_id) {
        if !member_qualifies_for_clan_skill(world, clan_id, oid, skill_id, level) {
            continue;
        }
        if apply_clan_skill_to_member(world, oid, skill_id, level) {
            refresh_clan_passives(world, oid);
        }
        helpers::send_to_player(
            world,
            oid,
            server_packets::pledge_skill_list_add(skill_id, level),
        );
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::THE_CLAN_SKILL_S1_HAS_BEEN_ADDED,
            &[SmParam::SkillName {
                id: skill_id,
                level: 1,
                sub_level: 0,
            }],
        );
        refresh_skill_list(world, oid);
    }
}

pub(crate) fn remove_clan_skill(world: &mut World, clan_id: i32, skill_id: i32) {
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.skills.remove(&skill_id);
    }
    let _ = world
        .db
        .send(DbCommand::DeleteClanSkill { clan_id, skill_id });
    for oid in online_members(world, clan_id) {
        if world
            .objects
            .get_component::<ClanSkills>(&oid)
            .is_some_and(|c| c.0.contains_key(&skill_id))
        {
            if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&oid) {
                c.0.remove(&skill_id);
            }
            crate::game_loop::skills::effects::handle_buff_expire(world, oid, skill_id);
            crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, oid);
        }
        refresh_skill_list(world, oid);
    }
}

pub(crate) fn give_clan_skills(world: &mut World, clan_id: i32, include_squad: bool) -> usize {
    let clan_level = world.clans.get(&clan_id).map_or(0, |c| c.level);

    // Strips residence skills a clan has stored: they belong to residence
    // ownership only and must not re-apply on relog.
    let residence: Vec<i32> = world.clans.get(&clan_id).map_or_default(|c| {
        c.skills
            .keys()
            .copied()
            .filter(|&id| world.data.pledge_skill_trees.is_residence_skill(id))
            .collect()
    });
    for id in residence {
        if let Some(c) = world.clans.get_mut(&clan_id) {
            c.skills.remove(&id);
        }
        let _ = world.db.send(DbCommand::DeleteClanSkill {
            clan_id,
            skill_id: id,
        });
        for oid in online_members(world, clan_id) {
            if world
                .objects
                .get_component::<ClanSkills>(&oid)
                .is_some_and(|c| c.0.contains_key(&id))
            {
                if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&oid) {
                    c.0.remove(&id);
                }
                crate::game_loop::skills::effects::handle_buff_expire(world, oid, id);
            }
        }
    }

    let current: rustc_hash::FxHashMap<i32, i32> = world
        .clans
        .get(&clan_id)
        .map_or_default(|c| c.skills.clone());
    let to_add =
        world
            .data
            .pledge_skill_trees
            .max_pledge_skills(clan_level, &current, include_squad);
    for &(skill_id, level) in &to_add {
        add_clan_skill(world, clan_id, skill_id, level);
    }
    for oid in online_members(world, clan_id) {
        apply_clan_skills_to_member(world, clan_id, oid);
    }
    let pkt = pledge_skill_list_of(world, clan_id);
    for oid in online_members(world, clan_id) {
        helpers::send_to_player(world, oid, pkt.clone());
    }
    world.clans.get(&clan_id).map_or(0, |c| c.skills.len())
}
