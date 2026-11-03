//! The elemental spirits (Essence): Java's `Player._spirits` and
//! `initElementalSpirits`/`changeElementalSpirit`, `ElementalSpirit`, and the
//! `elementalspirits` window packets.
//!
//! A character holds one spirit per element once its spirits are
//! initialised: at enter-world from level 40 past the first class, on
//! reaching the third class, through `ExRequestClassChange` into the third
//! class group, and from Svein (`AttributeMaster`). Until then the stored
//! rows stay dormant, and the save leaves them alone, as Java's null
//! `_spirits` does. One spirit is active at a time; it starts as fire.
//!
//! Each spirit's level and points feed the per-element attack and defence
//! stats (`UserInfo`'s ATT_SPIRITS) and the characteristics window spends
//! the points. Exp comes from kills of elemental npcs, the `AddSpiritExp`
//! items and the absorb window; the extract window trades it back for
//! fragments, and a full level-10 spirit evolves a stage. The active spirit
//! adds its damage to the player's hits, and hitting an elemental monster
//! switches to the element that beats it. Ported as written:
//! - `initElementalSpirits` re-reads the table in Java, which on a character
//!   whose spirits are already live restores the last saved state. The port
//!   keeps the live state, as if a save had run just before.
//! - Java sends the loaded spirits' window update 4 s after a load; the port
//!   sends it at once.
//! - `changeElementalSpirit` sends `ExElementalSpiritAttackType` once per
//!   spirit held.
//! - The characteristics window spends each requested amount against what
//!   is left after the ones before it, and reports success if any landed.

use commons::network::PacketReader;

use crate::data::elemental_spirit_data::{
    EARTH, EXTRACT_FEES, FIRE, FRAGMENT_XP_CONSUME, TALENT_INIT_FEE, WATER, WIND,
    available_characteristics_points, element_name, superior,
};
use crate::data::item_data::ADENA_ID;
use crate::db::SpiritRow;
use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::send_user_info;
use crate::game_loop::helpers::{
    class_level, level_of, player_of, send_sm_bare_to_client, send_sm_to_client, send_sm_to_player,
    send_to_client as send, send_to_player,
};
use crate::model::components::player::ElementalSpirits;
use crate::network::server_packets::{self as sp, SmParam, SpiritView, opcodes, sm_ids};
use crate::world::World;

fn spirits_of(world: &World, oid: i32) -> ElementalSpirits {
    world
        .objects
        .get_component::<ElementalSpirits>(&oid)
        .cloned()
        .unwrap_or_default()
}

fn set_spirits(world: &mut World, oid: i32, spirits: ElementalSpirits) {
    world.objects.add_components(&oid, spirits);
}

/// What the window packets show of a spirit.
pub(crate) fn view(world: &World, s: &SpiritRow) -> SpiritView {
    let template = world.data.elemental_spirits.template_of(s);
    SpiritView {
        spirit_type: s.spirit_type,
        stage: s.stage,
        npc_id: template.map_or(0, |t| t.npc_id),
        experience: s.experience,
        experience_to_next_level: world.data.elemental_spirits.experience_to_next_level(s),
        level: s.level,
        max_level: template.map_or(0, |t| t.max_level()),
        available_points: available_characteristics_points(s),
        attack_points: s.attack_points,
        defense_points: s.defense_points,
        crit_rate_points: s.crit_rate_points,
        crit_damage_points: s.crit_damage_points,
        max_characteristics: template.map_or(0, |t| t.max_characteristics),
    }
}

/// `ElementalSpiritInfo(player, packetType)`.
pub(crate) fn info_packet(world: &World, oid: i32, packet_type: u8) -> Vec<u8> {
    let spirits = spirits_of(world, oid);
    let views: Option<Vec<SpiritView>> = spirits
        .spirits
        .as_ref()
        .map(|all| all.iter().flatten().map(|s| view(world, s)).collect());
    sp::elemental_spirit_info(packet_type, views.as_deref())
}

