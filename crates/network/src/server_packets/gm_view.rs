//! The `RequestGMCommand` (0x7E) answer packets — a GM inspecting a player's
//! stats, clan, skills, quests, inventory or warehouse.
//!
//! Java has seven; two were already ported for their own admin commands
//! (`GMViewItemList` in `enter_world`, `GMViewPledgeInfo` in `clan`), and the
//! five here complete the set. They are read-only dumps: nothing in this file
//! changes state, and the GM's own client renders whichever window it asked
//! for.
//!
//! Java's `EX_GM_VIEW_CHARACTER_INFO` (FE:0x155) is **not** ported: nothing in
//! Java sends it. The base `GM_VIEW_CHARACTER_INFO` (0x95) below is the one
//! `//gmviewinfo` uses.

use commons::network::PacketWriter;

use super::{PAPERDOLL_ORDER, opcodes};
use data::GameData;
use data::model::PlayerView;
use data::model::inventory::{ItemInstance, PaperdollSlot};

/// Port of `serverpackets/GMViewCharacterInfo` (0x95) — the GM's read-only
/// twin of `UserInfo`, flat rather than block-masked.
///
/// `exp_percent` is Java's "High Five exp %": how far into the current level
/// the character is, as a fraction. Java divides in float (the numerator is
/// cast to float) and writes the result as a double, so the caller computes
/// it in `f32`.
pub fn gm_view_character_info(
    v: &PlayerView,
    exp_percent: f64,
    load: (i64, i32),
    is_gm: bool,
    // `getTalismanSlots()` and `canEquipCloak()`.
    slots: (usize, bool),
) -> Vec<u8> {
    let PlayerView {
        p,
        pos,
        vitals,
        pvitals,
        base,
        speeds,
        collision,
        combat,
        inventory,
        skills,
        ..
    } = v;
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GM_VIEW_CHARACTER_INFO);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(pos.heading);
    w.write_i32(p.object_id);
    w.write_string(&p.name);
    w.write_i32(p.race);
    w.write_i32(i32::from(p.is_female));
    w.write_i32(p.class_id);
    w.write_i32(p.level);
    w.write_i64(p.exp);
    w.write_f64(exp_percent);
    w.write_i32(base.str_);
    w.write_i32(base.dex);
    w.write_i32(base.con);
    w.write_i32(base.int_);
    w.write_i32(base.wit);
    w.write_i32(base.men);
    w.write_i32(base.luc);
    w.write_i32(base.cha);
    w.write_i32(vitals.max_hp);
    w.write_i32(vitals.cur_hp as i32);
    w.write_i32(vitals.max_mp);
    w.write_i32(vitals.cur_mp as i32);
    w.write_i64(p.sp);
    w.write_i32(load.0 as i32);
    w.write_i32(load.1);
    w.write_i32(p.pk_kills);
    for slot in PAPERDOLL_ORDER {
        w.write_i32(inventory.paperdoll_object_id(slot));
    }
    for slot in PAPERDOLL_ORDER {
        w.write_i32(inventory.paperdoll_item_id(slot));
    }
    for slot in PAPERDOLL_ORDER {
        // `getPaperdollAugmentation` — both option ids, 0 when unaugmented.
        let (o1, o2) = inventory.paperdoll_augmentation(slot).unwrap_or((0, 0));
        w.write_i32(o1);
        w.write_i32(o2);
    }
    w.write_u8(slots.0 as u8);
    w.write_u8(slots.1 as u8);
    w.write_i32(0);
    w.write_i16(0);
    w.write_i32(combat.p_atk as i32);
    w.write_i32(combat.p_atk_spd);
    w.write_i32(combat.p_def as i32);
    w.write_i32(combat.evasion);
    w.write_i32(combat.accuracy);
    w.write_i32(combat.crit_hit as i32);
    w.write_i32(combat.m_atk as i32);
    w.write_i32(combat.m_atk_spd);
    w.write_i32(combat.p_atk_spd); // Java writes the physical speed again here
    w.write_i32(combat.m_def as i32);
    w.write_i32(combat.magic_evasion);
    w.write_i32(combat.magic_accuracy);
    w.write_i32(combat.m_crit_hit as i32);
    w.write_i32(i32::from(v.pvp_flag));
    w.write_i32(p.reputation);
    // `round(getRunSpeed() / _moveMultiplier)` and friends — the same four the
    // `UserInfo` SPEED block sends, just as ints.
    let sp = speeds.client_speed_fields();
    for v in sp {
        w.write_i32(i32::from(v));
    }
    // `_flyRunSpd`/`_flyWalkSpd`, written **twice**: once where the fly pair
    // belongs and again where Java repeats it. Zero unless actually flying.
    let (fly_run, fly_walk) = if p.is_flying() {
        (i32::from(sp[0]), i32::from(sp[1]))
    } else {
        (0, 0)
    };
    for _ in 0..2 {
        w.write_i32(fly_run);
        w.write_i32(fly_walk);
    }
    w.write_f64(speeds.client_move_multiplier());
    w.write_f64(combat.client_atk_speed_multiplier());
    w.write_f64(collision.radius);
    w.write_f64(collision.height);
    w.write_i32(p.hair_style);
    w.write_i32(p.hair_color);
    w.write_i32(p.face);
    w.write_i32(i32::from(is_gm)); // "builder level"
    w.write_string(&p.title);
    w.write_i32(p.clan_id);
    w.write_i32(p.clan_crest_id);
    w.write_i32(p.ally_id);
    w.write_u8(p.mount_type);
    w.write_u8(p.store_type);
    w.write_u8(u8::from(skills.0.contains_key(&172)));
    w.write_i32(p.pk_kills);
    w.write_i32(p.pvp_kills);
    w.write_i16(p.rec_left as i16);
    w.write_i16(p.rec_have as i16);
    w.write_i32(p.class_id);
    w.write_i32(0); // unused: the client reads this int and drops it
    w.write_i32(pvitals.max_cp);
    w.write_i32(pvitals.cur_cp as i32);
    // From here to the pledge type the client reads the fields `CharInfo`
    // has, in its order. Java writes others of the same sizes (running, a
    // literal 321, pledge class, then name and title colour at the end).
    w.write_u8(if p.is_mounted() {
        0
    } else {
        inventory.paperdoll_enchant_level(PaperdollSlot::RHand) as u8
    }); // the weapon's enchant glow
    w.write_u8(p.team);
    // The large crest's place. Clients released before 2026-12-27 read the
    // pledge class here, as Java writes it, and no client of ours shows the
    // crest in this window.
    w.write_i32(i32::from(p.pledge_class));
    w.write_u8(u8::from(p.is_noble) + u8::from(p.is_exalted));
    w.write_u8(u8::from(p.is_hero));
    w.write_i32(i32::from(p.pledge_class));
    w.write_i32(p.pledge_type);
    // `getAttackElement` and its value, then the six defences.
    let attack_element = data::model::attributes::attack_element(v.mods);
    w.write_i16(attack_element.map_or(-2, |el| el.index() as i16));
    w.write_i16(attack_element.map_or(0, |el| {
        data::model::attributes::element_value(v.mods, el, false, 0.0)
    }) as i16);
    for el in data::model::stats::Element::ALL {
        w.write_i16(data::model::attributes::element_value(v.mods, el, true, 0.0) as i16);
    }
    w.write_i32(p.fame);
    w.write_i32(p.vitality_points);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

