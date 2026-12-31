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

/// Copies what `copy` takes from the clan onto every online member's `Player`
/// and re-broadcasts their UserInfo/CharInfo, which carry it.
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
        apply_clan_advent_with_leader(world, clan_id, object_id);
    }
}

/// Clan Advent for a member who joins or logs in while the leader is online.
pub(super) fn apply_clan_advent_with_leader(world: &mut World, clan_id: i32, object_id: i32) {
    let leader = world.clans.get(&clan_id).map(|c| c.leader_id);
    if leader.is_some_and(|leader| helpers::client_for_player(world, leader).is_some()) {
        apply_clan_advent(world, object_id);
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
    let pledge_class = super::pledge_class_in(world, clan_id, member_oid);
    pledge_class as i32 + 1 >= req as i32
}

/// Java `Player.addSkill(skill, false)` for a clan, residence or siege skill:
/// record it in [`ClanSkills`] (transient, never written to
/// `character_skills`). Replaces any lower-level instance. Returns whether
/// anything changed; a caller that changed something runs
/// [`refresh_clan_passives`] once its batch is in, which is where a passive's
/// stats are pumped — gated by its `<passiveConditions>` like any passive.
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
    // A level change needs no teardown here: the pump sees the old level's
    // effects under the same id and swaps them (EffectList single slot).
    let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) else {
        return false;
    };
    c.0.insert(skill_id, level);
    true
}

/// `addSkill`'s `recalculateStats`, after clan grants changed: the passive
/// pump re-reads every passive, the clan ones included, against its
/// `<passiveConditions>` (Residence Guard / Dominion 32123/32124 are for the
/// clan leader alone). Ends in `broadcastModifiedStats`: the blocks of the
/// stats the grants moved, nothing when none moved (`Clan.addNewSkill` and
/// `addSkillEffects` send no `broadcastUserInfo` of their own).
fn refresh_clan_passives(world: &mut World, oid: i32) {
    let before = crate::game_loop::character::player_info::stat_snapshot(world, oid);
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
    crate::game_loop::character::player_info::broadcast_modified_stats(world, oid, before);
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
    let mut changed = false;
    for (id, level) in clan_skill_pairs(world, clan_id) {
        // Residence skills (a castle/clan-hall benefit) are never applied through
        // the pledge-grant channel — guards against legacy rows a pre-fix grant
        // persisted, so they don't re-apply on login. Castle ownership grants
        // them through `give_residential_skills` below instead.
        if world.data.pledge_skill_trees.is_residence_skill(id) {
            continue;
        }
        if member_qualifies_for_clan_skill(world, clan_id, member_oid, id, level) {
            changed |= apply_clan_skill_to_member(world, member_oid, id, level);
            applied = true;
        }
    }
    // A main-pledge member (`getPledgeType() == 0`) gets `_subPledgeSkills`,
    // a sub-unit member that unit's skills. Java gates the first through
    // `getSubPledgeSkill`'s social class, which is null for every skill on
    // this dist (no `subPledgeSkillTree`), so both apply as they are.
    for (id, level) in member_sub_pledge_skills(world, clan_id, member_oid) {
        changed |= apply_clan_skill_to_member(world, member_oid, id, level);
        applied = true;
    }
    // Java `Player.enterWorld`: a member of a castle-owning clan gets that
    // castle's residential skills on login.
    let castle_id = world.clans.get(&clan_id).map(|c| c.castle_id).unwrap_or(0);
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
    // One pump for the whole batch.
    if changed {
        refresh_clan_passives(world, member_oid);
    }
    if applied {
        refresh_skill_list(world, member_oid);
    }
    // The clan window's skill tab (Java sends `PledgeSkillList` on enter-world).
    if let Some(cid) = helpers::client_for_player(world, member_oid) {
        let pkt = pledge_skill_list_of(world, clan_id);
        helpers::send_to_client(world, cid, pkt);
    }
}

/// The sub-pledge skills `Clan.addSkillEffects` gives this member: the clan's
/// `_subPledgeSkills` (sub type 0) to a main-pledge member, its sub-unit's
/// own skills to a sub-unit member (none when the unit is gone).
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
        .map(|skills| skills.iter().map(|(&id, &lvl)| (id, lvl)).collect())
        .unwrap_or_default()
}

/// `new PledgeSkillList(clan)`: the main set, then `getAllSubSkills()` —
/// `_subPledgeSkills` as sub type 0, then each sub-unit's skills under its
/// id.
pub(crate) fn pledge_skill_list_of(world: &World, clan_id: i32) -> Vec<u8> {
    let sub_skills: Vec<(i32, i32, i32)> = world
        .clans
        .get(&clan_id)
        .map(|c| {
            c.sub_pledge_skills
                .iter()
                .flat_map(|(&sub, skills)| skills.iter().map(move |(&id, &lvl)| (sub, id, lvl)))
                .collect()
        })
        .unwrap_or_default();
    server_packets::pledge_skill_list(&clan_skill_pairs(world, clan_id), &sub_skills)
}

