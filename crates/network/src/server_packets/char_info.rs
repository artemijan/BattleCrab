use super::opcodes;
use commons::network::{
    Field::{I32, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use data::model::components::stats::{Speeds, Vitals};
use data::model::inventory::PaperdollSlot;

#[must_use]
pub fn ex_new_skill_to_learn_by_level_up() -> Vec<u8> {
    opcodes::EX_NEW_SKILL_TO_LEARN_BY_LEVEL_UP.packet(&[])
}

#[must_use]
pub fn ex_vote_system_info(rec_left: i32, rec_have: i32) -> Vec<u8> {
    opcodes::EX_VOTE_SYSTEM_INFO.ints(&[rec_left, rec_have, 0, 0, 0])
}

#[must_use]
pub fn delete_object(object_id: i32) -> Vec<u8> {
    opcodes::DELETE_OBJECT.packet(&[I32(object_id), U8(0)])
}

const CHAR_INFO_PAPERDOLL_ORDER: [PaperdollSlot; 12] = [
    PaperdollSlot::Under,
    PaperdollSlot::Head,
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::Gloves,
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Feet,
    PaperdollSlot::Cloak,
    PaperdollSlot::RHand,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
];

const CHAR_INFO_PAPERDOLL_ORDER_AUGMENT: [PaperdollSlot; 3] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::RHand,
];

pub const CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID: [PaperdollSlot; 9] = [
    PaperdollSlot::RHand,
    PaperdollSlot::LHand,
    PaperdollSlot::RHand,
    PaperdollSlot::Gloves,
    PaperdollSlot::Chest,
    PaperdollSlot::Legs,
    PaperdollSlot::Feet,
    PaperdollSlot::Hair,
    PaperdollSlot::Hair2,
];

#[derive(Default, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a byte of the packet"
)]
pub struct CharInfoState {
    pub in_combat: bool,
    pub alike_dead: bool,
    pub cursed_weapon_level: u8,
    pub clan_crest_large_id: i32,
    pub clan_reputation: i32,
    pub is_fishing: bool,
    /// The last bob, kept after the session ends; zeros before the first cast
    /// and after a cast that found no water.
    pub fishing_bait: (i32, i32, i32),
    pub armor_min_enchant: u8,
    pub visual_ids: [i32; 9],
    /// Per observer, unlike the rest of this struct: how an invisible player is
    /// described to a GM.
    pub gm_see_invis: bool,
    pub invisible: bool,
}

