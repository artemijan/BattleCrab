use commons::network::{Opcode, PacketWriter};
use commons::number::ToNumber;

use crate::masks::{build_mask, contains_mask};
use crate::server_packets::opcodes;
use data::GameData;
use data::enums::UserInfoType;
use data::item_data::kinds::CrystalType;
use data::model::components::stats::CombatStats;
use data::model::inventory::PaperdollSlot;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Element;

pub const OPCODE_USER_INFO: u8 = 0x32;

use data::model::skill::abnormal::STEALTH_CLIENT_ID;

#[must_use]
pub fn ex_user_info_cubic(object_id: i32, cubic_ids: &[i32], agathion_id: i32) -> Vec<u8> {
    let mut w = opcodes::EX_USER_INFO_CUBIC.writer();
    w.write_i32(object_id);
    w.write_i16(cubic_ids.len().to_i16());
    for &id in cubic_ids {
        w.write_short(id);
    }
    w.write_i32(agathion_id);
    w.into_bytes()
}

#[must_use]
pub fn ex_user_info_abnormal_visual_effect(
    object_id: i32,
    invisible: bool,
    transform_id: i32,
    visuals: &[i16],
) -> Vec<u8> {
    let mut w = opcodes::EX_USER_INFO_ABNORMAL_VISUAL_EFFECT.writer();
    w.write_i32(object_id);
    // The transform's own id, not the display id `CharInfo` carries.
    w.write_i32(transform_id);
    let stealth = invisible && !visuals.contains(&STEALTH_CLIENT_ID);
    write_abnormal_visuals(&mut w, visuals, stealth);
    w.into_bytes()
}

pub(crate) fn write_abnormal_visuals(w: &mut PacketWriter, visuals: &[i16], stealth: bool) {
    w.write_i32((visuals.len() + usize::from(stealth)).to_i32());
    for &id in visuals {
        w.write_i16(id);
    }
    if stealth {
        w.write_i16(STEALTH_CLIENT_ID);
    }
}

pub(crate) fn write_combat_stats(w: &mut PacketWriter, combat: &CombatStats) {
    w.write_i32(combat.p_atk.to_i32());
    w.write_i32(combat.p_atk_spd);
    w.write_i32(combat.p_def.to_i32());
    w.write_i32(combat.evasion);
    w.write_i32(combat.accuracy);
    w.write_i32(combat.crit_hit.to_i32());
    w.write_i32(combat.m_atk.to_i32());
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd); // The client reads the physical attack speed twice.
}

/// Shown when the variable is absent.
pub(crate) fn hair_accessory_enabled(v: &data::model::PlayerView) -> bool {
    v.variables.is_none_or(|vars| {
        vars.get_bool(
            data::model::components::player::HAIR_ACCESSORY_ENABLED,
            true,
        )
    })
}

pub(crate) fn visual_appearance(v: &data::model::PlayerView) -> (i32, i32, i32) {
    use data::model::components::player::{VISUAL_FACE_ID, VISUAL_HAIR_COLOR_ID, VISUAL_HAIR_ID};
    let get = |key, own| v.variables.map_or(own, |vars| vars.get_int(key, own));
    (
        get(VISUAL_HAIR_ID, v.p.hair_style),
        get(VISUAL_HAIR_COLOR_ID, v.p.hair_color),
        get(VISUAL_FACE_ID, v.p.face),
    )
}

/// 1 in water, 2 on a flying transform, else 0.
#[must_use]
pub fn movement_kind(in_water: bool, transform_flying: bool) -> u8 {
    if in_water {
        1
    } else if transform_flying {
        2
    } else {
        0
    }
}

fn write_appearance(w: &mut PacketWriter, v: &data::model::PlayerView) {
    w.write_short(UserInfoType::Appearance.block_length());
    let (hair, hair_color, face) = visual_appearance(v);
    w.write_i32(hair);
    w.write_i32(hair_color);
    w.write_i32(face);
    w.write_u8(u8::from(hair_accessory_enabled(v)));
}

#[must_use]
pub fn user_info(
    v: &data::model::PlayerView,
    data: &GameData,
    cfg: &data::config::CharacterConfig,
    relation: i32,
) -> Vec<u8> {
    user_info_of(v, data, cfg, relation, &UserInfoType::VALUES)
}

