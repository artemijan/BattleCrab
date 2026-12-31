//! Dye skills are transient (`OptionSkills`), never stored, and no `SkillList`
//! is sent for them on a draw or a removal.

use crate::game_loop::character::inventory;
use crate::game_loop::character::inventory::{adena, send_inventory_item_list};
use crate::game_loop::helpers::{is_gm, player_of, send_action_failed, send_to_client as send};
use crate::game_loop::items::item_skills;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::class_names::class_level;
use data::model::components;
use data::model::components::skills::HennaSlots;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::inventory::Inventory;
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self as sp, HENNA_STAT_ORDER, SmParam, StatPreview, sm_ids};

fn empty_slots(world: &World, oid: i32) -> i32 {
    let Some(class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.class_id)
    else {
        return 0;
    };
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .cloned()
        .unwrap_or_default();
    empty_slots_for(class_id, &slots)
}

fn empty_slots_for(class_id: i32, slots: &components::skills::HennaSlots) -> i32 {
    let total = match class_level(class_id) {
        1 => 2,
        n if n > 1 => 3,
        _ => 0,
    };
    (total - slots.worn().to_i32()).max(0)
}

fn slots_of(world: &World, oid: i32) -> [Option<i32>; 4] {
    world.comp_or(oid, Default::default(), |h: &HennaSlots| h.0)
}

fn class_id_of(world: &World, oid: i32) -> i32 {
    world.comp_or(oid, 0, |p: &Player| p.class_id)
}

pub(crate) fn handle_item_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_equip_list(adena(world, oid), &equip_henna_lines(world, oid)),
    );
}

/// The "max" count is 4 while the premium slot holds a dye and 3 otherwise;
/// "used" is that max minus the empty slots.
pub(crate) fn handle_remove_list(world: &mut World, client_id: u32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let slots = slots_of(world, oid);
    let lines: Vec<sp::HennaRemoveLine> = slots
        .iter()
        .filter_map(|d| *d)
        .filter_map(|dye_id| world.data.hennas.get(dye_id))
        .map(|h| (h.dye_id, h.dye_item_id, h.cancel_count, h.cancel_fee))
        .collect();
    let max = if slots[3].is_some() { 4 } else { 3 };
    send(
        world,
        client_id,
        sp::henna_remove_list(
            adena(world, oid),
            max,
            max - empty_slots(world, oid),
            &lines,
        ),
    );
}

fn player_and_henna(
    world: &World,
    client_id: u32,
    symbol_id: i32,
) -> Option<(i32, data::henna_data::Henna)> {
    let oid = player_of(world, client_id)?;
    let henna = world.data.hennas.get(symbol_id).cloned();
    if henna.is_none() {
        send_action_failed(world, client_id);
    }
    Some((oid, henna?))
}

/// The equip column is the current stat plus all worn dyes, not this candidate
/// dye's bonus.
pub(crate) fn handle_item_info(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some((oid, henna)) = player_and_henna(world, client_id, symbol_id) else {
        return;
    };
    let class_id = class_id_of(world, oid);
    let Some(stats) = stat_preview(world, oid, 1) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_item_draw_info(
            &henna,
            henna.is_allowed_class(class_id),
            adena(world, oid),
            &stats,
        ),
    );
}

/// The equip column is the stat minus all worn dyes.
pub(crate) fn handle_item_remove_info(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if symbol_id == 0 {
        return;
    }
    let Some(henna) = world.data.hennas.get(symbol_id).cloned() else {
        send_action_failed(world, client_id);
        return;
    };
    let class_id = class_id_of(world, oid);
    let Some(stats) = stat_preview(world, oid, -1) else {
        return;
    };
    send(
        world,
        client_id,
        sp::henna_item_remove_info(
            henna.dye_id,
            henna.dye_item_id,
            henna.cancel_count,
            henna.cancel_fee,
            henna.is_allowed_class(class_id),
            adena(world, oid),
            &stats,
        ),
    );
}