/// An `UpdateElementalSpiritPacket` under `opcode` for the spirit of
/// `spirit_type`.
pub(crate) fn update_packet(
    world: &World,
    oid: i32,
    opcode: i16,
    spirit_type: i32,
    update: bool,
) -> Vec<u8> {
    let spirits = spirits_of(world, oid);
    let spirit = spirits.get(spirit_type).map(|s| view(world, s));
    sp::update_elemental_spirit(opcode, spirit_type, update, spirit.as_ref())
}

/// `initElementalSpirits`: the stored rows if there are any (the
/// experience capped at the level's), else a fresh stage-1 spirit per
/// element; then fire as the active one if none is.
pub(crate) fn init(world: &mut World, oid: i32) {
    let mut spirits = spirits_of(world, oid);
    let mut loaded = false;
    if spirits.spirits.is_none() && !spirits.stored.is_empty() {
        let mut all = [None; 4];
        for row in &spirits.stored {
            let Some(slot) = usize::try_from(row.spirit_type - 1)
                .ok()
                .and_then(|i| all.get_mut(i))
            else {
                continue;
            };
            let cap = world
                .data
                .elemental_spirits
                .spirit(row.spirit_type, row.stage)
                .map_or(0, |t| t.max_experience_at(row.level));
            *slot = Some(SpiritRow {
                experience: row.experience.min(cap),
                ..*row
            });
            if row.in_use {
                spirits.active = row.spirit_type;
            }
        }
        spirits.spirits = Some(all);
        loaded = true;
    }
    if spirits.spirits.is_none() {
        spirits.spirits = Some([1, 2, 3, 4].map(|t| Some(SpiritRow::new(t))));
    }
    let needs_active = spirits.active == 0;
    set_spirits(world, oid, spirits);
    if loaded {
        send_to_player(world, oid, info_packet(world, oid, 0));
        let active = spirits_of(world, oid).active;
        send_to_player(world, oid, sp::ex_elemental_spirit_attack_type(active));
    }
    if needs_active {
        change(world, oid, FIRE);
    }
}

/// `changeElementalSpirit`: mark the element's spirit in use, the others
/// not, and tell the client.
pub(crate) fn change(world: &mut World, oid: i32, element: i32) {
    let mut spirits = spirits_of(world, oid);
    spirits.active = element;
    let held = match spirits.spirits.as_mut() {
        Some(all) => {
            for s in all.iter_mut().flatten() {
                s.in_use = s.spirit_type == element;
            }
            all.iter().flatten().count()
        }
        None => 0,
    };
    set_spirits(world, oid, spirits);
    for _ in 0..held {
        send_to_player(world, oid, sp::ex_elemental_spirit_attack_type(element));
    }
    send_user_info(world, oid);
}

/// `EnterWorld`: spirits from level 40, past the first class.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    let class_id = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map_or(0, |p| p.class_id);
    if level_of(world, oid).unwrap_or(0) >= 40 && class_level(world, class_id) > 1 {
        init(world, oid);
    }
}

/// `ElementalSpirit.upgrade` on every stage-0 spirit (a seed), as Svein and
/// the third-class change do. Whether any grew.
fn upgrade_seeds(world: &mut World, oid: i32) -> bool {
    let mut spirits = spirits_of(world, oid);
    let mut grew = false;
    for s in spirits.spirits.iter_mut().flatten().flatten() {
        if s.stage == 0 {
            s.stage += 1;
            s.level = 1;
            s.experience = 0;
            grew = true;
        }
    }
    set_spirits(world, oid, spirits);
    grew
}

/// `ExRequestClassChange`'s third-class-group block: init the spirits if
/// none, grow the seeds, and show the window.
pub(crate) fn on_third_class_group(world: &mut World, oid: i32) {
    if spirits_of(world, oid).spirits.is_none() {
        init(world, oid);
    }
    upgrade_seeds(world, oid);
    send_user_info(world, oid);
    send_to_player(world, oid, info_packet(world, oid, 0));
}

