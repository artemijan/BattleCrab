use super::effective_siege_millis;
use super::owner_clan_id_opt;
use crate::game_loop::world::World;
use data::model::siege::SiegeClanType;
use db::DbCommand;
const REGISTRATION_CLOSE_BEFORE_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterOutcome {
    Approved,
    AllianceWithOwner,
    DefendingNpcCastle,
    RegistrationOver,
    SiegeInProgress,
    ClanTooLow,
    OwnerAutoRegistered,
    OwnsAnotherCastle,
    AlreadyRegistered,
    AlreadyRegisteredSameDay,
    AttackerSideFull,
    DefenderSideFull,
}

/// A castle with no schedule and no chosen date is GM-driven and never
/// auto-closes.
pub(crate) fn is_registration_over(world: &World, castle_id: i32, now_millis: i64) -> bool {
    let next = effective_siege_millis(world, castle_id, now_millis);
    if next == 0 {
        return false;
    }
    next - now_millis <= REGISTRATION_CLOSE_BEFORE_MS
}

fn registered_same_day(world: &World, this_castle: i32, clan_id: i32) -> bool {
    let Some(this_weekday) = world
        .data
        .siege_schedule
        .get(&this_castle)
        .map(|e| e.weekday)
    else {
        return false;
    };
    world.sieges.iter().any(|(&cid, siege)| {
        cid != this_castle
            && world
                .data
                .siege_schedule
                .get(&cid)
                .is_some_and(|e| e.weekday == this_weekday)
            && siege.clans.iter().any(|c| {
                c.clan_id == clan_id
                    && matches!(
                        c.kind,
                        SiegeClanType::Attacker
                            | SiegeClanType::Defender
                            | SiegeClanType::DefenderPending
                    )
            })
    })
}

pub(crate) fn check_can_register(
    world: &World,
    castle_id: i32,
    clan_id: i32,
    attacker: bool,
    now_millis: i64,
) -> RegisterOutcome {
    let owner = owner_clan_id_opt(world, castle_id);

    if attacker {
        if let Some(owner_id) = owner {
            let owner_ally = world.clans.get(&owner_id).map_or(0, |c| c.ally_id);
            let my_ally = world.clans.get(&clan_id).map_or(0, |c| c.ally_id);
            if owner_ally != 0 && my_ally == owner_ally {
                return RegisterOutcome::AllianceWithOwner;
            }
        }
    } else if owner.is_none() {
        return RegisterOutcome::DefendingNpcCastle;
    }

    if is_registration_over(world, castle_id, now_millis) {
        return RegisterOutcome::RegistrationOver;
    }
    if world.sieges.get(&castle_id).is_some_and(|s| s.in_progress) {
        return RegisterOutcome::SiegeInProgress;
    }
    if world
        .clans
        .get(&clan_id)
        .is_none_or(|c| c.level < world.data.siege_settings.siege_clan_min_level)
    {
        return RegisterOutcome::ClanTooLow;
    }
    if owner == Some(clan_id) {
        return RegisterOutcome::OwnerAutoRegistered;
    }
    if world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0) {
        return RegisterOutcome::OwnsAnotherCastle;
    }
    if world
        .sieges
        .get(&castle_id)
        .is_some_and(|s| s.is_registered(clan_id))
    {
        return RegisterOutcome::AlreadyRegistered;
    }
    if registered_same_day(world, castle_id, clan_id) {
        return RegisterOutcome::AlreadyRegisteredSameDay;
    }

    let (attackers, defenders) = side_counts(world, castle_id);
    if attacker {
        if attackers >= world.data.siege_settings.attacker_max_clans {
            return RegisterOutcome::AttackerSideFull;
        }
    } else if defenders >= world.data.siege_settings.defender_max_clans {
        return RegisterOutcome::DefenderSideFull;
    }

    RegisterOutcome::Approved
}

/// The defender count includes the owner and pending defenders.
pub(crate) fn side_counts(world: &World, castle_id: i32) -> (usize, usize) {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return (0, 0);
    };
    let pending = siege
        .clans
        .iter()
        .filter(|c| c.kind == SiegeClanType::DefenderPending)
        .count();
    (siege.attacker_count(), siege.defender_count() + pending)
}

/// No check is made here.
pub(crate) fn add_clan(world: &mut World, castle_id: i32, clan_id: i32, attacker: bool) {
    let kind = if attacker {
        SiegeClanType::Attacker
    } else {
        SiegeClanType::DefenderPending
    };
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.add_clan(clan_id, kind);
    }
    let _ = world.db.send(DbCommand::SaveSiegeClan {
        castle_id,
        clan_id,
        kind: kind.as_db(),
    });
}

pub(crate) fn register(
    world: &mut World,
    castle_id: i32,
    clan_id: i32,
    attacker: bool,
    now_millis: i64,
) -> RegisterOutcome {
    let outcome = check_can_register(world, castle_id, clan_id, attacker, now_millis);
    if outcome != RegisterOutcome::Approved {
        return outcome;
    }
    add_clan(world, castle_id, clan_id, attacker);
    RegisterOutcome::Approved
}

pub(crate) fn approve_defender(world: &mut World, castle_id: i32, clan_id: i32) -> bool {
    let promoted = world.sieges.get_mut(&castle_id).is_some_and(|siege| {
        siege
            .clans
            .iter_mut()
            .find(|c| c.clan_id == clan_id && c.kind == SiegeClanType::DefenderPending)
            .map(|c| c.kind = SiegeClanType::Defender)
            .is_some()
    });
    if promoted {
        let _ = world.db.send(DbCommand::SaveSiegeClan {
            castle_id,
            clan_id,
            kind: SiegeClanType::Defender.as_db(),
        });
        super::load_siege_clan(world, castle_id);
    }
    promoted
}

pub(crate) fn remove_registration(world: &mut World, castle_id: i32, clan_id: i32) -> bool {
    if clan_id <= 0 {
        return false;
    }
    let removed = world
        .sieges
        .get_mut(&castle_id)
        .is_some_and(|s| s.remove_clan(clan_id));
    let _ = world
        .db
        .send(DbCommand::RemoveSiegeClan { castle_id, clan_id });
    super::load_siege_clan(world, castle_id);
    removed
}