pub(crate) fn handle_equip(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some((oid, henna)) = player_and_henna(world, client_id, symbol_id) else {
        return;
    };
    let class_id = class_id_of(world, oid);
    if henna.is_premium {
        let premium = &world.cfg.premium;
        let open = (premium.henna_slot_for_all
            || crate::game_loop::admin::premium::has_premium_status(world, oid))
            && premium.henna_slot_enabled
            && class_level(class_id) > 1;
        if !open {
            send_action_failed(world, client_id);
            return;
        }
        if slots_of(world, oid)[3].is_some() {
            send(
                world,
                client_id,
                sp::system_message_with(sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL, &[]),
            );
            send_action_failed(world, client_id);
            return;
        }
    } else if empty_slots(world, oid) == 0 {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::NO_SLOT_EXISTS_TO_DRAW_THE_SYMBOL, &[]),
        );
        send_action_failed(world, client_id);
        return;
    }
    let count = world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |i| i.count_of(henna.dye_item_id));
    let class_allowed = henna.is_allowed_class(class_id);
    let ok = class_allowed
        && count >= henna.wear_count
        && adena(world, oid) >= henna.wear_fee
        && add_henna(world, client_id, oid, &henna);
    if !ok {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::THE_SYMBOL_CANNOT_BE_DRAWN, &[]),
        );
        if !class_allowed && !is_gm(world, oid) {
            crate::game_loop::moderation::punishment::illegal_action(
                world,
                oid,
                &format!("Exploit attempt: player {oid} tryed to add a forbidden henna."),
            );
        }
        send_action_failed(world, client_id);
        return;
    }

    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid) {
        inv.remove_item(henna.dye_item_id, henna.wear_count);
        inv.remove_item(ADENA_ID, henna.wear_fee);
    }
    send_inventory_item_list(world, oid);
    if henna.wear_count > 0 {
        inventory::send_disappeared(world, client_id, henna.dye_item_id, henna.wear_count);
    }
    send(
        world,
        client_id,
        sp::henna_equip_list(adena(world, oid), &equip_henna_lines(world, oid)),
    );
    send(
        world,
        client_id,
        sp::system_message_with(sm_ids::THE_SYMBOL_HAS_BEEN_ADDED, &[]),
    );
}

/// The player must hold the cancel fee even where [`remove_henna`] will not
/// charge it.
pub(crate) fn handle_remove(world: &mut World, client_id: u32, symbol_id: i32) {
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let slots = slots_of(world, oid);
    let Some(idx) = slots.iter().position(|s| *s == Some(symbol_id)) else {
        send_action_failed(world, client_id);
        return;
    };
    let fee = world.data.hennas.get(symbol_id).map_or(0, |h| h.cancel_fee);
    if adena(world, oid) >= fee {
        remove_henna(world, client_id, oid, idx + 1);
    } else {
        send(
            world,
            client_id,
            sp::system_message_with(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA, &[]),
        );
        send_action_failed(world, client_id);
    }
}

/// Unless `EnableAnyHennaAtPremiumSlot`, a premium dye goes only to slot 4 and
/// a regular dye only to slots 1-3.
pub(crate) fn add_henna(
    world: &mut World,
    client_id: u32,
    oid: i32,
    henna: &data::henna_data::Henna,
) -> bool {
    let all_dyes = world.cfg.premium.henna_slot_all_dyes;
    let slots = slots_of(world, oid);
    let mut target = None;
    for i in 1..=4usize {
        if !all_dyes {
            if i == 4 {
                if slots[3].is_some() || !henna.is_premium {
                    return false;
                }
            } else if henna.is_premium {
                continue;
            }
        }
        if slots[i - 1].is_none() {
            target = Some(i);
            break;
        }
    }
    let Some(slot) = target else {
        return false;
    };
    if let Some(h) = world
        .objects
        .get_component_mut::<components::skills::HennaSlots>(&oid)
    {
        h.0[slot - 1] = Some(henna.dye_id);
    }
    if henna.duration > 0 {
        let now = commons::util::now_millis();
        let expiry = now + i64::from(henna.duration) * 60_000;
        if let Some(vars) = world
            .objects
            .get_component_mut::<components::player::PlayerVariables>(&oid)
        {
            vars.set_long(&HennaSlots::duration_var(slot), expiry);
        }
        schedule_expiry(world, oid, slot, henna.dye_id, expiry, now);
    }
    grant_skills(world, oid, henna);
    apply_henna_change(world, client_id, oid);
    true
}

