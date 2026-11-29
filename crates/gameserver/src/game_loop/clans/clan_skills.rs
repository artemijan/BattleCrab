use super::CLAN_ADVENT_SKILL_ID;
use super::CLAN_ADVENT_SKILL_LEVEL;
use crate::db::DbCommand;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers;
use crate::game_loop::skills::skill_by_id;
use crate::model::Player;
use crate::model::components::skills::ClanSkills;
use crate::model::skill::active_buff::ActiveBuff;
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// The clan's member object-ids that are currently online (leader included).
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

/// Java `ClanMaster`'s `CommonSkill.CLAN_ADVENT.getSkill().applyEffects(p, p)`:
/// self-cast Clan Advent onto one online member. Skipped when already present —
/// the buff is permanent and `irreplaceableBuff` (a single abnormal slot), so a
/// re-trigger must not stack a second copy (Java's `EffectList` replaces in
/// place; skipping the identical permanent buff is equivalent).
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

/// Java `getEffectList().stopSkillEffects(REMOVED, CommonSkill.CLAN_ADVENT)`:
/// strip Clan Advent from one player (no-op if absent). Reuses the buff-expiry
/// path, which drops the buff, reverts its stat contribution, and rebroadcasts
/// UserInfo + the abnormal-status row.
pub(crate) fn remove_clan_advent(world: &mut World, object_id: i32) {
    crate::game_loop::skills::effects::handle_buff_expire(world, object_id, CLAN_ADVENT_SKILL_ID);
}

/// Java `ClanMaster.onPlayerLogin`: the leader's login lights the Clan Advent
/// aura on every online member; a plain member's login lights it on themselves
/// only if the leader is already online.
///
/// All four of `ClanMaster`'s listeners are ported. The other three:
/// `ON_PLAYER_CLAN_JOIN` and `ON_PLAYER_CLAN_LEFT` in
/// [`membership`](membership), and `ON_PLAYER_PROFESSION_CHANGE`
/// through [`reapply_clan_advent_on_profession_change`].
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
        let leader_online = world
            .clans
            .get(&clan_id)
            .map(|c| c.leader_id)
            .is_some_and(|lid| helpers::client_for_player(world, lid).is_some());
        if leader_online {
            apply_clan_advent(world, object_id);
        }
    }
}

/// Java `ClanMaster.onProfessionChange` (`ON_PLAYER_PROFESSION_CHANGE`).
///
/// Gate is Java's: `isClanLeader() || clan.getLeader().isOnline()`. Note the
/// leader qualifies with **no** online check of their own — they are plainly
/// online to have changed profession at all. Clanless is a no-op.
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

// --- Clan skills (pledge skill tree): `//give_clan_skills` + login re-apply ---

/// Java `addSkillEffects`'s per-skill gate: a member receives clan skill
/// `(id, level)` when it has no `<socialClass>` requirement, or their pledge
/// class clears it (`pledgeClass + 1 >= socialClass.ordinal()`).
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
    let pledge_class = world
        .clans
        .get(&clan_id)
        .map(|c| c.pledge_class_of(member_oid))
        .unwrap_or(0);
    pledge_class as i32 + 1 >= req as i32
}

/// Fold a clan (passive) skill's stat effects onto a member as a hidden
/// permanent buff — the `passive: true` route [`crate::model::
/// conditioned_passive_buffs`] uses, so it contributes to stats without an
/// abnormal-status icon. Records it in [`ClanSkills`] (transient, never written
/// to `character_skills`). Replaces any lower-level instance; a no-op if already
/// applied at `level`.
fn apply_clan_skill_to_member(world: &mut World, member_oid: i32, skill_id: i32, level: i32) {
    let existing = world
        .objects
        .get_component::<ClanSkills>(&member_oid)
        .and_then(|c| c.0.get(&skill_id).copied());
    if existing == Some(level) {
        return;
    }
    if existing.is_some() {
        // Drop the old level's passive buff before re-adding (EffectList single slot).
        crate::game_loop::skills::effects::handle_buff_expire(world, member_oid, skill_id);
    }
    if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
        c.0.insert(skill_id, level);
    }
    let effects = world
        .data
        .skill_data
        .get(skill_id, level)
        .map(|s| s.stat_modifier_effects())
        .unwrap_or_default();
    if effects.is_empty() {
        return; // known for the skill list, but nothing to fold into stats
    }
    let buff = ActiveBuff::passive_pump(skill_id, level, effects);
    apply_permanent_passive_buff(world, member_oid, buff);
}

