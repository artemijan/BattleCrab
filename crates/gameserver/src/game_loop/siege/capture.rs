//! The ownership change when a siege is won: `capture` (`Castle.setOwner`
//! and `Siege.midVictory`), the post-siege bookkeeping (blood alliance, hero
//! diary, ticket reset), and the battlefield teleports.

use super::mercenaries;
use super::owner_clan_id_opt;
use super::spawn_castle_doors;
use super::update_player_siege_state_flags;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::siege::SiegeClanType;
use db::DbCommand;
/// Java `Clan.increaseBloodAllianceCount` — the owner held its castle through
/// the siege, so bump (and persist) its blood-alliance count by
/// `SiegeManager.getBloodAllianceReward()` (`Siege.ini BloodAllianceReward`).
pub(super) fn increase_blood_alliance(world: &mut World, clan_id: i32) {
    let reward = world.data.siege_settings.blood_alliance_reward;
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    clan.blood_alliance_count += reward;
    let count = clan.blood_alliance_count;
    let _ = world
        .db
        .send(DbCommand::UpdateClanBloodAlliance { clan_id, count });
}

/// Java `Castle.setTicketBuyCount(0)` — the castle changed hands, so the
/// counter of tickets bought goes back to zero. (The postings themselves were
/// spent by `midVictory`.) A no-op (and no DB write) when the count was
/// already 0.
pub(super) fn reset_castle_ticket_count(world: &mut World, castle_id: i32) {
    let Some(castle) = world.castle_mut(castle_id) else {
        return;
    };
    if castle.ticket_buy_count == 0 {
        return;
    }
    castle.ticket_buy_count = 0;
    let _ = world.db.send(DbCommand::UpdateCastleTicketCount {
        castle_id,
        count: 0,
    });
}

/// `Hero.ACTION_CASTLE_TAKEN`.
const HERO_ACTION_CASTLE_TAKEN: i32 = 3;

/// Java `endSiege`'s `Hero.setCastleTaken` loop: every online **noble** member
/// of the capturing clan gets a `heroes_diary` "castle taken" entry (the
/// hero-eligibility record). A player's object id is their character id, so it
/// keys the diary row directly; the live diary gets the entry too.
pub(super) fn record_castle_taken_for_nobles(world: &mut World, clan_id: i32, castle_id: i32) {
    let nobles: Vec<i32> = crate::game_loop::clans::online_members(world, clan_id)
        .into_iter()
        .filter(|oid| {
            world
                .objects
                .get_component::<Player>(oid)
                .is_some_and(|p| p.is_noble)
        })
        .collect();
    for char_id in nobles {
        crate::game_loop::olympiad::record_hero_diary(
            world,
            char_id,
            HERO_ACTION_CASTLE_TAKEN,
            castle_id,
        );
    }
}

/// Java `Castle.setOwner` (from the throne-room artifact) + `Siege.midVictory`
/// core: an attacker captures the castle mid-siege. Ownership transfers to
/// `new_clan_id`; the old owner/defenders become attackers and the captor
/// becomes the OWNER defender.
///
/// Reached in production: the Holy Artifact (type `Artefact`, e.g. Gludio's
/// 35063) is a permanent castle spawn, and an attacking clan's leader who
/// finishes an Imprint cast on it during an active siege lands in
/// [`super::engrave`] → here.
///
/// Castle crests are modelled end to end even though the display is inert on
/// this dist: `Npc.onSpawn`'s tax-zone `setClanId` lives in
/// `spawn_npc_entity` (gated on `ShowCrestWithoutQuest ||
/// castle.show_npc_crest` — `NPC.ini` ships the former `False`, the DB column
/// defaults `'false'`, and `setShowNpcCrest(true)` appears nowhere in the
/// Java tree, so only an operator flipping one of them shows anything),
/// `NpcInfo` carries the CLAN component (`visibility::npc_clan_block`), and
/// every ownership change resets the castle flag to false exactly like
/// `Castle.setOwner`.
///
/// `Castle.setShowNpcCrest` — flip the flag and persist it when it changes.
pub(crate) fn set_show_npc_crest(world: &mut World, castle_id: i32, show: bool) {
    if let Some(c) = world.castle_mut(castle_id)
        && c.show_npc_crest != show
    {
        c.show_npc_crest = show;
        let _ = world
            .db
            .send(DbCommand::UpdateCastleShowNpcCrest { castle_id, show });
    }
}