fn schedule_expiry(
    world: &mut World,
    oid: i32,
    slot: usize,
    dye_id: i32,
    expiry_ms: i64,
    now: i64,
) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(expiry_ms - now),
        ScheduledTask::HennaExpire {
            object_id: oid,
            slot,
            dye_id,
            expiry_ms,
        },
    );
}

pub(crate) fn schedule_worn_expiries(world: &mut World, oid: i32, now: i64) {
    for (i, dye_id) in slots_of(world, oid).into_iter().enumerate() {
        let slot = i + 1;
        let Some(dye_id) = dye_id else {
            continue;
        };
        if world
            .data
            .hennas
            .get(dye_id)
            .is_none_or(|h| h.duration <= 0)
        {
            continue;
        }
        let expiry = world
            .objects
            .get_component::<components::player::PlayerVariables>(&oid)
            .map_or(now, |v| v.get_long(&HennaSlots::duration_var(slot), now));
        schedule_expiry(world, oid, slot, dye_id, expiry, now);
    }
}

pub(crate) fn henna_expired(world: &mut World, oid: i32, slot: usize, dye_id: i32, expiry_ms: i64) {
    if !(1..=4).contains(&slot) || slots_of(world, oid)[slot - 1] != Some(dye_id) {
        return;
    }
    let same_draw = world
        .objects
        .get_component::<components::player::PlayerVariables>(&oid)
        .is_some_and(|v| v.get_long(&HennaSlots::duration_var(slot), expiry_ms) == expiry_ms);
    if !same_draw {
        return;
    }
    // The tick may fire slightly ahead of the wall clock, so the duration
    // variable is dropped first: the removal then counts as run out (no fee, no
    // dyes back).
    if let Some(vars) = world
        .objects
        .get_component_mut::<components::player::PlayerVariables>(&oid)
    {
        vars.remove(&HennaSlots::duration_var(slot));
    }
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, oid) {
        remove_henna(world, client_id, oid, slot);
    }
}

pub(crate) fn remove_henna(world: &mut World, client_id: u32, oid: i32, slot: usize) -> bool {
    if !(1..=4).contains(&slot) {
        return false;
    }
    let Some(dye_id) = slots_of(world, oid)[slot - 1] else {
        return false;
    };
    if let Some(h) = world
        .objects
        .get_component_mut::<components::skills::HennaSlots>(&oid)
    {
        h.0[slot - 1] = None;
    }
    apply_henna_change(world, client_id, oid);
    let Some(henna) = world.data.hennas.get(dye_id).cloned() else {
        return true;
    };

    let now = commons::util::now_millis();
    let time_left = world
        .objects
        .get_component::<components::player::PlayerVariables>(&oid)
        .map_or(now, |v| v.get_long(&HennaSlots::duration_var(slot), now))
        - now;
    let mut bag_changed = false;
    if henna.duration < 0 || time_left > 0 {
        let charges = henna.cancel_fee > 0
            && (crate::game_loop::admin::premium::has_premium_status(world, oid) || slot != 4);
        if charges
            && adena(world, oid) >= henna.cancel_fee
            && let Some(inv) = world.objects.get_component_mut::<Inventory>(&oid)
        {
            inv.remove_item(ADENA_ID, henna.cancel_fee);
            bag_changed = true;
        }
        if henna.cancel_count > 0 {
            inventory::add_inventory_item(world, oid, henna.dye_item_id, henna.cancel_count);
            bag_changed = true;
            send(
                world,
                client_id,
                sp::system_message_with(
                    sm_ids::YOU_HAVE_EARNED_S2_S1_S,
                    &[
                        SmParam::ItemName(henna.dye_item_id),
                        SmParam::Long(henna.cancel_count),
                    ],
                ),
            );
        }
    }
    if bag_changed {
        send_inventory_item_list(world, oid);
    }
    send(
        world,
        client_id,
        sp::system_message_with(sm_ids::THE_SYMBOL_HAS_BEEN_DELETED, &[]),
    );
    if henna.duration > 0
        && let Some(vars) = world
            .objects
            .get_component_mut::<components::player::PlayerVariables>(&oid)
    {
        vars.remove(&HennaSlots::duration_var(slot));
    }
    revoke_skills(world, oid, &henna);
    true
}