/// The buff-application half of `apply_skill_effects` for a permanent passive:
/// fold the effects into the member's stat maps, then rebroadcast UserInfo (no
/// AbnormalStatusUpdate — passive buffs carry no icon).
fn apply_permanent_passive_buff(world: &mut World, oid: i32, buff: ActiveBuff) {
    crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| ctx.apply(buff));
    // Clan skills like Clan Health / Clan Mind carry MaxHp/MaxMp modifiers that
    // `recalculate_stats` doesn't consume — fold them into the vitals too.
    crate::game_loop::skills::effects::recompute_max_vitals(world, oid);
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
}

/// The clan's full skill set as an `(id, level)` list (for `PledgeSkillList`).
pub(crate) fn clan_skill_pairs(world: &World, clan_id: i32) -> Vec<(i32, i32)> {
    world
        .clans
        .get(&clan_id)
        .map(|c| c.skills.iter().map(|(&k, &v)| (k, v)).collect())
        .unwrap_or_default()
}

/// Java `Clan.addSkillEffects(player)`: (re-)apply every qualifying clan skill to
/// one member, then resend their `SkillList` + the clan window's
/// `PledgeSkillList`. Called on member login (`on_enter_world`).
pub(crate) fn apply_clan_skills_to_member(world: &mut World, clan_id: i32, member_oid: i32) {
    let mut applied = false;
    for (id, level) in clan_skill_pairs(world, clan_id) {
        // Residence skills (a castle/clan-hall benefit) are never applied through
        // the pledge-grant channel — guards against legacy rows a pre-fix grant
        // persisted, so they don't re-apply on login. Castle ownership grants
        // them through `give_residential_skills` below instead.
        if world.data.pledge_skill_trees.is_residence_skill(id) {
            continue;
        }
        if member_qualifies_for_clan_skill(world, clan_id, member_oid, id, level) {
            apply_clan_skill_to_member(world, member_oid, id, level);
            applied = true;
        }
    }
    // The squad skills: pledge type 0 gets the main clan's set through the
    // squad tree's social-class gate, a unit member its unit's set ungated.
    let pledge_type = world
        .clans
        .get(&clan_id)
        .and_then(|c| c.members.iter().find(|m| m.char_id == member_oid))
        .map_or(0, |m| m.pledge_type);
    let pledge_class = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.pledge_class_of(member_oid));
    let squad: Vec<(i32, i32)> = world
        .clans
        .get(&clan_id)
        .and_then(|c| {
            if pledge_type == 0 {
                Some(&c.sub_pledge_skills)
            } else {
                c.sub_pledges.get(&pledge_type).map(|u| &u.skills)
            }
        })
        .map(|m| m.iter().map(|(&k, &v)| (k, v)).collect())
        .unwrap_or_default();
    for (id, level) in squad {
        let gated = pledge_type == 0
            && world
                .data
                .pledge_skill_trees
                .sub_pledge_social_class_of(id, level)
                .is_some_and(|req| (pledge_class as i32 + 1) < req as i32);
        if !gated {
            apply_clan_skill_to_member(world, member_oid, id, level);
            applied = true;
        }
    }
    // Java `addSkillEffects`: `if (_reputationScore < 0) skillsStatus(player,
    // true)`. Kept from Java: a unit member whose unit is gone returns before
    // this check, so their clan skills stay usable.
    let unit_missing = pledge_type != 0
        && world
            .clans
            .get(&clan_id)
            .is_some_and(|c| !c.sub_pledges.contains_key(&pledge_type));
    if !unit_missing
        && world
            .clans
            .get(&clan_id)
            .is_some_and(|c| c.reputation_score < 0)
    {
        skills_status(world, clan_id, member_oid, true);
    }
    // Java `Player.enterWorld`: a member of a castle-owning clan gets that
    // castle's residential skills on login.
    let castle_id = world.clans.get(&clan_id).map(|c| c.castle_id).unwrap_or(0);
    if castle_id > 0 {
        give_residential_skills(world, member_oid, castle_id, clan_id);
    }
    // …and a fortress-owning clan's, that fortress's.
    let fort_id = crate::game_loop::siege::orc_fortress::fort_id_of_clan(world, clan_id);
    if fort_id > 0 {
        give_residential_skills(world, member_oid, fort_id, clan_id);
    }
    if applied {
        refresh_skill_list(world, member_oid);
    }
    // The clan window's skill tab (Java sends `PledgeSkillList` on enter-world).
    if let Some(cid) = helpers::client_for_player(world, member_oid) {
        let pkt = pledge_skill_list_packet(world, clan_id);
        helpers::send_to_client(world, cid, pkt);
    }
}