/// `AttributeMaster.onEvent("learn")`: Svein's page for the spirits.
pub(crate) fn learn_from_svein(world: &mut World, oid: i32) -> &'static str {
    let class_id = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map_or(0, |p| p.class_id);
    if level_of(world, oid).unwrap_or(0) < 76 || class_level(world, class_id) < 3 {
        return "no-3rdClass.htm";
    }
    if spirits_of(world, oid).spirits.is_none() {
        init(world, oid);
    }
    let all_grown = spirits_of(world, oid)
        .spirits
        .iter()
        .flatten()
        .flatten()
        .all(|s| s.stage > 0);
    if all_grown {
        return "already.htm";
    }
    upgrade_seeds(world, oid);
    send_user_info(world, oid);
    send_to_player(world, oid, info_packet(world, oid, 1));
    let active = spirits_of(world, oid).active;
    send_to_player(world, oid, sp::ex_elemental_spirit_attack_type(active));
    "learn.htm"
}

/// `ExElementalSpiritInfo` (`c type`): the window, with `type` as its
/// packet type.
pub(crate) fn handle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(packet_type) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let pkt = info_packet(world, oid, packet_type);
    send(world, client_id, pkt);
}

/// `ExElementalSpiritSetTalent`: attack, defence, critical rate and
/// critical damage points, each spent if what is left covers it.
pub(crate) fn handle_set_talent(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let mut next = || r.read_u8().map(|b| b as i8 as i32);
    let (Some(spirit_type), Some(_count)) = (next(), next()) else {
        return;
    };
    let mut points = [0; 4];
    for p in &mut points {
        let (Some(_id), Some(amount)) = (next(), next()) else {
            return;
        };
        *p = amount;
    }
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let mut spirits = spirits_of(world, oid);
    let mut result = false;
    if let Some(s) = spirits.get_mut(spirit_type) {
        for (i, &amount) in points.iter().enumerate() {
            if amount > 0 && available_characteristics_points(s) >= amount {
                match i {
                    0 => s.attack_points += amount,
                    1 => s.defense_points += amount,
                    2 => s.crit_rate_points += amount,
                    _ => s.crit_damage_points += amount,
                }
                result = true;
            }
        }
    }
    set_spirits(world, oid, spirits);
    if result {
        send_user_info(world, oid);
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::CHARACTERISTICS_WERE_APPLIED_SUCCESSFULLY,
        );
    }
    let pkt = update_packet(
        world,
        oid,
        opcodes::EX_ELEMENTAL_SPIRIT_SET_TALENT,
        spirit_type,
        result,
    );
    send(world, client_id, pkt);
}

/// `ExElementalInitTalent` (`c type`): 50000 adena puts the spirit's points
/// back, out of battle.
pub(crate) fn handle_init_talent(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(spirit_type) = PacketReader::new(body).read_u8().map(|b| b as i8 as i32) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    if spirits_of(world, oid).get(spirit_type).is_none() {
        send_sm_bare_to_client(world, client_id, sm_ids::NO_SPIRITS_ARE_AVAILABLE);
        return;
    }
    let reply = |world: &mut World, ok: bool| {
        let pkt = update_packet(
            world,
            oid,
            opcodes::EX_ELEMENTAL_SPIRIT_SET_TALENT,
            spirit_type,
            ok,
        );
        send(world, client_id, pkt);
    };
    if crate::game_loop::combat::has_attack_stance(world, oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::UNABLE_TO_RESET_THE_SPIRIT_ATTRIBUTES_WHILE_IN_BATTLE,
        );
        reply(world, false);
        return;
    }
    if !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, TALENT_INIT_FEE, true) {
        reply(world, false);
        return;
    }
    let mut spirits = spirits_of(world, oid);
    if let Some(s) = spirits.get_mut(spirit_type) {
        s.attack_points = 0;
        s.defense_points = 0;
        s.crit_rate_points = 0;
        s.crit_damage_points = 0;
    }
    set_spirits(world, oid, spirits);
    send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::RESET_THE_SELECTED_SPIRIT_S_CHARACTERISTICS_SUCCESSFULLY,
    );
    reply(world, true);
}

fn in_store_mode(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .is_some_and(|p| p.store_type != 0)
}