pub(crate) fn capture(world: &mut World, castle_id: i32, new_clan_id: i32) {
    if !world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        return;
    }
    set_castle_owner(world, castle_id, new_clan_id);
}

/// Java `Castle.setOwner(clan)` for a clan: the old owner's half (circlets,
/// wyvern, castle flag, residential skills), `updateOwnerInDB` (the castle
/// flag, the pledge window and the victory fanfare), the crest reset, the
/// captor's fortress given up, `Siege.midVictory` while a siege runs, and the
/// residential skills. [`capture`] (the artifact) and `//castlemanage
/// setOwner` both come here.
pub(crate) fn set_castle_owner(world: &mut World, castle_id: i32, new_clan_id: i32) {
    let old_owner = owner_clan_id_opt(world, castle_id).filter(|&old| old != new_clan_id);
    // `Castle.setOwner`, the old owner's half.
    if let Some(old) = old_owner {
        // …and take back this castle's circlet (`RemoveCastleCirclets`, True
        // on this dist). Java runs it once, guarded by `_formerOwner == null`,
        // so a second mid-siege flip does not strip the *new* former owner
        // twice — here `capture` is the only caller, so once per flip.
        super::treasury::remove_circlets_from_clan(world, old, castle_id);
        // "dismount old leader" off a wyvern.
        crate::game_loop::clans::dismount_leader_wyvern(world, old);
        if let Some(c) = world.clans.get_mut(&old) {
            c.castle_id = 0;
        }
        let _ = world.db.send(DbCommand::UpdateClanCastle {
            clan_id: old,
            castle_id: 0,
        });
        // Strip the castle's residential skills from its online members.
        crate::game_loop::clans::strip_residential_skills_from_clan(world, old, castle_id);
    }
    // `updateOwnerInDB(clan)`: the captor holds the castle, and its members
    // hear about it — the refreshed pledge window and the victory fanfare.
    if let Some(c) = world.clans.get_mut(&new_clan_id) {
        c.castle_id = castle_id;
    }
    let _ = world.db.send(DbCommand::UpdateClanCastle {
        clan_id: new_clan_id,
        castle_id,
    });
    crate::game_loop::clans::broadcast_pledge_info(world, new_clan_id);
    crate::game_loop::clans::broadcast_to_clan(
        world,
        new_clan_id,
        &network::server_packets::play_music("Siege_Victory"),
    );
    // `Castle.setOwner` → `setShowNpcCrest(false)`: a change of hands always
    // resets the crest display.
    set_show_npc_crest(world, castle_id, false);
    // A clan holds a castle or a fortress, not both.
    let fort_id = crate::game_loop::fort::fort_of(world, new_clan_id);
    if fort_id != 0 {
        crate::game_loop::fort::remove_owner(world, fort_id);
    }

    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        mid_victory(world, castle_id, new_clan_id);
    }

    // …and grant the captor's members the castle's residential skills.
    crate::game_loop::clans::grant_residential_skills_to_clan(world, new_clan_id, castle_id);
}

