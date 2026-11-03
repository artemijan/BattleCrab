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
//! the points. Ported as written:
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

use crate::data::elemental_spirit_data::{FIRE, TALENT_INIT_FEE, available_characteristics_points};
use crate::data::item_data::ADENA_ID;
use crate::db::SpiritRow;
use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::send_user_info;
use crate::game_loop::helpers::{
    class_level, level_of, player_of, send_sm_bare_to_client, send_to_client as send,
    send_to_player,
};
use crate::model::components::player::ElementalSpirits;
use crate::network::server_packets::{self as sp, SpiritView, opcodes, sm_ids};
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