/// Java `Clan.skillsStatus(player, disable)`: lock (`disableSkill(skill, -1)`)
/// or unlock (`enableSkill(skill, false)`) every clan skill on `member_oid`,
/// plus the squad skills of their pledge type: the main clan's set for type 0,
/// their unit's otherwise. The lock blocks casting only; passives keep their
/// stats, as in Java.
pub(crate) fn skills_status(world: &mut World, clan_id: i32, member_oid: i32, disable: bool) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let pledge_type = clan
        .members
        .iter()
        .find(|m| m.char_id == member_oid)
        .map_or(0, |m| m.pledge_type);
    let mut pairs: Vec<(i32, i32)> = clan.skills.iter().map(|(&k, &v)| (k, v)).collect();
    let squad = if pledge_type == 0 {
        Some(&clan.sub_pledge_skills)
    } else {
        clan.sub_pledges.get(&pledge_type).map(|u| &u.skills)
    };
    pairs.extend(squad.into_iter().flatten().map(|(&k, &v)| (k, v)));
    for (id, level) in pairs {
        let Some(skill) = skill_by_id(world, id, level) else {
            continue;
        };
        if disable {
            crate::game_loop::skills::cast::disable_skill(world, member_oid, &skill, -1);
        } else {
            crate::game_loop::skills::cast::enable_skill(world, member_oid, &skill);
        }
    }
}

/// Port of `SiegeManager.addSiegeSkills` — the clan-leader-only skills the
/// client files under the "Clan" skill tab: Imprint of Light/Darkness and Build
/// Headquarters, plus the two Outpost skills once the clan owns a castle. Java
/// adds them with `addSkill(sk, false)` (transient, not persisted); we mirror
/// that through the [`ClanSkills`] channel — they're active skills with no stat
/// effects, so this only registers them for the merged `SkillList`.
///
/// Advanced Headquarters (326) is noble-only and comes from the *noble* skill
/// tree (G17), not from this clan-siege set, so it is still skipped here.
/// The cast behaviour behind them has since landed: Build Headquarters plants
/// a siege flag (`siege::build_headquarters`, reached from the
/// `CreateHeadquarter` effect) and the two Imprints engrave the throne-room
/// artifact to take the castle (`siege::engrave`, reached from `TakeCastle`).
pub(crate) fn apply_siege_skills_to_leader(world: &mut World, clan_id: i32, member_oid: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.leader_id != member_oid || clan.level < world.cfg.siege.siege_clan_min_level {
        return;
    }
    for id in siege_skill_ids(clan.castle_id > 0) {
        apply_clan_skill_to_member(world, member_oid, id, 1);
    }
    refresh_skill_list(world, member_oid);
}

/// The siege skill set [`apply_siege_skills_to_leader`] grants.
fn siege_skill_ids(has_castle: bool) -> Vec<i32> {
    let mut ids = vec![
        19034, // Imprint of Light
        19035, // Imprint of Darkness
        247,   // Build Headquarters
    ];
    if has_castle {
        ids.push(844); // Outpost Construction
        ids.push(845); // Outpost Demolition
    }
    ids
}

/// Java `SiegeManager.removeSiegeSkills(player)`: the same set, taken away.
fn remove_siege_skills(world: &mut World, clan_id: i32, member_oid: i32) {
    let has_castle = world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0);
    let ids = siege_skill_ids(has_castle);
    if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
        for id in &ids {
            c.0.remove(id);
        }
    }
    refresh_skill_list(world, member_oid);
}

