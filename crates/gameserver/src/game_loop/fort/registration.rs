//! Who attacks (`FortSiege.addAttacker` and its opposites).

use super::{fort_of, npcs, set_siege_date};
use crate::game_loop::character::inventory;
use crate::game_loop::clans;
use crate::game_loop::fort::is_under_siege;
use crate::game_loop::world::World;
use data::model::siege::SiegeClanType;
use db::DbCommand;
use network::server_packets::sm_ids;

/// What the first clan pays.
const REGISTRATION_FEE: i64 = 250_000;

/// `addAttacker`'s answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Registration {
    NoClan,
    NotEnoughAdena,
    /// F260: Java told the 501st clan that it was registered.
    Full,
    Already,
    Done,
}

/// `addAttacker(player, checkConditions)`. The first attacker starts the hour
/// until the siege.
pub(crate) fn register(
    world: &mut World,
    player_oid: i32,
    fort_id: i32,
    check: bool,
) -> Registration {
    let clan_id = clans::clan_of_or_zero(world, player_oid);
    let Some(siege) = world.sieges.get(&fort_id) else {
        return Registration::NoClan;
    };
    if clan_id == 0 {
        return Registration::NoClan;
    }
    let first = !siege.has_attackers();
    if siege.is_attacker(clan_id) {
        return Registration::Already;
    }
    if siege.clans.len() >= world.data.fort_siege.attacker_max_clans {
        return Registration::Full;
    }
    if check {
        if first && inventory::adena(world, player_oid) < REGISTRATION_FEE {
            return Registration::NotEnoughAdena;
        }
        let busy = world.forts.values().any(|f| {
            let siege = world.sieges.get(&f.id);
            siege.is_some_and(|s| s.is_attacker(clan_id))
                || (f.owner_id == clan_id
                    && (siege.is_some_and(|s| s.in_progress) || f.start_task.is_some()))
        });
        if busy {
            return Registration::Already;
        }
    }
    if let Some(siege) = world.sieges.get_mut(&fort_id) {
        siege.add_clan(clan_id, SiegeClanType::Attacker);
    }
    let _ = world
        .db
        .send(DbCommand::SaveFortSiegeClan { fort_id, clan_id });
    if first {
        if check {
            let client = crate::game_loop::helpers::client_for_player(world, player_oid);
            inventory::reduce_adena(world, client.unwrap_or(0), player_oid, REGISTRATION_FEE);
        }
        start_auto_task(world, fort_id);
    }
    Registration::Done
}

/// `startAutoTask(true)`.
fn start_auto_task(world: &mut World, fort_id: i32) {
    if is_under_siege(world, fort_id)
        || world
            .forts
            .get(&fort_id)
            .is_none_or(|f| f.start_task.is_some())
    {
        return;
    }
    set_siege_date(
        world,
        fort_id,
        commons::util::now_millis() + 60 * super::MINUTE_MS,
    );
    let owner = world.forts.get(&fort_id).map_or(0, |f| f.owner_id);
    for member in clans::online_members(world, owner) {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            member,
            sm_ids::A_FORTRESS_IS_UNDER_ATTACK,
        );
    }
    super::start_countdown(world, fort_id, 3600, 0);
}

/// `removeAttacker(clan)`.
pub(crate) fn remove_attacker(world: &mut World, fort_id: i32, clan_id: i32) {
    let Some(siege) = world
        .sieges
        .get_mut(&fort_id)
        .filter(|s| s.is_attacker(clan_id))
    else {
        return;
    };
    let _ = world
        .db
        .send(DbCommand::RemoveFortSiegeClan { fort_id, clan_id });
    if siege.in_progress {
        // F260: their camps stood on without them.
        let camps: Vec<i32> = siege
            .flags
            .iter()
            .filter(|&&(owner, _)| owner == clan_id)
            .map(|&(_, oid)| oid)
            .collect();
        for camp in camps {
            crate::game_loop::npc::death::despawn_npc_by_oid(world, camp);
            if let Some(siege) = world.sieges.get_mut(&fort_id) {
                siege.remove_flag(camp);
            }
        }
        super::leave_side(world, fort_id, clan_id);
    } else {
        siege.remove_clan(clan_id);
    }
    if world
        .sieges
        .get(&fort_id)
        .is_some_and(|s| !s.has_attackers())
    {
        if is_under_siege(world, fort_id) {
            super::end_siege(world, fort_id);
        } else {
            call_off(world, fort_id);
        }
    }
}

/// Nobody attacks any more. F260: the merchant, gone for the last ten minutes,
/// stayed away until the server restarted.
fn call_off(world: &mut World, fort_id: i32) {
    set_siege_date(world, fort_id, 0);
    if let Some(fort) = world.forts.get_mut(&fort_id)
        && fort.start_task.take().is_some()
    {
        npcs::spawn_merchant(world, fort_id);
    }
}

/// `clearSiegeClan`.
pub(crate) fn clear_siege_clans(world: &mut World, fort_id: i32) {
    let Some(siege) = world.sieges.get_mut(&fort_id) else {
        return;
    };
    if siege.in_progress {
        super::end_siege(world, fort_id);
        return;
    }
    for clan in std::mem::take(&mut siege.clans) {
        let _ = world.db.send(DbCommand::RemoveFortSiegeClan {
            fort_id,
            clan_id: clan.clan_id,
        });
    }
    call_off(world, fort_id);
}

/// `ClanTable.destroyClan`'s fortress half: the clan attacks nothing and holds
/// nothing.
pub(crate) fn remove_clan_everywhere(world: &mut World, clan_id: i32) {
    for fort_id in world.forts.keys().copied().collect::<Vec<_>>() {
        remove_attacker(world, fort_id, clan_id);
    }
    let own = fort_of(world, clan_id);
    if own != 0 {
        super::remove_owner(world, own);
    }
}