#[must_use]
pub fn char_info(
    v: &data::model::PlayerView,
    visuals: &[i16],
    cubics: &[i32],
    state: &CharInfoState,
) -> Vec<u8> {
    use data::model::skill::abnormal::STEALTH_CLIENT_ID;

    let data::model::PlayerView {
        p,
        pos,
        vitals,
        pvitals,
        speeds,
        collision,
        combat,
        inventory,
        ..
    } = v;
    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(opcodes::CHAR_INFO);
    w.write_u8(0);
    if let Some(seat) = v.vehicle {
        w.write_i32(seat.seat_x);
        w.write_i32(seat.seat_y);
        w.write_i32(seat.seat_z);
        w.write_i32(seat.boat_object_id);
    } else {
        w.write_i32(pos.x);
        w.write_i32(pos.y);
        w.write_i32(pos.z);
        w.write_i32(0);
    }
    w.write_i32(p.object_id);
    w.write_string(p.shown_name());
    w.write_short(p.race);
    w.write_u8(u8::from(p.is_female));
    w.write_i32(data::model::class_names::root_class(
        p.base_template_class(),
    ));

    for slot in CHAR_INFO_PAPERDOLL_ORDER {
        let item_id = inventory.paperdoll_item_id(slot);
        w.write_i32(item_id);
    }
    for slot in CHAR_INFO_PAPERDOLL_ORDER_AUGMENT {
        let augment = inventory.paperdoll_augmentation(slot);
        w.write_i32(augment.map_or(0, |a| a.0));
        w.write_i32(augment.map_or(0, |a| a.1));
    }
    w.write_u8(state.armor_min_enchant);
    for visual_id in state.visual_ids {
        w.write_i32(visual_id);
    }

    w.write_u8(v.pvp_flag);
    w.write_i32(p.reputation);
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd);
    write_speeds(&mut w, speeds, p.is_flying());
    w.write_f64(speeds.client_move_multiplier());
    w.write_f64(combat.client_atk_speed_multiplier());
    w.write_f64(collision.radius);
    w.write_f64(collision.height);
    let (hair, hair_color, face) = crate::user_info::visual_appearance(v);
    w.write_i32(hair);
    w.write_i32(hair_color);
    w.write_i32(face);
    w.write_string(if state.gm_see_invis {
        "Invisible"
    } else if p.visible_name.is_some() {
        ""
    } else {
        &p.title
    });
    // The visible clan getters blank the whole pledge identity while a cursed
    // weapon is held.
    w.write_i32(p.visible_clan_id());
    w.write_i32(p.visible_clan_crest_id());
    w.write_i32(p.visible_ally_id());
    w.write_i32(p.visible_ally_crest_id());
    w.write_u8(u8::from(!p.sitting));
    w.write_u8(u8::from(speeds.running));
    w.write_u8(u8::from(state.in_combat));
    w.write_u8(u8::from(state.alike_dead));
    w.write_u8(u8::from(state.invisible));
    w.write_u8(p.mount_type); // 1 strider, 2 wyvern, 3 wolf, 0 none.
    w.write_u8(p.store_type);
    w.write_i16(cubics.len().to_i16());
    for id in cubics {
        w.write_short(*id);
    }
    w.write_u8(u8::from(v.in_matching_room));
    // 1 in water, 2 flying by a flying transform; a wyvern rider stays 0.
    w.write_u8(crate::user_info::movement_kind(
        v.in_water,
        p.transform_flying,
    ));
    w.write_short(p.rec_have);
    w.write_i32(if p.mount_npc_id == 0 {
        0
    } else {
        p.mount_npc_id + 1_000_000
    });
    w.write_i32(p.class_id);
    w.write_i32(0);
    w.write_byte(if p.is_mounted() {
        0
    } else {
        inventory.paperdoll_enchant_level(PaperdollSlot::RHand)
    });
    w.write_u8(v.p.team);
    w.write_i32(if p.hides_clan() {
        0
    } else {
        state.clan_crest_large_id
    });
    w.write_u8(u8::from(p.is_noble) + u8::from(p.is_exalted));
    w.write_u8(u8::from(p.hero_aura));
    let (bait_x, bait_y, bait_z) = state.fishing_bait;
    w.write_u8(u8::from(state.is_fishing));
    w.write_i32(bait_x);
    w.write_i32(bait_y);
    w.write_i32(bait_z);
    w.write_i32(p.name_color);
    w.write_i32(pos.heading);
    w.write_u8(p.pledge_class);
    w.write_short(p.pledge_type);
    w.write_i32(p.title_color);
    w.write_u8(state.cursed_weapon_level);
    w.write_i32(if p.visible_name.is_some() {
        0
    } else {
        state.clan_reputation
    });
    w.write_i32(p.transform_display_id);
    w.write_i32(p.agathion_id);
    w.write_u8(0);
    w.write_i32(pvitals.cur_cp.round().to_i32());
    write_vitals(&mut w, vitals);
    w.write_u8(0);
    let stealth = state.gm_see_invis && !visuals.contains(&STEALTH_CLIENT_ID);
    crate::user_info::write_abnormal_visuals(&mut w, visuals, stealth);
    w.write_u8(if p.true_hero { 100 } else { 0 });
    w.write_u8(u8::from(crate::user_info::hair_accessory_enabled(v)));
    w.write_byte(v.ability_points_used());
    w.into_bytes()
}

fn write_vitals(w: &mut PacketWriter, vitals: &Vitals) {
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_hp.round().to_i32());
    w.write_i32(vitals.max_mp);
    w.write_i32(vitals.cur_mp.round().to_i32());
}

/// Speeds are sent divided by the move multiplier, which the client applies
/// again. The fly pair is written twice.
fn write_speeds(w: &mut PacketWriter, speeds: &Speeds, flying: bool) {
    for speed in speeds.client_speed_fields() {
        w.write_i16(speed);
    }
    let [fly_run, fly_walk] = speeds.client_fly_speeds(flying);
    for _ in 0..2 {
        w.write_i16(fly_run);
        w.write_i16(fly_walk);
    }
}