/// Java `Clan.removeSkillEffects(player)` — strip every clan skill from a member
/// (clan left / dispersed): revert each passive buff and clear [`ClanSkills`].
pub(crate) fn remove_clan_skills_from_member(world: &mut World, member_oid: i32) {
    let ids: Vec<i32> = world
        .objects
        .get_component::<ClanSkills>(&member_oid)
        .map(|c| c.0.keys().copied().collect())
        .unwrap_or_default();
    if ids.is_empty() {
        return;
    }
    for id in ids {
        crate::game_loop::skills::effects::handle_buff_expire(world, member_oid, id);
    }
    if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
        c.0.clear();
    }
    refresh_skill_list(world, member_oid);
}

// --- Residential (castle/clan-hall) skills: `AbstractResidence.give/
// removeResidentialSkills`, granted through residence ownership rather than the
// `//give_clan_skills` pledge grant. They ride the same transient [`ClanSkills`]
// passive channel (never persisted), keyed by their own skill ids (590+). ---

/// Java `AbstractResidence.giveResidentialSkills(player)` — grant every
/// residential skill of `residence_id` this member's pledge class qualifies for
/// (the `pledgeClass + 1 >= socialClass` gate, shared with clan skills).
pub(crate) fn give_residential_skills(
    world: &mut World,
    member_oid: i32,
    residence_id: i32,
    clan_id: i32,
) {
    let skills: Vec<(i32, i32)> = world
        .data
        .pledge_skill_trees
        .available_residential_skills(residence_id)
        .iter()
        .map(|l| (l.skill_id, l.skill_level))
        .collect();
    let mut applied = false;
    for (id, level) in skills {
        if member_qualifies_for_clan_skill(world, clan_id, member_oid, id, level) {
            apply_clan_skill_to_member(world, member_oid, id, level);
            applied = true;
        }
    }
    if applied {
        refresh_skill_list(world, member_oid);
    }
}

/// Java `AbstractResidence.removeResidentialSkills(player)` — strip a residence's
/// skills from a member (unconditionally, unlike the gated grant), reverting each
/// passive buff the member actually holds.
pub(crate) fn remove_residential_skills(world: &mut World, member_oid: i32, residence_id: i32) {
    let ids: Vec<i32> = world
        .data
        .pledge_skill_trees
        .available_residential_skills(residence_id)
        .iter()
        .map(|l| l.skill_id)
        .collect();
    let mut removed = false;
    for id in ids {
        let has = world
            .objects
            .get_component::<ClanSkills>(&member_oid)
            .is_some_and(|c| c.0.contains_key(&id));
        if !has {
            continue;
        }
        crate::game_loop::skills::effects::handle_buff_expire(world, member_oid, id);
        if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
            c.0.remove(&id);
        }
        removed = true;
    }
    if removed {
        refresh_skill_list(world, member_oid);
    }
}

/// `Castle.setOwner`'s skill half, clan-wide: grant a residence's skills to
/// every **online** member. (Offline members pick them up at login, through
/// `apply_clan_skills_to_member`.)
pub(crate) fn grant_residential_skills_to_clan(world: &mut World, clan_id: i32, residence_id: i32) {
    for member in online_members(world, clan_id) {
        give_residential_skills(world, member, residence_id, clan_id);
    }
}

/// `Castle.removeOwner`'s skill half, clan-wide.
pub(crate) fn strip_residential_skills_from_clan(
    world: &mut World,
    clan_id: i32,
    residence_id: i32,
) {
    for member in online_members(world, clan_id) {
        remove_residential_skills(world, member, residence_id);
    }
}