/// `ElementalSpirit.addExperience`: nothing once the last level is full;
/// otherwise the gain, its packet and line, and past the level's cap the
/// level-up (which fills a capped last level to its cap), its line, the
/// window, the attack type and the character info.
pub(crate) fn add_experience(world: &mut World, oid: i32, spirit_type: i32, experience: i32) {
    let mut spirits = spirits_of(world, oid);
    let Some(s) = spirits.get_mut(spirit_type) else {
        return;
    };
    let Some(t) = world.data.elemental_spirits.spirit(s.spirit_type, s.stage) else {
        return;
    };
    let max_level = t.max_level();
    if s.level == max_level && s.experience >= t.max_experience_at(max_level) {
        return;
    }
    s.experience += experience as i64;
    let leveled = s.experience > t.max_experience_at(s.level);
    if leveled {
        loop {
            if s.level < max_level {
                s.level += 1;
            } else {
                s.experience = t.max_experience_at(s.level);
            }
            if s.experience <= t.max_experience_at(s.level) {
                break;
            }
        }
    }
    let (total, level) = (s.experience, s.level);
    set_spirits(world, oid, spirits);
    send_to_player(
        world,
        oid,
        sp::ex_elemental_spirit_get_exp(spirit_type, total),
    );
    send_sm_to_player(
        world,
        oid,
        sm_ids::YOU_HAVE_ACQUIRED_S1_S2_ATTRIBUTE_XP,
        &[
            SmParam::Int(experience),
            SmParam::Text(element_name(spirit_type).into()),
        ],
    );
    if leveled {
        send_sm_to_player(
            world,
            oid,
            sm_ids::S1_ATTRIBUTE_SPIRIT_HAS_REACHED_LV_S2,
            &[
                SmParam::Text(element_name(spirit_type).into()),
                SmParam::Byte(level),
            ],
        );
        send_to_player(world, oid, info_packet(world, oid, 0));
        let active = spirits_of(world, oid).active;
        send_to_player(world, oid, sp::ex_elemental_spirit_attack_type(active));
        send_user_info(world, oid);
    }
}

/// Whether the spirit's last level is full (`getLevel() == getMaxLevel()
/// && getExperience() == getExperienceToNextLevel()`), the absorb refusal.
fn is_full(world: &World, s: &SpiritRow) -> bool {
    let data = &world.data.elemental_spirits;
    let max_level = data.template_of(s).map_or(0, |t| t.max_level());
    s.level == max_level && s.experience == data.experience_to_next_level(s)
}

/// `Attackable.rewardAttributeExp`: in the corpse's instance, a kill of an
/// elemental npc with spirit exp feeds the spirit of the element that beats
/// it, `attributeExp * damage / totalDamage` (whole numbers) times the
/// spirit exp bonus, while any spirit is active.
pub(crate) fn reward_attribute_exp(
    world: &mut World,
    oid: i32,
    npc_oid: i32,
    t: &crate::data::npc_data::NpcTemplate,
    damage: f64,
    total_damage: f64,
) {
    use crate::game_loop::helpers::instance_of;
    if instance_of(world, oid) != instance_of(world, npc_oid) {
        return;
    }
    if t.attribute_exp <= 0 || t.element == 0 || spirits_of(world, oid).active <= 0 {
        return;
    }
    let superior = superior(t.element);
    if spirits_of(world, oid).get(superior).is_none() {
        return;
    }
    let bonus = crate::game_loop::helpers::stat_value(
        world,
        oid,
        crate::model::stats::Stat::ElementalSpiritBonusExp,
        1.0,
    );
    let share = t.attribute_exp.wrapping_mul(damage as i64) / (total_damage as i64).max(1);
    add_experience(world, oid, superior, (share as f64 * bonus) as i32);
}

/// `handlers/items/AddSpiritExp`: each spirit's two exp items give it 9300,
/// out of battle and below the full last level, for one of the item.
pub(crate) fn use_add_spirit_exp(world: &mut World, client_id: u32, oid: i32, item_oid: i32) {
    let Some(item_id) = inventory::item_id_of(world, oid, item_oid) else {
        return;
    };
    let spirit_type = match item_id {
        91999 | 91035 => WATER,
        92000 | 91036 => FIRE,
        92001 | 91037 => WIND,
        92002 | 91038 => EARTH,
        _ => return,
    };
    let Some(s) = spirits_of(world, oid).get(spirit_type).copied() else {
        return;
    };
    if crate::game_loop::combat::has_attack_stance(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::UNABLE_TO_ABSORB_DURING_BATTLE);
        return;
    }
    if is_full(world, &s) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_REACHED_THE_MAXIMUM_LEVEL_AND_CANNOT_ABSORB_ANY_FURTHER,
        );
        return;
    }
    inventory::destroy_item_with_message(world, client_id, oid, item_oid, 1);
    add_experience(world, oid, spirit_type, 9300);
}