/// Port of `serverpackets/GMHennaInfo` (0xF0) — the target's dye totals, the
/// three regular slots, and the premium slot as `(dye_id, duration in
/// minutes, allowed)` — the raw `getDuration()`, not the time left.
///
/// `values` is in [`super::HENNA_STAT_ORDER`].
pub fn gm_henna_info(
    values: super::HennaStatWire,
    dye_ids: &[i32],
    premium: Option<(i32, i32, bool)>,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GM_HENNA_INFO);
    for v in values {
        w.write_i16(v);
    }
    w.write_i32(3); // slots
    w.write_i32(dye_ids.len() as i32);
    for &id in dye_ids {
        w.write_i32(id);
        w.write_i32(1);
    }
    let (dye_id, duration, allowed) = premium.unwrap_or((0, 0, false));
    w.write_i32(dye_id);
    w.write_i32(duration);
    w.write_i32(allowed as i32);
    w.into_bytes()
}

/// Port of `serverpackets/GMViewSkillInfo` (0x97): `Player.getSkillList()`,
/// the rows `SkillList` writes (the clan and item skills included, the
/// hidden ones left out), with 0 where `SkillList` has the reuse group.
pub fn gm_view_skill_info(name: &str, skills: &[crate::enter_world::SkillListRow]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GM_VIEW_SKILL_INFO);
    w.write_string(name);
    w.write_i32(skills.len() as i32);
    for row in skills {
        w.write_i32(i32::from(row.passive));
        w.write_i16(row.level as i16);
        w.write_i16(row.sub_level as i16);
        w.write_i32(row.id);
        w.write_i32(0);
        // `isDisabled && skill.isClanSkill()`.
        w.write_u8(u8::from(row.disabled));
        w.write_u8(u8::from(row.enchantable));
    }
    w.into_bytes()
}

/// Port of `serverpackets/GmViewQuestInfo` (0x99) — every started quest and
/// its condition (`getAllActiveQuests`: started, quest id above 1). The trailing short is Java's own unexplained `0`.
pub fn gm_view_quest_info(name: &str, quests: &[(i32, i32)]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GM_VIEW_QUEST_INFO);
    w.write_string(name);
    w.write_i16(quests.len() as i16);
    for &(id, cond) in quests {
        w.write_i32(id);
        w.write_i32(cond);
    }
    w.write_i16(0); // "some size"
    w.into_bytes()
}

/// Port of `serverpackets/GMViewWarehouseWithdrawList` (0x9B) — the target's
/// warehouse, sent as `send_type` 1 (owner name, adena, count) and then 2 (the
/// items, each with its object id repeated after the item block). `name` is
/// the player's, or for a clan its leader's; `owner` holds the object ids
/// whose conditions fail on the owning player (none for a clan warehouse,
/// whose items have no player owner).
pub fn gm_view_warehouse_withdraw_list(
    send_type: u8,
    name: &str,
    adena: i64,
    items: &[ItemInstance],
    data: &GameData,
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::GM_VIEW_WAREHOUSE_WITHDRAW_LIST);
    w.write_u8(send_type);
    let listed: Vec<_> = items
        .iter()
        .filter_map(|i| data.item_data.get(i.item_id).map(|t| (i, t)))
        .collect();
    if send_type == 2 {
        w.write_i32(listed.len() as i32);
        w.write_i32(listed.len() as i32);
        for (item, template) in listed {
            super::super::enter_world::write_item_row(&mut w, item, template, false, owner);
            w.write_i32(item.object_id);
        }
    } else {
        w.write_string(name);
        w.write_i64(adena);
        w.write_i32(listed.len() as i32);
    }
    w.into_bytes()
}