fn dye_skills(world: &World, henna: &data::henna_data::Henna) -> Vec<(i32, i32)> {
    henna
        .skills
        .iter()
        .copied()
        .filter(|&(id, level)| world.data.skill_data.get(id, level).is_some())
        .collect()
}

fn grant_skills(world: &mut World, oid: i32, henna: &data::henna_data::Henna) {
    let skills = dye_skills(world, henna);
    if skills.is_empty() {
        return;
    }
    if let Some(o) = world
        .objects
        .get_component_mut::<components::skills::OptionSkills>(&oid)
    {
        o.0.extend(skills);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// The pump buff is removed here too: the pump only manages buffs whose skill
/// is still known.
fn revoke_skills(world: &mut World, oid: i32, henna: &data::henna_data::Henna) {
    let ids: Vec<i32> = henna.skills.iter().map(|&(id, _)| id).collect();
    if ids.is_empty() {
        return;
    }
    item_skills::forget_option_skills(world, oid, &ids);
    // Snapshot before the pump buffs go, so that their stats are broadcast as
    // removed.
    let before = crate::game_loop::character::player_info::stat_snapshot(world, oid);
    item_skills::drop_skill_buffs(world, oid, &ids);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives_since(world, oid, before);
}

pub(crate) fn grant_worn_skills(world: &mut World, oid: i32) {
    for dye_id in slots_of(world, oid).into_iter().flatten() {
        if let Some(henna) = world.data.hennas.get(dye_id).cloned() {
            grant_skills(world, oid, &henna);
        }
    }
}

pub(crate) fn swap_worn_skills(world: &mut World, oid: i32, outgoing: &[(i32, i32)]) {
    for &(_, dye_id) in outgoing {
        if let Some(henna) = world.data.hennas.get(dye_id).cloned() {
            revoke_skills(world, oid, &henna);
        }
    }
    grant_worn_skills(world, oid);
}

pub(crate) fn henna_info_packet(
    world: &World,
    class_id: i32,
    slots: &components::skills::HennaSlots,
    variables: &components::player::PlayerVariables,
) -> Vec<u8> {
    let data = &world.data;
    let sums = data.hennas.stat_sums(&slots.0);
    let wire = HENNA_STAT_ORDER.map(|s| sums.get(s).to_i16());
    let allowed = |id: i32| {
        data.hennas
            .get(id)
            .is_some_and(|hn| hn.is_allowed_class(class_id))
    };
    let dyes: Vec<(i32, bool)> = slots.dye_ids().map(|id| (id, allowed(id))).collect();
    let premium = slots.premium().map(|id| {
        let mut time_left = data.hennas.get(id).map_or(-1, |h| h.duration);
        if time_left > 0 {
            let now = commons::util::now_millis();
            time_left = seconds_left(variables.get_long(&HennaSlots::duration_var(4), now), now);
        }
        (id, time_left, allowed(id))
    });
    sp::henna_info(wire, 3 - empty_slots_for(class_id, slots), &dyes, premium)
}

pub(crate) fn seconds_left(expiry_ms: i64, now: i64) -> i32 {
    i32::try_from((expiry_ms - now).max(0) / 1000).unwrap_or(i32::MAX)
}

pub(crate) fn send_henna_info(world: &World, client_id: u32, oid: i32) {
    let class_id = class_id_of(world, oid);
    let slots = world
        .objects
        .get_component::<components::skills::HennaSlots>(&oid)
        .cloned()
        .unwrap_or_default();
    let variables = world.comp_or_default::<components::player::PlayerVariables>(oid);
    let pkt = henna_info_packet(world, class_id, &slots, &variables);
    send(world, client_id, pkt);
}

pub(crate) fn apply_henna_change(world: &mut World, client_id: u32, oid: i32) {
    let (class_id, base_class_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map_or((0, 0), |p| (p.class_id, p.base_class_id));
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    let composed = crate::game_loop::stats::base_stats::compose_base_stats(world, oid);

    if let Some((player, mut base, mods, inventory, mut vitals, mut speeds, mut combat)) =
        world.objects.get_many_mut::<(
            &Player,
            &mut components::stats::BaseStats,
            &components::stats::StatModifiers,
            &Inventory,
            &mut components::stats::Vitals,
            &mut components::stats::Speeds,
            &mut components::stats::CombatStats,
        )>(&oid)
    {
        if let Some(composed) = composed {
            *base = composed;
        }
        player.recalculate_stats(
            &world.data,
            &base,
            mods,
            inventory,
            &mut speeds,
            &mut combat,
        );
        vitals.max_hp = data::model::max_vitals::calc_max_hp(
            &world.data,
            &t,
            &base,
            player.level,
            Some(inventory),
            mods,
        )
        .to_i32();
        vitals.max_mp = data::model::max_vitals::calc_max_mp(
            &world.data,
            &t,
            &base,
            player.level,
            Some(inventory),
            mods,
        )
        .to_i32();
        vitals.cur_hp = vitals.cur_hp.min(f64::from(vitals.max_hp));
        vitals.cur_mp = vitals.cur_mp.min(f64::from(vitals.max_mp));
    }

    send_henna_info(world, client_id, oid);
    super::player_info::broadcast_user_info_of(
        world,
        oid,
        &[
            data::enums::UserInfoType::BaseStats,
            data::enums::UserInfoType::MaxHpCpMp,
            data::enums::UserInfoType::Stats,
            data::enums::UserInfoType::Speed,
        ],
    );
}

fn equip_henna_lines(world: &World, oid: i32) -> Vec<sp::HennaLine> {
    let class_id = class_id_of(world, oid);
    world
        .data
        .hennas
        .list_for_class(class_id)
        .iter()
        .filter(|h| {
            world
                .objects
                .get_component::<Inventory>(&oid)
                .is_some_and(|inv| inv.count_of(h.dye_item_id) > 0)
        })
        .map(|h| {
            (
                h.dye_id,
                h.dye_item_id,
                h.wear_count,
                h.wear_fee,
                true,
                h.duration,
            )
        })
        .collect()
}

pub(crate) fn worn_stat_sums(world: &World, oid: i32) -> data::model::stats::BaseStatValues<i32> {
    let slots = world.comp_opt::<components::skills::HennaSlots>(oid);
    let slots = slots.map_or_default(|h| h.0);
    world.data.hennas.stat_sums(&slots)
}

/// `BaseStats` already includes the worn henna.
fn stat_preview(world: &World, oid: i32, sign: i32) -> Option<StatPreview> {
    let base = world
        .objects
        .get_component::<components::stats::BaseStats>(&oid)
        .copied()?;
    let worn = worn_stat_sums(world, oid);
    Some(HENNA_STAT_ORDER.map(|s| (base.get(s), (base.get(s) + sign * worn.get(s)).to_i16())))
}

pub(crate) fn drop_hennas_the_class_cannot_wear(world: &mut World, oid: i32) -> bool {
    let class_id = class_id_of(world, oid);
    let client_id = crate::game_loop::helpers::client_for_player(world, oid).unwrap_or(0);
    let mut removed = false;
    for slot in 1..=4usize {
        let Some(dye_id) = slots_of(world, oid)[slot - 1] else {
            continue;
        };
        let allowed = world
            .data
            .hennas
            .get(dye_id)
            .is_some_and(|h| h.is_allowed_class(class_id));
        if !allowed {
            removed |= remove_henna(world, client_id, oid, slot);
        }
    }
    removed
}