/// `ExElementalSpiritAbsorbInfo` (`c unk, c type`): the absorb window.
pub(crate) fn handle_absorb_info(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(_), Some(spirit_type)) = (r.read_u8(), r.read_u8().map(|b| b as i8 as i32)) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let spirit = spirits_of(world, oid).get(spirit_type).copied();
    let pkt = match spirit {
        Some(s) => {
            let items: Vec<(i32, i32, i32)> = world
                .data
                .elemental_spirits
                .template_of(&s)
                .map(|t| t.absorb_items.as_slice())
                .unwrap_or_default()
                .iter()
                .map(|&(id, exp)| (id, inventory::count_of(world, oid, id) as i32, exp))
                .collect();
            sp::elemental_spirit_absorb_info(spirit_type, Some((&view(world, &s), &items)))
        }
        None => sp::elemental_spirit_absorb_info(spirit_type, None),
    };
    send(world, client_id, pkt);
}

/// `ExElementalSpiritAbsorb` (`c type, d 1, d item, d amount`): the item's
/// exp times the amount, for the items, out of a store and of battle, below
/// the full last level.
pub(crate) fn handle_absorb(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(spirit_type), Some(_), Some(item_id), Some(amount)) = (
        r.read_u8().map(|b| b as i8 as i32),
        r.read_i32(),
        r.read_i32(),
        r.read_i32(),
    ) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some(s) = spirits_of(world, oid).get(spirit_type).copied() else {
        send_sm_bare_to_client(world, client_id, sm_ids::NO_SPIRITS_ARE_AVAILABLE);
        return;
    };
    let absorb_exp = world
        .data
        .elemental_spirits
        .template_of(&s)
        .and_then(|t| t.absorb_items.iter().find(|&&(id, _)| id == item_id))
        .map(|&(_, exp)| exp);
    let reply = |world: &mut World, ok: bool| {
        let pkt = update_packet(
            world,
            oid,
            opcodes::EX_ELEMENTAL_SPIRIT_ABSORB,
            spirit_type,
            ok,
        );
        send(world, client_id, pkt);
    };
    let Some(absorb_exp) = absorb_exp else {
        reply(world, false);
        return;
    };
    let refusal = if in_store_mode(world, oid) {
        Some(sm_ids::CANNOT_EVOLVE_ABSORB_EXTRACT_WHILE_USING_THE_PRIVATE_STORE_WORKSHOP)
    } else if crate::game_loop::combat::has_attack_stance(world, oid) {
        Some(sm_ids::UNABLE_TO_ABSORB_DURING_BATTLE)
    } else if is_full(world, &s) {
        Some(sm_ids::YOU_HAVE_REACHED_THE_MAXIMUM_LEVEL_AND_CANNOT_ABSORB_ANY_FURTHER)
    } else if amount < 1
        || !inventory::destroy_item_by_item_id(world, client_id, oid, item_id, amount as i64, true)
    {
        Some(sm_ids::NOT_ENOUGH_INGREDIENTS_TO_ABSORB)
    } else {
        None
    };
    if let Some(id) = refusal {
        send_sm_bare_to_client(world, client_id, id);
        reply(world, false);
        return;
    }
    send_sm_bare_to_client(world, client_id, sm_ids::SUCCESSFUL_ABSORPTION);
    add_experience(world, oid, spirit_type, absorb_exp.wrapping_mul(amount));
    send_user_info(world, oid);
    reply(world, true);
}