/// Java `Clan.setNewLeader(member)`: hand the clan to `new_leader`, a member.
/// There is no "already the leader" check — handing the clan to its own
/// leader runs the whole body, privileges and siege skills off and on again.
///
/// - The ex-leader, if online, is dismounted when flying, loses the siege
///   skills (clan level `SiegeClanMinLevel`+) and every privilege; offline,
///   their `clan_privs` column is zeroed.
/// - The leader and the cleared pending nominee are stored.
/// - Both get their pledge class re-derived; the ex-leader's item
///   restrictions are rechecked, and the new leader, if online, gets every
///   privilege and the siege skills, else the column gets the full mask.
/// - Then the clan status goes out, and SM
///   `CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1` to the clan.
///
/// The port's `StorePlayer` does not write `clan_privs`, so an online
/// member's new mask is stored here too, where Java's next store would.
pub(crate) fn set_new_leader(world: &mut World, clan_id: i32, new_leader: i32) {
    let Some(old_leader) = world.clans.get(&clan_id).map(|c| c.leader_id) else {
        return;
    };
    let clan_level = world.clans.get(&clan_id).map_or(0, |c| c.level);
    if world.objects.has_component::<Player>(&old_leader) {
        if world
            .objects
            .get_component::<Player>(&old_leader)
            .is_some_and(Player::is_flying)
        {
            crate::game_loop::admin::mounts::dismount(world, old_leader);
        }
        if clan_level >= world.cfg.siege.siege_clan_min_level {
            remove_siege_skills(world, clan_id, old_leader);
        }
        if let Some(p) = world.objects.get_component_mut::<Player>(&old_leader) {
            p.clan_privs = 0;
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, old_leader);
    }
    let _ = world.db.send(DbCommand::UpdateCharClan {
        char_id: old_leader,
        clan_id,
        clan_privs: 0,
    });
    let had_nominee = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.new_leader_id != 0);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.leader_id = new_leader;
        c.new_leader_id = 0;
    }
    if had_nominee {
        let _ = world.db.send(DbCommand::UpdateClanNewLeader {
            clan_id,
            new_leader_id: 0,
        });
    }
    let _ = world.db.send(DbCommand::UpdateClanLeader {
        clan_id,
        leader_id: new_leader,
    });
    let pledge_class_of = |world: &World, oid: i32| {
        world
            .clans
            .get(&clan_id)
            .map_or(0, |c| c.pledge_class_of(oid))
    };
    if world.objects.has_component::<Player>(&old_leader) {
        let pledge_class = pledge_class_of(world, old_leader);
        if let Some(p) = world.objects.get_component_mut::<Player>(&old_leader) {
            p.clan_leader = false;
            p.pledge_class = pledge_class;
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, old_leader);
        crate::game_loop::items::check_item_restriction(world, old_leader);
    }
    if world.objects.has_component::<Player>(&new_leader) {
        let pledge_class = pledge_class_of(world, new_leader);
        if let Some(p) = world.objects.get_component_mut::<Player>(&new_leader) {
            p.clan_leader = true;
            p.pledge_class = pledge_class;
            p.clan_privs = crate::model::clan::ALL_CLAN_PRIVILEGES;
        }
        if clan_level >= world.cfg.siege.siege_clan_min_level {
            apply_siege_skills_to_leader(world, clan_id, new_leader);
        }
        crate::game_loop::character::player_info::broadcast_user_info(world, new_leader);
    }
    let _ = world.db.send(DbCommand::UpdateCharClan {
        char_id: new_leader,
        clan_id,
        clan_privs: crate::model::clan::ALL_CLAN_PRIVILEGES,
    });
    super::ranks::broadcast_clan_status(world, clan_id);
    let name = world
        .clans
        .get(&clan_id)
        .and_then(|c| c.member(new_leader))
        .map(|m| m.name.clone())
        .unwrap_or_default();
    for oid in online_members(world, clan_id) {
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::CLAN_LEADER_PRIVILEGES_HAVE_BEEN_TRANSFERRED_TO_C1,
            &[SmParam::Text(name.clone())],
        );
    }
}

/// Java `Clan.addNewSkill` for one skill: store it on the clan, persist it, and
/// push it to every qualifying online member (buff + skill list +
/// `PledgeSkillListAdd` + "clan skill added" message).
pub(crate) fn add_clan_skill(world: &mut World, clan_id: i32, skill_id: i32, level: i32) {
    let relevel = world
        .clans
        .get_mut(&clan_id)
        .is_some_and(|c| c.skills.insert(skill_id, level).is_some());
    save_clan_skill(world, clan_id, skill_id, level, -2, relevel);
    for oid in online_members(world, clan_id) {
        if !member_qualifies_for_clan_skill(world, clan_id, oid, skill_id, level) {
            continue;
        }
        apply_clan_skill_to_member(world, oid, skill_id, level);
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
                level,
            }],
        );
        refresh_skill_list(world, oid);
    }
}