/// Java `Castle.removeOwner(clan)` (`//castlemanage takeCastle`): the clan
/// loses its circlets and residential skills, its castle flag and pledge
/// window; the castle goes NEUTRAL, `updateOwnerInDB(null)` resets the manor,
/// and every rented castle function is removed. Unlike `setOwner` there is no
/// crest reset. Java's `midVictory` call here finds no owner: with defenders
/// or several attackers it does nothing, and its lone-attacker branch looks
/// up the attacker entry of clan 0 and dereferences the null (J, fixed: not
/// called).
pub(crate) fn remove_castle_owner(world: &mut World, castle_id: i32, clan_id: i32) {
    super::treasury::remove_circlets_from_clan(world, clan_id, castle_id);
    crate::game_loop::clans::strip_residential_skills_from_clan(world, clan_id, castle_id);
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.castle_id = 0;
    }
    crate::game_loop::clans::broadcast_pledge_info(world, clan_id);
    crate::game_loop::siege::side::set_side(
        world,
        castle_id,
        data::model::castle::CastleSide::Neutral,
    );
    let _ = world.db.send(DbCommand::UpdateClanCastle {
        clan_id,
        castle_id: 0,
    });
    crate::game_loop::manor::reset_manor_data(world, castle_id);
    let functions: Vec<i32> = world
        .castle_functions
        .keys()
        .filter(|(cid, _)| *cid == castle_id)
        .map(|&(_, func_type)| func_type)
        .collect();
    for func_type in functions {
        super::treasury::remove_castle_function(world, castle_id, func_type);
    }
}

/// `Siege.midVictory()` — the castle changed hands with the siege running.
fn mid_victory(world: &mut World, castle_id: i32, new_owner: i32) {
    // `removeSiegeGuards` — the hired rows are spent on any change of hands.
    mercenaries::clear_castle(world, castle_id);

    let Some((no_defenders, attackers)) = world.sieges.get(&castle_id).map(|s| {
        let attackers: Vec<i32> = s
            .clans
            .iter()
            .filter(|c| c.kind == SiegeClanType::Attacker)
            .map(|c| c.clan_id)
            .collect();
        (s.defender_count() == 0, attackers)
    }) else {
        return;
    };
    let ally_of = |world: &World, clan_id: i32| world.clans.get(&clan_id).map_or(0, |c| c.ally_id);
    let ally = ally_of(world, new_owner);
    // No defender side (an NPC castle) and nobody left to fight: the captor
    // was the only attacker, or every attacker is in its alliance. The siege
    // is over.
    let alone = attackers.len() == 1;
    let all_allied = ally != 0 && attackers.iter().all(|&c| ally_of(world, c) == ally);
    if no_defenders && (alone || all_allied) {
        promote_to_owner(world, castle_id, new_owner);
        super::end_siege(world, castle_id);
        return;
    }

    // Reshuffle siege roles: the defenders (old owner included) become
    // attackers, the captor the OWNER, and the attackers allied with the
    // captor join its defence (`getClanAllies(allyId)`). In memory only, as
    // in Java — `clearSiegeClan` drops the whole roster at the end.
    let allies: Vec<i32> = if ally != 0 {
        attackers
            .iter()
            .copied()
            .filter(|&c| c != new_owner && ally_of(world, c) == ally)
            .collect()
    } else {
        Vec::new()
    };
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        for sc in siege.clans.iter_mut() {
            if matches!(sc.kind, SiegeClanType::Owner | SiegeClanType::Defender) {
                sc.kind = SiegeClanType::Attacker;
            }
        }
    }
    promote_to_owner(world, castle_id, new_owner);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        for sc in siege.clans.iter_mut() {
            if allies.contains(&sc.clan_id) {
                sc.kind = SiegeClanType::Defender;
            }
        }
    }

    // `_castle.setFirstMidVictory(true)` — the castle has now been engraved
    // once, which is what finally lets two *attacker* clans fight each other
    // (`isAutoAttackable`'s siege block reads this).
    if let Some(c) = world.castle_mut(castle_id) {
        c.first_mid_victory = true;
    }
    // `teleportPlayer(Attacker, SIEGEFLAG)` — the attackers standing in the
    // zone go to their headquarters (an ex-defender has none, so town), and
    // `teleportPlayer(Spectator, TOWN)` — everyone in the zone who is not a
    // participant goes to town.
    let on_field: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| super::doors::on_battlefield(world, oid, castle_id))
        .filter(|&oid| !super::doors::exempt_from_siege_teleport(world, oid))
        .collect();
    let (participants, spectators): (Vec<i32>, Vec<i32>) = on_field
        .into_iter()
        .partition(|&oid| crate::game_loop::combat::pvp::is_in_siege(world, oid));
    let attackers_in_zone: Vec<i32> = participants
        .into_iter()
        .filter(|&oid| {
            let clan_id = crate::game_loop::clans::clan_of_or_zero(world, oid);
            world
                .sieges
                .get(&castle_id)
                .is_some_and(|s| s.is_attacker(clan_id))
        })
        .collect();
    for oid in attackers_in_zone {
        crate::game_loop::death::teleport_to_siege_flag(world, oid);
    }
    teleport_all_to_town(world, spectators);

    // `removeDefenderFlags()` — run *after* the reshuffle, so it strips the
    // **captor's** own base camp: you do not keep a siege HQ once the castle is
    // yours.
    remove_flags_of_defenders(world, castle_id);

    // `_castle.removeUpgrade()` — the captor does not inherit the old owner's
    // reinforced doors, armed traps or rented functions.
    super::treasury::remove_upgrade(world, castle_id);

    // `_castle.spawnDoor(true)` — respawn the (now the captor's) gates at 50% HP.
    spawn_castle_doors(world, castle_id, true);

    // `removeTowers()`, `unspawnSiegeGuard` (the old garrison and the old
    // owner's mercenaries leave the field for good), then
    // `spawnControlTower()`/`spawnFlameTower()` with `_controlTowerCount = 0`
    // in between — "each new siege midvictory CT are completely respawned".
    super::battlefield::remove_towers(world, castle_id);
    super::battlefield::unspawn_siege_guards(world, castle_id);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.control_tower_count = 0;
    }
    super::battlefield::spawn_towers(world, castle_id);

    // `updatePlayerSiegeStateFlags(false)` — every side just changed, so every
    // member's icon and attackability has to be re-pushed.
    update_player_siege_state_flags(world, castle_id, false);
}