/// `ElementalSpirit.getExtractAmount`: the exp in fragments (`Math.round`
/// in float), plus, past level 1, the previous level's cap in fragments,
/// the sum cut to an int.
fn extract_amount(world: &World, s: &SpiritRow) -> i32 {
    let mut amount = ((s.experience as f32 / FRAGMENT_XP_CONSUME) + 0.5).floor() as i32;
    if s.level > 1 {
        let previous = world
            .data
            .elemental_spirits
            .template_of(s)
            .map_or(0, |t| t.max_experience_at(s.level - 1));
        amount = (amount as f32 + previous as f32 / FRAGMENT_XP_CONSUME) as i32;
    }
    amount
}

/// `EXTRACT_FEES[stage - 1]`; `None` for a seed, where Java's index throws.
fn extract_fee(stage: i32) -> Option<i32> {
    usize::try_from(stage - 1)
        .ok()
        .and_then(|i| EXTRACT_FEES.get(i))
        .copied()
}

/// `ExElementalSpiritExtractInfo` (`c type`): the extract window. A seed's
/// window throws in Java's writer and is never sent.
pub(crate) fn handle_extract_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(spirit_type) = PacketReader::new(body).read_u8().map(|b| b as i8 as i32) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let extract = match spirits_of(world, oid).get(spirit_type).copied() {
        Some(s) => {
            let Some(fee) = extract_fee(s.stage) else {
                return;
            };
            let item = world
                .data
                .elemental_spirits
                .template_of(&s)
                .map_or(0, |t| t.extract_item);
            Some((fee, item, extract_amount(world, &s)))
        }
        None => None,
    };
    send(
        world,
        client_id,
        sp::elemental_spirit_extract_info(spirit_type, extract),
    );
}

/// `ExElementalSpiritExtract` (`c type`): from level 2, for the stage's
/// adena fee, the spirit's exp as fragments; the spirit drops a level, to
/// the exp cap of the level below that, and loses its points. In battle it
/// is refused with the evolve line, as in Java.
pub(crate) fn handle_extract(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(spirit_type) = PacketReader::new(body).read_u8().map(|b| b as i8 as i32) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some(s) = spirits_of(world, oid).get(spirit_type).copied() else {
        send_sm_bare_to_client(world, client_id, sm_ids::NO_SPIRITS_ARE_AVAILABLE);
        return;
    };
    let refusal = if s.level < 2 || extract_amount(world, &s) < 1 {
        Some(sm_ids::NOT_ENOUGH_ATTRIBUTE_XP_FOR_EXTRACTION)
    } else if !crate::game_loop::stats::weight::validate_capacity(world, oid, 1) {
        Some(sm_ids::UNABLE_TO_EXTRACT_BECAUSE_INVENTORY_IS_FULL)
    } else if in_store_mode(world, oid) {
        Some(sm_ids::CANNOT_EVOLVE_ABSORB_EXTRACT_WHILE_USING_THE_PRIVATE_STORE_WORKSHOP)
    } else if crate::game_loop::combat::has_attack_stance(world, oid) {
        Some(sm_ids::UNABLE_TO_EVOLVE_DURING_BATTLE)
    } else {
        // From level 2 the spirit is past its seed, so the fee is there.
        let fee = extract_fee(s.stage).unwrap_or(0);
        if inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, fee as i64, true) {
            None
        } else {
            Some(sm_ids::NOT_ENOUGH_MATERIALS_FOR_EXTRACTION)
        }
    };
    if let Some(id) = refusal {
        send_sm_bare_to_client(world, client_id, id);
    } else {
        let amount = extract_amount(world, &s);
        let item = world
            .data
            .elemental_spirits
            .template_of(&s)
            .map_or(0, |t| t.extract_item);
        send_sm_to_client(
            world,
            client_id,
            sm_ids::EXTRACTED_S1_S2_SUCCESSFULLY,
            &[SmParam::ItemName(item), SmParam::Int(amount)],
        );
        let mut spirits = spirits_of(world, oid);
        if let Some(live) = spirits.get_mut(spirit_type) {
            live.level = (live.level - 1).max(1);
            live.experience = world
                .data
                .elemental_spirits
                .spirit(live.spirit_type, live.stage)
                .map_or(0, |t| t.max_experience_at(live.level - 1));
            live.attack_points = 0;
            live.defense_points = 0;
            live.crit_rate_points = 0;
            live.crit_damage_points = 0;
        }
        set_spirits(world, oid, spirits);
        inventory::give_reward(world, client_id, oid, item, amount as i64);
        send_user_info(world, oid);
    }
    let pkt = update_packet(
        world,
        oid,
        opcodes::EX_ELEMENTAL_SPIRIT_EXTRACT,
        spirit_type,
        refusal.is_none(),
    );
    send(world, client_id, pkt);
}