/// `addNewSkill`'s store: the row, under `sub_pledge_id`.
fn save_clan_skill(
    world: &World,
    clan_id: i32,
    skill_id: i32,
    level: i32,
    sub_pledge_id: i32,
    relevel: bool,
) {
    let name = world
        .data
        .skill_data
        .get(skill_id, level)
        .map(|s| s.name.clone())
        .unwrap_or_default();
    let _ = world.db.send(DbCommand::SaveClanSkill {
        clan_id,
        skill_id,
        skill_level: level,
        skill_name: name,
        sub_pledge_id,
        relevel,
    });
}

/// Java `Clan.addNewSkill(skill, subType)` for a squad skill: 0 is the main
/// clan's set, else that sub-unit's (a missing unit stops it, as Java logs and
/// returns). Online members of that pledge type get the skill, with no
/// social-class gate, plus `ExSubPledgeSkillAdd`, the "clan skill added"
/// message and their skill list.
pub(crate) fn add_sub_pledge_skill(
    world: &mut World,
    clan_id: i32,
    sub_type: i32,
    skill_id: i32,
    level: i32,
) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let target = if sub_type == 0 {
        &mut clan.sub_pledge_skills
    } else {
        match clan.sub_pledges.get_mut(&sub_type) {
            Some(unit) => &mut unit.skills,
            None => return,
        }
    };
    let relevel = target.insert(skill_id, level).is_some();
    save_clan_skill(world, clan_id, skill_id, level, sub_type, relevel);
    let members: Vec<i32> = world
        .clans
        .get(&clan_id)
        .map(|c| {
            c.members
                .iter()
                .filter(|m| m.pledge_type == sub_type)
                .map(|m| m.char_id)
                .collect()
        })
        .unwrap_or_default();
    for oid in online_members(world, clan_id) {
        if !members.contains(&oid) {
            continue;
        }
        apply_clan_skill_to_member(world, oid, skill_id, level);
        helpers::send_to_player(
            world,
            oid,
            server_packets::ex_sub_pledge_skill_add(sub_type, skill_id, level),
        );
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::THE_CLAN_SKILL_S1_HAS_BEEN_ADDED,
            &[SmParam::SkillName {
                id: skill_id,
                level,
            }],
        );
        refresh_skill_list(world, oid);
    }
}

/// Java `new PledgeSkillList(clan)`: the clan's skills, then every squad
/// skill as `(sub type, id, level)` — the main clan's under 0, then each
/// unit's (`getAllSubSkills`).
pub(crate) fn pledge_skill_list_packet(world: &World, clan_id: i32) -> Vec<u8> {
    let mut sub_skills = Vec::new();
    if let Some(clan) = world.clans.get(&clan_id) {
        sub_skills.extend(clan.sub_pledge_skills.iter().map(|(&id, &lv)| (0, id, lv)));
        for unit in clan.sub_pledges.values() {
            sub_skills.extend(unit.skills.iter().map(|(&id, &lv)| (unit.id, id, lv)));
        }
    }
    server_packets::pledge_skill_list(&clan_skill_pairs(world, clan_id), &sub_skills)
}

/// Java `AdminSkill.adminGiveClanSkills`' grant: every pledge skill the clan
/// can still raise at its level (`getMaxPledgeSkills`, plus the squad tree
/// when `include_squad`), each through `Clan.addNewSkill`, then the full
/// `PledgeSkillList` and a `SkillList` to every online member. Returns how
/// many skills were granted.
pub(crate) fn give_clan_skills(world: &mut World, clan_id: i32, include_squad: bool) -> usize {
    let clan_level = world.clans.get(&clan_id).map(|c| c.level).unwrap_or(0);
    let current: std::collections::HashMap<i32, i32> = world
        .clans
        .get(&clan_id)
        .map(|c| c.skills.clone())
        .unwrap_or_default();
    let to_add =
        world
            .data
            .pledge_skill_trees
            .max_pledge_skills(clan_level, &current, include_squad);
    for &(skill_id, level) in &to_add {
        add_clan_skill(world, clan_id, skill_id, level);
    }
    let pkt = pledge_skill_list_packet(world, clan_id);
    for oid in online_members(world, clan_id) {
        helpers::send_to_player(world, oid, pkt.clone());
        refresh_skill_list(world, oid);
    }
    to_add.len()
}