/// Java `SkillData.getSiegeSkills`: Imprint of Light, Imprint of Darkness and
/// Build Headquarters, all level 1.
///
/// Fixed (F13): Java adds Build Advanced Headquarters (326) too for a noble,
/// and so `removeSiegeSkills` strips it from a noble ex-leader. But 326 is
/// also an `autoGet` skill of the noble tree, which then stays lost until
/// relog. The port leaves 326 to the noble tree.
const SIEGE_SKILLS: [i32; 3] = [
    19034, // Imprint of Light
    19035, // Imprint of Darkness
    247,   // Build Headquarters
];

/// Port of `SiegeManager.addSiegeSkills`, under its callers' gate: the clan
/// leader, once the clan reaches `SiegeManager.getSiegeClanMinLevel()`. Java adds them with `addSkill(sk, false)`
/// (transient), so they go through the [`ClanSkills`] channel. Build
/// Headquarters plants a siege flag (`siege::build_headquarters`) and the
/// Imprints engrave the throne-room artifact (`siege::engrave`).
pub(crate) fn apply_siege_skills_to_leader(world: &mut World, clan_id: i32, member_oid: i32) {
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.leader_id != member_oid || clan.level < world.data.siege_settings.siege_clan_min_level {
        return;
    }
    // All three are active skills, so the passive pump has nothing to re-read.
    for id in SIEGE_SKILLS {
        apply_clan_skill_to_member(world, member_oid, id, 1);
    }
    refresh_skill_list(world, member_oid);
}

/// Port of `SiegeManager.removeSiegeSkills`: an ex-leader or a leader whose
/// clan fell below level 5 loses them.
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
    // Cleared before the buffs go: each removal re-reads the passives, and
    // the pump must no longer count these as held.
    if let Some(c) = world.objects.get_component_mut::<ClanSkills>(&member_oid) {
        c.0.clear();
    }
    for id in ids {
        crate::game_loop::skills::effects::handle_buff_expire(world, member_oid, id);
    }
    // `removeSkill`'s recalculation: a passive naming one of them
    // (`OpCheckSkillList`) is re-read.
    crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, member_oid);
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
    let (applied, changed) = record_residential_skills(world, member_oid, residence_id, clan_id);
    if changed {
        refresh_clan_passives(world, member_oid);
    }
    if applied {
        refresh_skill_list(world, member_oid);
    }
}

/// The recording half of [`give_residential_skills`], without the pump or
/// the skill list, for a caller that batches them. Returns (any skill
/// qualified, any grant changed).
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

/// `CommonSkill.KNIGHT_OF_SPLENDOR`, `PROTECTION_OF_LIGHT`,
/// `KNIGHT_OF_DARKNESS`, `PROTECTION_OF_DARKNESS`.
const CASTLE_SIDE_SKILLS: [i32; 4] = [32117, 32119, 32120, 32122];

/// `Castle.giveResidentialSkills`' own half: the side titles. The leader and
/// an Elite member (`pledgeType` 100) get the knight title and the
/// protection, everyone else the protection; a Dark castle gives the Darkness
/// pair, any other side the Light one. Nothing for a fortress or a hall.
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

