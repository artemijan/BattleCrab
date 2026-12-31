//! Java `EffectList.updateEffectIcons` / `shortBuffStatusUpdate`: the effect
//! icons a creature's own side is shown — its buff bar, the short-buff slot,
//! the party's (or summon owner's) `PartySpelled` and the Olympiad
//! spectators' copy. The target window's row (`ExAbnormalStatusUpdateFromTarget`)
//! goes out through `damage::broadcast_target_buffs`.
//!
//! Java batches the update on a 300 ms task; the port sends it at once, where
//! the change happens.

use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::components::skills::{Buffs, SuppressedBuffs};
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::target::OperateType;
use network::server_packets;

/// `EffectList.updateEffectIcons(false)`.
pub(crate) fn update_effect_icons(world: &World, object_id: i32) {
    update(world, object_id, true);
}

/// `updateEffectIcons(true)` ("party icons only"): everything but the owner's
/// own `AbnormalStatusUpdate`.
pub(crate) fn update_party_icons(world: &World, object_id: i32) {
    update(world, object_id, false);
}

fn update(world: &World, object_id: i32, abnormal_status: bool) {
    let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) else {
        return;
    };
    let now = world.tick;
    if world
        .objects
        .has_component::<data::model::Player>(&object_id)
    {
        // `if (isHealingPotionSkill()) shortBuffStatusUpdate(info)` — the
        // potion takes the short-buff slot instead of a bar icon.
        if let Some(potion) = buffs.0.iter().find(|b| !b.passive && b.is_healing_potion()) {
            helpers::send_to_player(
                world,
                object_id,
                server_packets::short_buff_status_update(
                    potion.skill_id,
                    potion.skill_level,
                    0,
                    potion.remaining_secs(now),
                ),
            );
        }
        if abnormal_status {
            let suppressed = world
                .objects
                .get_component::<SuppressedBuffs>(&object_id)
                .map_or(&[][..], |s| &s.0);
            helpers::send_to_player(
                world,
                object_id,
                network::enter_world::abnormal_status_update(buffs, suppressed, now),
            );
        }
    }
    send_party_spelled(world, object_id, buffs, now);
    crate::game_loop::olympiad::stadium::send_effects_to_observers(world, object_id);
}

/// `EffectList.removeActive`: the healing potion that held the short-buff slot
/// came off, so the slot is cleared (`ShortBuffStatusUpdate.RESET_SHORT_BUFF`).
/// Call before the buff is taken off the list.
pub(crate) fn reset_short_buff_on_removal(world: &World, object_id: i32, skill_id: i32) {
    let held = world
        .objects
        .get_component::<Buffs>(&object_id)
        .is_some_and(|b| {
            b.0.iter()
                .any(|x| x.skill_id == skill_id && !x.passive && x.is_healing_potion())
        });
    if held
        && world
            .objects
            .has_component::<data::model::Player>(&object_id)
    {
        helpers::send_to_player(
            world,
            object_id,
            server_packets::short_buff_status_update(0, 0, 0, 0),
        );
    }
}

/// The `PartySpelled` half: a player in a party, or a summon (to its owner's
/// party, or to the owner alone). Toggles are left out
/// (`ps.filter(_ -> !info.getSkill().isToggle())`).
fn send_party_spelled(world: &World, object_id: i32, buffs: &Buffs, now: u64) {
    let summon_owner = crate::game_loop::servitor::owner_of(world, object_id);
    let player = match summon_owner {
        Some(owner) => owner,
        None if world
            .objects
            .has_component::<data::model::Player>(&object_id) =>
        {
            object_id
        }
        None => return,
    };
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&player)
        .map(|r| r.0)
        .filter(|id| world.parties.contains_key(id));
    if party.is_none() && summon_owner.is_none() {
        return;
    }
    let kind = match summon_owner {
        None => 0,
        Some(_)
            if world
                .objects
                .has_component::<data::model::components::summons::PetOf>(&object_id) =>
        {
            1
        }
        Some(_) => 2,
    };
    let rows: Vec<&ActiveBuff> = buffs
        .0
        .iter()
        .filter(|b| {
            b.on_buff_bar()
                && !world
                    .data
                    .skill_data
                    .get(b.skill_id, b.skill_level)
                    .is_some_and(|s| s.operate_type == OperateType::Toggle)
        })
        .collect();
    let packet = server_packets::party_spelled(kind, object_id, &rows, now);
    match party {
        Some(party_id) => {
            crate::game_loop::party::broadcast_to_party(world, party_id, &packet, None);
        }
        None => helpers::send_to_player(world, player, packet),
    }
}