#[must_use]
pub fn fake_player_info(
    v: &data::model::npc::NpcView,
    t: &data::npc_data::NpcTemplate,
    fpc: &data::fake_player_data::FakePlayerInfo,
    clan: Option<&data::model::clan::Clan>,
    collision: (f64, f64),
    visuals: &[i16],
) -> Vec<u8> {
    let data::model::npc::NpcView {
        npc,
        pos,
        vitals,
        speeds,
        in_combat,
        invisible,
        in_water,
        team,
        combat,
        ..
    } = v;
    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(opcodes::CHAR_INFO);
    w.write_u8(0);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(0);
    w.write_i32(npc.object_id);
    w.write_string(&t.name);
    w.write_short(t.race.unwrap_or(0));
    w.write_u8(u8::from(t.is_female));
    w.write_i32(data::model::class_names::root_class(fpc.class_id));
    w.write_i32(0);
    for id in [
        fpc.equip_head,
        fpc.equip_rhand,
        fpc.equip_lhand,
        fpc.equip_gloves,
        fpc.equip_chest,
        fpc.equip_legs,
        fpc.equip_feet,
        fpc.equip_cloak,
        fpc.equip_rhand,
        fpc.equip_hair,
        fpc.equip_hair2,
    ] {
        w.write_i32(id);
    }
    for _ in CHAR_INFO_PAPERDOLL_ORDER_AUGMENT {
        w.write_i32(0);
        w.write_i32(0);
    }
    w.write_byte(fpc.armor_enchant_level);
    for _ in CHAR_INFO_PAPERDOLL_ORDER_VISUAL_ID {
        w.write_i32(0);
    }
    w.write_byte(npc.script_value); // The NPC's script value goes in as the pvp flag.
    w.write_i32(npc.reputation);
    let (p_atk_spd, m_atk_spd) = combat
        .map_or((t.base_p_atk_spd.to_i32(), t.base_m_atk_spd), |c| {
            (c.p_atk_spd, c.m_atk_spd)
        });
    w.write_i32(m_atk_spd);
    w.write_i32(p_atk_spd);
    write_speeds(&mut w, speeds, t.flying || npc.transform_flying);
    w.write_f64(speeds.client_move_multiplier());
    w.write_f64(combat.map_or(
        1.0,
        data::model::components::stats::CombatStats::client_atk_speed_multiplier,
    ));
    w.write_f64(collision.0);
    w.write_f64(collision.1);
    w.write_i32(fpc.hair);
    w.write_i32(fpc.hair_color);
    w.write_i32(fpc.face);
    w.write_string(&t.title);
    let field = |f: fn(&data::model::clan::Clan) -> i32| clan.map_or(0, f);
    w.write_i32(field(|c| c.id));
    w.write_i32(field(|c| c.crest_id));
    w.write_i32(field(|c| c.ally_id));
    w.write_i32(field(|c| c.ally_crest_id));
    w.write_u8(u8::from(!fpc.sitting));
    w.write_u8(u8::from(speeds.running));
    w.write_u8(u8::from(*in_combat));
    w.write_u8(u8::from(vitals.dead));
    w.write_u8(u8::from(*invisible));
    w.write_u8(0);
    w.write_byte(fpc.private_store_type);
    w.write_i16(0);
    w.write_u8(0);
    w.write_u8(u8::from(*in_water));
    w.write_short(fpc.recommends);
    w.write_i32(0);
    w.write_i32(fpc.class_id);
    w.write_i32(0);
    w.write_byte(fpc.weapon_enchant_level);
    w.write_u8(*team);
    w.write_i32(field(|c| c.crest_large_id));
    w.write_byte(fpc.noble_level);
    w.write_u8(u8::from(fpc.hero));
    w.write_u8(u8::from(fpc.fishing));
    w.write_i32(fpc.bait_location.0);
    w.write_i32(fpc.bait_location.1);
    w.write_i32(fpc.bait_location.2);
    w.write_i32(fpc.name_color);
    w.write_i32(pos.heading);
    w.write_byte(fpc.pledge_status);
    w.write_i16(0);
    w.write_i32(fpc.title_color);
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(fpc.agathion_id);
    w.write_u8(0);
    w.write_i32(0);
    write_vitals(&mut w, vitals);
    w.write_u8(0);
    crate::user_info::write_abnormal_visuals(&mut w, visuals, *invisible);
    w.write_u8(0);
    w.write_u8(u8::from(fpc.hair > 0 || fpc.equip_hair2 > 0));
    w.write_u8(0);
    w.into_bytes()
}