/// Java `AbstractResidence.removeResidentialSkills(player)` — strip a residence's
/// skills from a member (unconditionally, unlike the gated grant), reverting each
/// passive buff the member actually holds.
pub(crate) fn remove_residential_skills(world: &mut World, member_oid: i32, residence_id: i32) {
    let mut ids: Vec<i32> = world
        .data
        .pledge_skill_trees
        .available_residential_skills(residence_id)
        .iter()
        .map(|l| l.skill_id)
        .collect();
    // `Castle.removeResidentialSkills`: all four side titles, whatever the side.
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

/// `Castle.setOwner`'s skill half, clan-wide: grant a residence's skills to
/// every **online** member, or, with `granted` off, `Castle.removeOwner`'s:
/// take them away. (Offline members pick them up at login, through
/// `apply_clan_skills_to_member`.)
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

/// Java `Clan.setNewLeader`: swap the leader id, move the full-privilege
/// mask, refresh both players' flags and UserInfo, reset the clan window, tell
/// the clan, and persist. Run by `//clan_changeleader`, the weekly delivery of
/// a nominated successor, and the village master when
/// `AltClanLeaderInstantActivation` is on.
pub(crate) fn force_new_leader(world: &mut World, clan_id: i32, new_leader: i32) -> bool {
    let Some(old_leader) = world.clans.get(&clan_id).map(|c| c.leader_id) else {
        return false;
    };
    if old_leader == new_leader {
        return false;
    }
    // `setNewLeader`: an ex-leader on a wyvern is put on the ground first.
    super::dismount_leader_wyvern(world, clan_id);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.leader_id = new_leader;
        c.new_leader_id = 0;
    }
    let _ = world.db.send(DbCommand::UpdateClanLeader {
        clan_id,
        leader_id: new_leader,
    });
    // `setNewLeader`: at the siege level the siege skills move from the
    // ex-leader to the new one.
    remove_siege_skills(world, old_leader);
    apply_siege_skills_to_leader(world, clan_id, new_leader);
    for (oid, is_leader) in [(old_leader, false), (new_leader, true)] {
        // Java `Clan.setNewLeader` re-derives **both** ranks through
        // `setPledgeClass(calculatePledgeClass(...))` — the handover moves the
        // crown, and with it the pledge class the clan-rank gear is gated on.
        let pledge_class = super::pledge_class_in(world, clan_id, oid);
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.clan_leader = is_leader;
            // `getClanPrivileges().enableAll()` / `disableAll()`.
            p.clan_privs = if is_leader {
                data::model::clan::ALL_CLAN_PRIVILEGES
            } else {
                0
            };
            p.pledge_class = pledge_class;
        }
        if world.objects.has_component::<Player>(&oid) {
            // `setPledgeClass` → `checkItemRestriction()`, which Java also
            // spells out for the ex-leader on the line after the handover.
            crate::game_loop::items::check_item_restriction(world, oid);
            // The handover's recalculations (`removeSiegeSkills` /
            // `addSiegeSkills`, the item checks) re-read the passives: a
            // leader-only one (`OpSocialClass -1`, Residence Guard /
            // Dominion 32123/32124) moves with the crown.
            crate::game_loop::stats::passive_skills::refresh_world_gated_passives(world, oid);
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
        }
    }
    // `broadcastClanStatus()`, then the message with `member.getName()` —
    // the roster's spelling, so an offline nominee (the weekly delivery) is
    // named too.
    super::broadcast_clan_status(world, clan_id);
    let name = world
        .clans
        .get(&clan_id)
        .and_then(|c| c.member(new_leader))
        .map(|m| m.name.clone())
        .unwrap_or_else(|| helpers::player_name_or_empty(world, new_leader));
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

/// Java `Clan.addNewSkill` for one skill: store it on the clan, persist it, and
/// push it to every qualifying online member (buff + skill list +
/// `PledgeSkillListAdd` + "clan skill added" message).
pub(crate) fn add_clan_skill(world: &mut World, clan_id: i32, skill_id: i32, level: i32) {
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.skills.insert(skill_id, level);
    }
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
            // `sm.addSkillName(newSkill.getId())`: the id-only overload.
            &[SmParam::SkillName {
                id: skill_id,
                level: 1,
                sub_level: 0,
            }],
        );
        refresh_skill_list(world, oid);
    }
}

/// Java `Clan.removeSkill(skill)`: drop the skill from the clan and its DB
/// row, take it off every online member who has it, and resend each online
/// member's skill list (Java resends it to all of them, holders or not).
/// Java deletes only the row at the given level; the port keeps one row per
/// skill id, so the id is enough.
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

/// Java `AdminSkill.adminGiveClanSkills`: grant the clan every pledge skill it
/// qualifies for at its level (plus squad skills when `include_squad`), applying
/// each to online members. Returns how many skills were granted; the caller does
/// the target/clan/leader checks and the summary messages.
pub(crate) fn give_clan_skills(world: &mut World, clan_id: i32, include_squad: bool) -> usize {
    let clan_level = world.clans.get(&clan_id).map(|c| c.level).unwrap_or(0);

    // Self-heal: a pre-fix `//give_clan_skills` (which read the wrong
    // `residenceSkill` attribute) may have stored residence skills on the clan.
    // Those belong to castle/clan-hall ownership, never this grant — strip them
    // from the clan, revert them on online members, and delete the DB rows so a
    // relog doesn't re-apply them. Residence ownership grants these through its
    // own channel (`give_residential_skills`), never the pledge tree.
    let residence: Vec<i32> = world
        .clans
        .get(&clan_id)
        .map(|c| {
            c.skills
                .keys()
                .copied()
                .filter(|&id| world.data.pledge_skill_trees.is_residence_skill(id))
                .collect()
        })
        .unwrap_or_default();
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
    // Re-apply every owned clan skill to each online member (idempotent — the
    // `apply_clan_skill_to_member` level check no-ops when already applied). This
    // makes the grant take effect immediately with no relog even when the clan
    // already owned the skills (`to_add` empty), which is how a saturated clan
    // ends up otherwise showing nothing changed.
    for oid in online_members(world, clan_id) {
        apply_clan_skills_to_member(world, clan_id, oid);
    }
    // Java broadcasts the full `PledgeSkillList` to online members afterward.
    let pkt = pledge_skill_list_of(world, clan_id);
    for oid in online_members(world, clan_id) {
        helpers::send_to_player(world, oid, pkt.clone());
    }
    // Report the clan's total (non-residence) skill count now in force, not just
    // the newly-added ones — a re-run on an already-stocked clan then reports the
    // real number it re-applied instead of a confusing "0 skills".
    world
        .clans
        .get(&clan_id)
        .map(|c| c.skills.len())
        .unwrap_or(0)
}