/// `ExElementalSpiritEvolutionInfo` (`c type`): the evolution window.
pub(crate) fn handle_evolution_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(spirit_type) = PacketReader::new(body).read_u8().map(|b| b as i8 as i32) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let spirit = spirits_of(world, oid).get(spirit_type).copied();
    let template = spirit.and_then(|s| world.data.elemental_spirits.template_of(&s));
    let pkt = sp::elemental_spirit_evolution_info(
        spirit_type,
        spirit.map(|s| {
            (
                template.map_or(0, |t| t.npc_id),
                s.stage,
                template.map_or(&[][..], |t| t.items_to_evolve.as_slice()),
            )
        }),
    );
    send(world, client_id, pkt);
}

/// `ElementalSpirit.canEvolve`: below stage 5, at level 10 with its exp
/// full.
fn can_evolve(world: &World, s: &SpiritRow) -> bool {
    s.stage < 5
        && s.level == 10
        && s.experience == world.data.elemental_spirits.experience_to_next_level(s)
}

/// `ExElementalSpiritEvolution` (`c type`): a full level-10 spirit takes the
/// stage's items and grows a stage, back to level 1 with no exp, out of a
/// store and of battle.
pub(crate) fn handle_evolution(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(spirit_type) = PacketReader::new(body).read_u8().map(|b| b as i8 as i32) else {
        return;
    };
    let Some(oid) = player_of(world, client_id) else {
        return;
    };
    let Some(s) = spirits_of(world, oid).get(spirit_type).copied() else {
        send_sm_bare_to_client(world, client_id, sm_ids::NO_SPIRITS_ARE_AVAILABLE);
        return;
    };
    let refusal = if in_store_mode(world, oid) {
        Some(sm_ids::CANNOT_EVOLVE_ABSORB_EXTRACT_WHILE_USING_THE_PRIVATE_STORE_WORKSHOP)
    } else if crate::game_loop::combat::has_attack_stance(world, oid) {
        Some(sm_ids::UNABLE_TO_EVOLVE_DURING_BATTLE)
    } else if !can_evolve(world, &s) {
        Some(sm_ids::THIS_SPIRIT_CANNOT_EVOLVE)
    } else if !consume_evolve_items(world, client_id, oid, &s) {
        Some(sm_ids::NOT_ENOUGH_INGREDIENTS_FOR_EVOLUTION)
    } else {
        None
    };
    if let Some(id) = refusal {
        send_sm_bare_to_client(world, client_id, id);
    } else {
        let mut spirits = spirits_of(world, oid);
        let mut stage = 0;
        if let Some(live) = spirits.get_mut(spirit_type) {
            live.stage += 1;
            live.level = 1;
            live.experience = 0;
            stage = live.stage;
        }
        set_spirits(world, oid, spirits);
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_HAS_EVOLVED_TO_LV_S2,
            &[
                SmParam::Text(element_name(spirit_type).into()),
                SmParam::Int(stage),
            ],
        );
        send_user_info(world, oid);
    }
    let pkt = update_packet(
        world,
        oid,
        opcodes::EX_ELEMENTAL_SPIRIT_EVOLUTION,
        spirit_type,
        refusal.is_none(),
    );
    send(world, client_id, pkt);
}

/// `consumeEvolveItems`: every item held in full, then each destroyed with
/// its line.
fn consume_evolve_items(world: &mut World, client_id: u32, oid: i32, s: &SpiritRow) -> bool {
    let items = world
        .data
        .elemental_spirits
        .template_of(s)
        .map(|t| t.items_to_evolve.clone())
        .unwrap_or_default();
    if items
        .iter()
        .any(|&(id, count)| inventory::count_of(world, oid, id) < count)
    {
        return false;
    }
    for (id, count) in items {
        inventory::destroy_item_by_item_id(world, client_id, oid, id, count, true);
    }
    true
}