/// `removeAttacker(sc)` + `addDefender(sc, OWNER)` for the new owner.
fn promote_to_owner(world: &mut World, castle_id: i32, clan_id: i32) {
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        match siege.clans.iter_mut().find(|c| c.clan_id == clan_id) {
            Some(sc) => sc.kind = SiegeClanType::Owner,
            None => siege.add_clan(clan_id, SiegeClanType::Owner),
        }
    }
}

/// `removeDefenderFlags()` — drop every HQ flag belonging to a clan currently
/// registered as a defender (owner included), despawning the flag NPC with it.
fn remove_flags_of_defenders(world: &mut World, castle_id: i32) {
    let doomed: Vec<(i32, i32)> = match world.sieges.get(&castle_id) {
        Some(siege) => siege
            .flags
            .iter()
            .filter(|(clan_id, _)| siege.is_defender(*clan_id))
            .copied()
            .collect(),
        None => Vec::new(),
    };
    for (clan_id, flag_oid) in doomed {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, flag_oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege
                .flags
                .retain(|(owner, oid)| !(*owner == clan_id && *oid == flag_oid));
        }
    }
}

/// Send each player home to their own race's town respawn — Java
/// `Siege.teleportPlayer(…, TeleportWhereType.TOWN)`, used both when a side is
/// unregistered mid-siege and when the zone is cleared at the end.
///
/// Anyone who has left the world in the meantime is skipped, and a race with
/// no respawn entry falls back to Human as the port does elsewhere.
///
/// Java's `teleToLocation` ends in `revalidateZone(true)`, so the player
/// leaves the siege zone *as it is now*: walking out of a live one flags them.
pub(super) fn teleport_all_to_town(world: &mut World, targets: Vec<i32>) {
    for oid in targets {
        crate::game_loop::death::teleport_to_town(world, oid, 0);
        crate::game_loop::space::zones::refresh_siege_zone_flag(world, oid);
    }
}