#[must_use]
pub fn user_info_of(
    v: &data::model::PlayerView,
    data: &GameData,
    cfg: &data::config::CharacterConfig,
    relation: i32,
    types: &[UserInfoType],
) -> Vec<u8> {
    let masks = build_mask::<3>(types.iter().map(data::enums::UserInfoType::mask));
    let has = |t: UserInfoType| contains_mask(&masks, t.mask());
    let data::model::PlayerView {
        skills,
        p,
        pos,
        vitals,
        pvitals,
        base,
        speeds,
        collision,
        combat,
        inventory,
        ..
    } = v;
    let name_units = p.shown_name().encode_utf16().count().to_i32();
    let title: &str = if v.invisible && p.is_gm(data) {
        "[Invisible]"
    } else {
        &p.title
    };
    let title_units = title.encode_utf16().count().to_i32();

    let init_size: i32 = 5 + UserInfoType::VALUES
        .iter()
        .filter(|&&t| has(t))
        .map(|t| {
            t.block_length()
                + match t {
                    UserInfoType::BasicInfo => name_units * 2,
                    UserInfoType::Clan => title_units * 2,
                    _ => 0,
                }
        })
        .sum::<i32>();

    let mut w = PacketWriter::with_capacity(512);
    w.write_u8(OPCODE_USER_INFO);
    w.write_i32(p.object_id);
    w.write_i32(init_size);
    // The mask-bit count is 24, although `UserInfoType` has 23 entries.
    w.write_i16(24);
    w.write_bytes(&masks);

    if has(UserInfoType::Relation) {
        w.write_i32(relation);
    }

    if has(UserInfoType::BasicInfo) {
        w.write_short(UserInfoType::BasicInfo.block_length() + name_units * 2);
        w.write_sized_string(p.shown_name());
        w.write_u8(u8::from(p.is_gm(data)));
        w.write_byte(p.race);
        w.write_u8(u8::from(p.is_female));
        w.write_i32(data::model::class_names::root_class(
            p.base_template_class(),
        ));
        w.write_i32(p.class_id);
        w.write_byte(p.level);
    }

    if has(UserInfoType::BaseStats) {
        w.write_short(UserInfoType::BaseStats.block_length());
        w.write_short(base.str_);
        w.write_short(base.dex);
        w.write_short(base.con);
        w.write_short(base.int_);
        w.write_short(base.wit);
        w.write_short(base.men);
        w.write_short(base.luc);
        w.write_short(base.cha);
    }

    if has(UserInfoType::MaxHpCpMp) {
        w.write_short(UserInfoType::MaxHpCpMp.block_length());
        w.write_i32(vitals.max_hp);
        w.write_i32(vitals.max_mp);
        w.write_i32(pvitals.max_cp);
    }

    if has(UserInfoType::CurrentHpMpCpExpSp) {
        w.write_short(UserInfoType::CurrentHpMpCpExpSp.block_length());
        w.write_i32(vitals.cur_hp.round().to_i32());
        w.write_i32(vitals.cur_mp.round().to_i32());
        w.write_i32(pvitals.cur_cp.round().to_i32());
        w.write_i64(p.sp);
        w.write_i64(p.exp);
        w.write_f64(p.exp_percent(data));
    }

    if has(UserInfoType::EnchantLevel) {
        // Weapon enchant, then the highest minimum-piece enchant among the worn
        // armor sets, which draws the set glow.
        w.write_short(UserInfoType::EnchantLevel.block_length());
        w.write_byte(inventory.paperdoll_enchant_level(PaperdollSlot::RHand));
        w.write_u8(
            data::model::armor_sets::max_set_enchant_for(&data.armor_sets, inventory).to_u8(),
        );
    }

    if has(UserInfoType::Appearance) {
        write_appearance(&mut w, v);
    }

    if has(UserInfoType::Status) {
        w.write_short(UserInfoType::Status.block_length());
        w.write_u8(p.mount_type);
        w.write_u8(p.store_type);
        let can_crystallize = skills.0.iter().any(|(&id, &lvl)| {
            data.skill_data.get(id, lvl).is_some_and(|s| {
                s.effects.iter().any(
                    |e| matches!(e, SkillEffect::Crystallize { grade } if *grade != CrystalType::None),
                )
            })
        });
        w.write_u8(u8::from(can_crystallize));
        w.write_byte(p.ability_points() - v.ability_points_used());
    }

    if has(UserInfoType::Stats) {
        // The leading short is 40 with a weapon and 20 without; fists count as
        // one, so it is always 40.
        w.write_short(UserInfoType::Stats.block_length());
        w.write_i16(40);
        write_combat_stats(&mut w, combat);
        w.write_i32(combat.magic_evasion);
        w.write_i32(combat.m_def.to_i32());
        w.write_i32(combat.magic_accuracy);
        w.write_i32(combat.m_crit_hit.to_i32());
    }

    if has(UserInfoType::Elementals) {
        w.write_short(UserInfoType::Elementals.block_length());
        for element in Element::ALL {
            w.write_short(data::model::attributes::element_value(
                v.mods, element, true, 0.0,
            ));
        }
    }

    if has(UserInfoType::Position) {
        w.write_short(UserInfoType::Position.block_length());
        w.write_i32(pos.x);
        w.write_i32(pos.y);
        w.write_i32(pos.z);
        w.write_i32(v.vehicle.map_or(0, |seat| seat.boat_object_id));
    }

    if has(UserInfoType::Speed) {
        // Speeds are sent divided by the move multiplier; the client multiplies
        // it back.
        w.write_short(UserInfoType::Speed.block_length());
        for spd in speeds.client_speed_fields() {
            w.write_i16(spd);
        }
        w.write_i16(0);
        w.write_i16(0);
        // A flying character needs the fly speeds: with zeros a wyvern rider
        // freezes mid-air.
        let [fly_run, fly_walk] = speeds.client_fly_speeds(p.is_flying());
        w.write_i16(fly_run);
        w.write_i16(fly_walk);
    }

    if has(UserInfoType::Multiplier) {
        w.write_short(UserInfoType::Multiplier.block_length());
        w.write_f64(speeds.client_move_multiplier());
        w.write_f64(combat.client_atk_speed_multiplier());
    }

    if has(UserInfoType::ColRadiusHeight) {
        w.write_short(UserInfoType::ColRadiusHeight.block_length());
        w.write_f64(collision.radius);
        w.write_f64(collision.height);
    }

    if has(UserInfoType::AtkElemental) {
        w.write_short(UserInfoType::AtkElemental.block_length());
        let attack_element = data::model::attributes::attack_element(v.mods);
        w.write_byte(attack_element.map_or(-2, |el| el.index().to_i32()));
        w.write_short(attack_element.map_or(0, |el| {
            data::model::attributes::element_value(v.mods, el, false, 0.0)
        }));
    }

    if has(UserInfoType::Clan) {
        // The player's own clan and ally, not the disguised ones: only
        // onlookers' `CharInfo` hides them.
        w.write_short(UserInfoType::Clan.block_length() + title_units * 2);
        w.write_sized_string(title);
        w.write_short(p.pledge_type);
        w.write_i32(p.clan_id);
        w.write_i32(v.clan_crest_large_id);
        w.write_i32(p.clan_crest_id);
        w.write_i32(p.clan_privs);
        w.write_u8(u8::from(p.clan_leader));
        w.write_i32(p.ally_id);
        w.write_i32(if p.ally_id == 0 { 0 } else { p.ally_crest_id });
        w.write_u8(u8::from(v.in_matching_room));
    }

    if has(UserInfoType::Social) {
        w.write_short(UserInfoType::Social.block_length());
        w.write_u8(v.pvp_flag);
        w.write_i32(p.reputation);
        w.write_u8(u8::from(p.is_noble) + u8::from(p.is_exalted));
        w.write_u8(u8::from(p.hero_aura));
        w.write_u8(p.pledge_class);
        w.write_i32(p.pk_kills);
        w.write_i32(p.pvp_kills);
        w.write_short(p.rec_left);
        w.write_short(p.rec_have);
    }

    if has(UserInfoType::VitaFame) {
        w.write_short(UserInfoType::VitaFame.block_length());
        w.write_i32(p.vitality_points);
        w.write_u8(0);
        w.write_i32(p.fame);
        w.write_i32(p.raidboss_points);
    }

    if has(UserInfoType::Slots) {
        // SLOTS is 11 bytes, but the init size still counts 9.
        let open = data::model::inventory::OpenSlots::of_player(p.entered_world, v.mods);
        w.write_i16(11);
        w.write_u8(open.talisman.to_u8());
        w.write_u8(open.brooch_jewel.to_u8());
        w.write_u8(p.team);
        w.write_i32(0);
        // The first agathion slot is the main one: a flag for it, then a count
        // of the rest.
        w.write_u8(u8::from(open.agathion > 0));
        w.write_u8(open.agathion.saturating_sub(1).to_u8());
    }

    if has(UserInfoType::Movements) {
        w.write_short(UserInfoType::Movements.block_length());
        // Flying here means a flying transform; a wyvern rider gets 0.
        w.write_u8(movement_kind(v.in_water, p.transform_flying));
        w.write_u8(u8::from(speeds.running));
    }

    if has(UserInfoType::Color) {
        w.write_short(UserInfoType::Color.block_length());
        w.write_i32(v.p.name_color);
        w.write_i32(v.p.title_color);
    }

    if has(UserInfoType::InventoryLimit) {
        w.write_short(UserInfoType::InventoryLimit.block_length());
        w.write_i16(0);
        w.write_i16(0);
        w.write_i16(
            data::model::stat_finalize::finalize(
                v.mods,
                data::model::stats::Stat::InventoryNormal,
                f64::from(cfg.inventory_limit_for(p.race, p.is_gm(data))),
            )
            .to_i16(),
        );
        w.write_u8(v.cursed_weapon_level);
    }

    if has(UserInfoType::TrueHero) {
        w.write_short(UserInfoType::TrueHero.block_length());
        w.write_i32(0);
        w.write_i16(0);
        w.write_u8(if p.true_hero { 100 } else { 0 });
    }

    w.into_bytes()
}