/// What `Creature.reduceCurrentHp`'s spirit block adds to a hit: the spirit
/// damage and whether it was a spirit critical.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct SpiritHit {
    pub damage: f64,
    pub crit: bool,
}

/// `Creature.getElementalSpiritType`: an npc's template element; a player,
/// a summon (a `Playable` in Java) and the rest are `NONE`.
fn element_of(world: &World, oid: i32) -> i32 {
    if crate::game_loop::servitor::owner_of(world, oid).is_some() {
        return 0;
    }
    crate::game_loop::npc::npc_template(world, oid).map_or(0, |t| t.element)
}

/// `calcSpiritElementalCrit` then `calcSpiritElementalDamage` over the hit's
/// `amount`: only a player with an active spirit deals it. The attack is the
/// active spirit's, through its stat, less the target's defence of that
/// element (a player's spirit's through its stat; an npc of the element
/// 100, else 0), plus `Rnd.get(-2, 6)`. Against a player the PvP formula,
/// else the PvE one against the target's element.
pub(crate) fn spirit_hit(world: &World, attacker: i32, target: i32, amount: f64) -> SpiritHit {
    use crate::game_loop::helpers::stat_value;
    use crate::model::formulas::elemental_spirit as f;
    use crate::model::stats::Stat;
    if !world
        .objects
        .has_component::<crate::model::Player>(&attacker)
    {
        return SpiritHit::default();
    }
    let spirits = spirits_of(world, attacker);
    let active = spirits.active;
    if active == 0 {
        return SpiritHit::default();
    }
    let data = &world.data.elemental_spirits;
    let spirit = spirits.get(active);
    let crit_rate = stat_value(
        world,
        attacker,
        Stat::ElementalSpiritCriticalRate,
        spirit.map_or(0, |s| data.critical_rate(s)) as f64,
    );
    let crit = f::spirit_crit(crit_rate, world.roll(1000));
    let crit_damage = stat_value(
        world,
        attacker,
        Stat::ElementalSpiritCriticalDamage,
        spirit.map_or(0, |s| data.critical_damage(s)) as f64,
    );
    let power = Stat::spirit_attack(active).map_or(0.0, |stat| {
        stat_value(
            world,
            attacker,
            stat,
            spirit.map_or(0, |s| data.attack(s)) as f64,
        )
    });
    let target_is_player = world.objects.has_component::<crate::model::Player>(&target);
    let defense = if target_is_player {
        let own = spirits_of(world, target)
            .get(active)
            .map_or(0, |s| data.defense(s));
        Stat::spirit_defense(active).map_or(0.0, |stat| stat_value(world, target, stat, own as f64))
    } else if element_of(world, target) == active {
        100.0
    } else {
        0.0
    };
    let attack = power - defense + (world.roll(9) - 2) as f64;
    let damage = if target_is_player {
        let crit_roll = crit.then(|| world.roll(8) + 13);
        f::spirit_pvp_damage(attack, crit_damage, crit_roll, amount)
    } else {
        let crit_roll = crit.then(|| world.roll(41) - 10);
        f::spirit_pve_damage(
            active,
            element_of(world, target),
            attack,
            crit_damage,
            crit_roll,
            amount,
        )
    };
    SpiritHit { damage, crit }
}

/// The tail of `Creature.reduceCurrentHp`: a playable's hit on an elemental
/// monster switches its player's spirits, once they are initialised, to the
/// element that beats the monster's whenever the active one is not the
/// monster's own. Java compares against the monster's element rather than
/// the one it switches to, so with the superior already active every hit
/// switches again (and resends the attack type and `UserInfo`).
pub(crate) fn on_monster_hit(world: &mut World, monster: i32, attacker: i32) {
    if !crate::game_loop::npc::npc_template(world, monster).is_some_and(|t| t.is_monster())
        || !crate::game_loop::helpers::is_playable(world, attacker)
    {
        return;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker);
    let spirits = spirits_of(world, player);
    if spirits.spirits.is_none() {
        return;
    }
    let element = element_of(world, monster);
    if element != 0 && spirits.active != element {
        change(world, player, superior(element));
    }
}
