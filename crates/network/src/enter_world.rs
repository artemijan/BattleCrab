use commons::network::{
    Field::{Byte, I16, I32, I64, Short, U8},
    Opcode, PacketWriter,
};
use commons::number::ToNumber;

use crate::masks;
use data::GameData;
use data::enums::InventorySlot;
use data::item_data::template::ItemTemplate;
use data::model::Player;
use data::model::inventory::ItemInstance;
use data::model::inventory::total_load;

const ITEM_MASK_AUGMENT_BONUS: u8 = 0x01;
const ITEM_MASK_ELEMENTAL_ATTRIBUTE: u8 = 0x02;
const ITEM_MASK_ENCHANT_EFFECT: u8 = 0x04;
const ITEM_MASK_VISUAL_ID: u8 = 0x08;
const ITEM_MASK_SOUL_CRYSTAL: u8 = 0x10;

/// The attack attribute's client id (-2 for none) and power, then the six
/// defences.
#[must_use]
pub fn item_elementals(item: &ItemInstance, template: &ItemTemplate) -> [i16; 8] {
    let attack = data::model::attributes::attack_attribute(item, template);
    let mut out = [
        attack.map_or(-2, |(el, _)| el.index().to_i16()),
        attack.map_or(0, |(_, v)| v.to_i16()),
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    for el in data::model::stats::Element::ALL {
        out[2 + el.index()] =
            data::model::attributes::defence_attribute(item, template, el).to_i16();
    }
    out
}

/// A row with no player owner (detached or clan-held) is written as available,
/// with its stored visual id.
pub fn write_item_entry(
    w: &mut PacketWriter,
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
) {
    write_item_row(w, item, template, equipped, &OwnerRows::default());
}

#[derive(Debug, Default, Clone)]
pub struct OwnerRows {
    /// Object ids of items whose conditions fail on the owner; the client draws
    /// the row red.
    pub unavailable: Vec<i32>,
    /// Object ids whose visual id is written as 0: the FIXED appearance stone
    /// that set the look excludes the owner's race.
    pub hidden_visuals: Vec<i32>,
}

impl OwnerRows {
    #[must_use]
    pub fn is_available(&self, object_id: i32) -> bool {
        !self.unavailable.contains(&object_id)
    }

    #[must_use]
    pub fn visual_id(&self, item: &ItemInstance) -> i32 {
        if self.hidden_visuals.contains(&item.object_id) {
            0
        } else {
            item.appearance.visual_id
        }
    }
}

/// Writes the row count twice before the rows; `available` is the viewer's own.
pub(crate) fn write_counted_rows<I: std::borrow::Borrow<ItemInstance>>(
    w: &mut PacketWriter,
    items: &[(I, &ItemTemplate)],
    owner: &OwnerRows,
) {
    w.write_i32(items.len().to_i32());
    w.write_i32(items.len().to_i32());
    for (item, template) in items {
        write_item_row(w, item.borrow(), template, false, owner);
    }
}

pub(crate) fn write_item_row(
    w: &mut PacketWriter,
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
    owner: &OwnerRows,
) {
    let available = owner.is_available(item.object_id);
    let augmented = item.is_augmented();
    let ensouled = item.ensoul_options != [0; 2] || item.ensoul_special_option != 0;
    let enchant_options = template.enchant_options_at(item.enchant_level);
    let elementals = item_elementals(item, template);
    let mut mask = 0;
    if augmented {
        mask |= ITEM_MASK_AUGMENT_BONUS;
    }
    if elementals[0] >= 0 || elementals[2..].iter().any(|&d| d > 0) {
        mask |= ITEM_MASK_ELEMENTAL_ATTRIBUTE;
    }
    if enchant_options.iter().any(|&id| id > 0) {
        mask |= ITEM_MASK_ENCHANT_EFFECT;
    }
    let visual_id = owner.visual_id(item);
    if visual_id > 0 {
        mask |= ITEM_MASK_VISUAL_ID;
    }
    if ensouled {
        mask |= ITEM_MASK_SOUL_CRYSTAL;
    }
    w.write_u8(mask);
    w.write_i32(item.object_id);
    w.write_i32(item.item_id);
    // T1: 0xFF for a quest or equipped item, else the low byte of the grid slot
    // the client saved.
    w.write_byte(if equipped || template.is_quest_item {
        0xFF
    } else {
        item.loc_data
    });
    w.write_i64(item.count);
    w.write_byte(template.type2);
    w.write_byte(item.custom_type1);
    w.write_i16(i16::from(equipped));
    w.write_i64(template.body_part);
    w.write_byte(item.enchant_level);
    w.write_byte(item.custom_type2);
    w.write_i32(item.mana_left);
    // Seconds left of the item, else of its timed restyle, else -9999.
    let now = commons::util::now_millis();
    let visual_left = if item.appearance.life_time > 0 {
        (item.appearance.life_time - now) / 1000
    } else {
        0
    };
    let own_left = item.packet_time(now);
    w.write_i32(if own_left > 0 {
        own_left
    } else if visual_left > 0 {
        visual_left.to_i32()
    } else {
        -9999
    });
    w.write_u8(u8::from(available));
    w.write_i16(0);
    if augmented {
        w.write_i32(item.augment_option1);
        w.write_i32(item.augment_option2);
    }
    if mask & ITEM_MASK_ELEMENTAL_ATTRIBUTE != 0 {
        for v in elementals {
            w.write_i16(v);
        }
    }
    if mask & ITEM_MASK_ENCHANT_EFFECT != 0 {
        for id in enchant_options {
            w.write_i32(id);
        }
    }
    if visual_id > 0 {
        w.write_i32(visual_id);
    }
    if ensouled {
        write_ensoul_options(w, item);
    }
}

/// Empty slots are skipped, not written as 0.
pub(crate) fn write_ensoul_options(w: &mut PacketWriter, item: &ItemInstance) {
    let regular: Vec<i32> = item
        .ensoul_options
        .into_iter()
        .filter(|&id| id != 0)
        .collect();
    w.write_u8(regular.len().to_u8());
    for id in regular {
        w.write_i32(id);
    }
    let special = item.ensoul_special_option;
    w.write_u8(u8::from(special != 0));
    if special != 0 {
        w.write_i32(special);
    }
}

pub(crate) fn templated_items<'a>(
    inventory: &'a data::model::inventory::Inventory,
    data: &'a GameData,
) -> impl Iterator<Item = (&'a ItemInstance, &'a ItemTemplate)> {
    inventory
        .items()
        .iter()
        .filter_map(|item| data.item_data.get(item.item_id).map(|t| (item, t)))
}

fn write_inventory_rows(
    w: &mut PacketWriter,
    entries: &[(&ItemInstance, &ItemTemplate)],
    inventory: &data::model::inventory::Inventory,
    owner: &OwnerRows,
) {
    for (item, template) in entries {
        let equipped = inventory.paperdoll_slot_of(item.object_id).is_some();
        write_item_row(w, item, template, equipped, owner);
    }
}

/// Sent twice: `send_type` 1 is the header without items, 2 has the items.
/// Quest items go in `ExQuestItemList`.
#[must_use]
pub fn item_list(
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    send_type: u8,
    owner: &OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data)
        .filter(|(_, t)| !t.is_quest_item)
        .collect();

    let mut w = 0x11_u8.writer();
    if send_type == 2 {
        w.write_u8(send_type);
        w.write_i32(entries.len().to_i32());
        w.write_i32(entries.len().to_i32());
        write_inventory_rows(&mut w, &entries, inventory, owner);
    } else {
        w.write_u8(1);
        w.write_i32(0);
        w.write_i32(entries.len().to_i32());
    }
    write_inventory_block(&mut w, inventory);
    w.into_bytes()
}

/// Sent as `send_type` 1 (owner name and limit) and 2 (count); both carry the
/// items, quest items included.
#[must_use]
pub fn gm_view_item_list(
    send_type: u8,
    name: &str,
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    inventory_limit: i32,
    owner: &OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data).collect();
    let mut w = 0x9A_u8.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(entries.len().to_i32());
    } else {
        w.write_string(name);
        w.write_i32(inventory_limit);
    }
    w.write_i32(entries.len().to_i32());
    write_inventory_rows(&mut w, &entries, inventory, owner);
    w.into_bytes()
}

/// The change type matters: 1 (added) creates the client's slot, 2 (modified)
/// only refreshes an existing one.
#[must_use]
pub fn inventory_update_changes(
    data: &GameData,
    inventory: Option<&data::model::inventory::Inventory>,
    changes: &[data::model::inventory::ItemChange],
    owner: &OwnerRows,
) -> Vec<u8> {
    item_changes_packet(0x21, data, inventory, changes, owner)
}

/// Pet items are always written as available.
#[must_use]
pub fn pet_inventory_update_changes(
    data: &GameData,
    inventory: Option<&data::model::inventory::Inventory>,
    changes: &[data::model::inventory::ItemChange],
    owner: &OwnerRows,
) -> Vec<u8> {
    item_changes_packet(
        crate::server_packets::opcodes::PET_INVENTORY_UPDATE,
        data,
        inventory,
        changes,
        owner,
    )
}

fn item_changes_packet(
    opcode: u8,
    data: &GameData,
    inventory: Option<&data::model::inventory::Inventory>,
    changes: &[data::model::inventory::ItemChange],
    owner: &OwnerRows,
) -> Vec<u8> {
    use data::model::inventory::ItemChange;
    let mut w = PacketWriter::new();
    // Keyed by object id, so a second change of one item replaces the first. A
    // change with no template is skipped: count what is actually written.
    let mut entries: Vec<(i16, &ItemInstance, &ItemTemplate)> = Vec::with_capacity(changes.len());
    for change in changes {
        let (kind, item) = match change {
            ItemChange::Added(item) => (1i16, item),
            ItemChange::Modified(item) => (2i16, item),
            ItemChange::Removed(item) => (3i16, item),
        };
        let Some(t) = data.item_data.get(item.item_id) else {
            continue;
        };
        match entries.iter_mut().find(|e| e.1.object_id == item.object_id) {
            Some(e) => *e = (kind, item, t),
            None => entries.push((kind, item, t)),
        }
    }
    w.write_u8(opcode);
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(entries.len().to_i32());
    for (kind, item, template) in entries {
        let equipped = kind != 3
            && inventory.is_some_and(|inv| inv.paperdoll_slot_of(item.object_id).is_some());
        w.write_i16(kind);
        write_item_row(&mut w, item, template, equipped, owner);
    }
    w.into_bytes()
}

/// Reuse group is -1 when ungrouped; toggles go last.
#[must_use]
pub fn skill_list(
    skills: &data::model::components::skills::SkillBook,
    enchants: &data::model::components::skills::SkillEnchants,
    clan_skills: &data::model::components::skills::ClanSkills,
    option_skills: &data::model::components::skills::OptionSkills,
    clan_reputation_negative: bool,
    data: &GameData,
) -> Vec<u8> {
    skill_list_from_rows(&skill_list_rows(
        skills,
        enchants,
        clan_skills,
        option_skills,
        clan_reputation_negative,
        data,
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillListRow {
    pub id: i32,
    pub level: i32,
    pub sub_level: i32,
    pub passive: bool,
    pub reuse_delay_group: i32,
    pub disabled: bool,
    pub enchantable: bool,
}

#[must_use]
pub fn skill_list_rows(
    skills: &data::model::components::skills::SkillBook,
    enchants: &data::model::components::skills::SkillEnchants,
    clan_skills: &data::model::components::skills::ClanSkills,
    option_skills: &data::model::components::skills::OptionSkills,
    clan_reputation_negative: bool,
    data: &GameData,
) -> Vec<SkillListRow> {
    // A skill id from several sources is written once; the player's own level
    // wins.
    let mut merged: rustc_hash::FxHashMap<i32, i32> = skills.0.clone();
    for (&id, &lvl) in &clan_skills.0 {
        merged.entry(id).or_insert(lvl);
    }
    for (&id, &lvl) in &option_skills.0 {
        merged.entry(id).or_insert(lvl);
    }
    merged.retain(|&id, &mut lvl| {
        !data.skill_trees.is_alchemy_skill(id, lvl)
            && data
                .skill_data
                .get(id, lvl)
                .is_none_or(|s| !s.block_action_use_skill && s.display_in_list)
    });
    // The id breaks ties so that the order does not change from one send to the
    // next.
    let mut entries: Vec<(i32, i32)> = merged.into_iter().collect();
    entries.sort_by_key(|&(id, lvl)| {
        let toggle = data
            .skill_data
            .get(id, lvl)
            .is_some_and(|s| s.operate_type == data::model::skill::target::OperateType::Toggle);
        (toggle, id)
    });
    entries
        .into_iter()
        .map(|(skill_id, level)| {
            // The enchant sub-level (1001-3020), by which the client shows +N,
            // else an item grant's `subLevel`.
            let sub = enchants.0.get(&skill_id).copied().unwrap_or_else(|| {
                if skills.0.contains_key(&skill_id) || clan_skills.0.contains_key(&skill_id) {
                    0
                } else {
                    option_skills.sub_level(skill_id)
                }
            });
            let skill = data.skill_data.get_enchanted(skill_id, level, sub);
            SkillListRow {
                id: skill_id,
                level,
                sub_level: sub,
                passive: skill.is_some_and(|s| {
                    s.operate_type == data::model::skill::target::OperateType::Passive
                }),
                reuse_delay_group: skill.map_or(-1, |s| s.reuse_delay_group),
                disabled: clan_reputation_negative
                    && data.pledge_skill_trees.is_clan_skill(skill_id, level),
                enchantable: !data.skill_data.enchant_routes(skill_id, level).is_empty(),
            }
        })
        .collect()
}

#[must_use]
pub fn skill_list_from_rows(rows: &[SkillListRow]) -> Vec<u8> {
    let mut w = 0x5F_u8.writer();
    w.write_i32(rows.len().to_i32());
    for row in rows {
        w.write_i32(i32::from(row.passive));
        w.write_short(row.level);
        w.write_short(row.sub_level);
        w.write_i32(row.id);
        w.write_i32(row.reuse_delay_group);
        w.write_u8(u8::from(row.disabled));
        w.write_u8(u8::from(row.enchantable));
    }
    // 0 here; the learn path patches this int.
    w.write_i32(0);
    w.into_bytes()
}

#[must_use]
pub fn event_trigger(emitter_id: i32, enabled: bool) -> Vec<u8> {
    0xCF_u8.packet(&[I32(emitter_id), U8(u8::from(enabled))])
}

#[must_use]
pub fn ex_change_npc_state(object_id: i32, state: i32) -> Vec<u8> {
    0xBF_i16.ints(&[object_id, state])
}

#[must_use]
pub fn ex_start_scene_player(movie_id: i32) -> Vec<u8> {
    0x9A_i16.ints(&[movie_id])
}

#[must_use]
pub fn ex_stop_scene_player(movie_id: i32) -> Vec<u8> {
    0xE7_i16.ints(&[movie_id])
}

/// The clamp on the sub-level uses the cost table's size (30), not the route's
/// 20-step span.
#[must_use]
pub fn ex_enchant_skill_info(
    skill_id: i32,
    level: i32,
    sub: i32,
    current_sub: i32,
    route_starts: &[i32],
    max_enchant: i32,
) -> Vec<u8> {
    let mut w = 0x2A_i16.writer();
    w.write_i32(skill_id);
    w.write_short(level);
    w.write_short(sub);
    w.write_i32(i32::from((sub % 1000) != max_enchant));
    w.write_i32(i32::from(sub > 1000));
    w.write_i32(route_starts.len().to_i32());
    for &route in route_starts {
        let route_id = route / 1000;
        let current_route_id = sub / 1000;
        let sub_level = if current_sub > 0 {
            route + (current_sub % 1000) - 1
        } else {
            route
        };
        w.write_short(level);
        w.write_short(if current_route_id == route_id {
            (sub_level + 1).min(route + (max_enchant - 1))
        } else {
            sub_level
        });
    }
    w.into_bytes()
}

/// Only the four header fields are written when the cost row does not exist.
#[must_use]
pub fn ex_enchant_skill_info_detail(
    enchant_type: i32,
    skill_id: i32,
    level: i32,
    sub: i32,
    cost: Option<(i64, i32, &[(i32, i64)])>,
) -> Vec<u8> {
    let mut w = 0x5F_i16.writer();
    w.write_i32(enchant_type);
    w.write_i32(skill_id);
    w.write_short(level);
    w.write_short(sub);
    if let Some((sp, chance, items)) = cost {
        w.write_i64(sp);
        w.write_i32(chance);
        w.write_rows(items, |&(id, count)| [I32(id), I32(count.to_i32())]);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_enchant_skill_result(success: bool) -> Vec<u8> {
    0xA8_i16.ints(&[i32::from(success)])
}

/// Empty while transformed. An Ertheia counts as awakened only on the dual
/// class.
#[must_use]
pub fn acquire_skill_list(
    p: &Player,
    skills: &data::model::components::skills::SkillBook,
    // A skill swapped out by `ReplaceSkillBySkill` is not offered again.
    replaced: Option<&data::model::components::skills::ReplacedSkills>,
    data: &GameData,
    max_player_level: i32,
) -> Vec<u8> {
    let learner = data::skill_tree::Learner {
        class_id: p.class_id,
        level: p.level,
        known: &skills.0,
        awakened: data.categories.contains("SIXTH_CLASS_GROUP", p.class_id)
            && (p.race != data::enums::Race::Ertheia as i32 || p.is_dual_class_active()),
    };
    let mut learnable = Vec::new();
    if p.transform_id == 0 {
        learnable = data
            .skill_trees
            .available_skills(&learner, |id| data.skill_data.max_level(id));
        learnable.extend(
            data.skill_trees
                .next_available_skills(&learner, max_player_level),
        );
        learnable.retain(|s| !replaced.is_some_and(|r| r.replaced.contains_key(&s.skill_id)));
    }
    let mut w = crate::server_packets::opcodes::ACQUIRE_SKILL_LIST.writer();
    w.write_i16(learnable.len().to_i16());
    for s in &learnable {
        w.write_i32(s.skill_id);
        w.write_i32(s.skill_level);
        w.write_i64(s.level_up_sp);
        w.write_byte(s.get_level);
        w.write_byte(s.get_dual_class_level);
        w.write_u8(u8::from(!skills.0.contains_key(&s.skill_id)));
        // Required books are listed even when the config waives them.
        w.write_u8(s.required_items.len().to_u8());
        for &(item_id, count) in &s.required_items {
            w.write_i32(item_id);
            w.write_i64(count);
        }
        let removed: Vec<(i32, i32)> = s
            .remove_skills
            .iter()
            .filter_map(|&(id, _)| skills.0.get(&id).map(|&lvl| (id, lvl)))
            .collect();
        w.write_u8(removed.len().to_u8());
        for (id, lvl) in removed {
            w.write_i32(id);
            w.write_i32(lvl);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn etc_status_update(
    charges: i32,
    souls: i32,
    weight_penalty: i32,
    weapon_grade_penalty: i32,
    armor_grade_penalty: i32,
    mask: u8,
) -> Vec<u8> {
    0xF9_u8.packet(&[
        Byte(charges),
        I32(weight_penalty),
        Byte(weapon_grade_penalty),
        Byte(armor_grade_penalty),
        U8(0),
        Byte(souls),
        // Mask: 0x01 message refusal, silence or chat ban; 0x02 danger area;
        // 0x04 charm of courage.
        U8(mask),
    ])
}

/// The one-time mask holds `id % 10000`; ids 256..10255 and above 11023 do not
/// fit the client's table.
pub fn quest_list(
    quests: &data::model::components::social::Quests,
    id_of: impl Fn(&str) -> Option<i32>,
) -> Vec<u8> {
    let mut active: Vec<(i32, i32)> = Vec::new();
    let mut one_time_mask = [0u8; 128];
    // Started quests go out in case-insensitive name order.
    let mut states: Vec<_> = quests.0.iter().collect();
    states.sort_by(|(a, _), (b, _)| {
        a.bytes()
            .map(|c| c.to_ascii_lowercase())
            .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
    });
    for (name, qs) in states {
        let Some(quest_id) = id_of(name) else {
            continue;
        };
        if quest_id <= 0 {
            continue;
        }
        if qs.is_started() {
            active.push((quest_id, qs.cond_bit_set()));
        } else if qs.is_completed() && !((quest_id > 255 && quest_id < 10256) || quest_id > 11023) {
            one_time_mask[(quest_id % 10000).to_usize() / 8] |= 1 << (quest_id % 8);
        }
    }
    let mut w = 0x86_u8.writer();
    w.write_i16(active.len().to_i16());
    for (id, cond) in active {
        w.write_i32(id);
        w.write_i32(cond);
    }
    w.write_bytes(&one_time_mask);
    w.into_bytes()
}

/// While a cancel keeps buffs `suppressed`, they follow as a second list of the
/// same shape whose time is the seconds until they work again. `now_tick` is
/// `world.tick` (10 per second).
#[must_use]
pub fn abnormal_status_update(
    buffs: &data::model::components::skills::Buffs,
    suppressed: &[data::model::components::skills::SuppressedBuff],
    now_tick: u64,
) -> Vec<u8> {
    let mut w = 0x85_u8.writer();
    let shown = buffs.0.iter().filter(|b| b.on_buff_bar());
    w.write_i16(shown.clone().count().to_i16());
    for buff in shown {
        // A permanent buff (`u64::MAX` expiry) is sent as -1 seconds.
        write_spelled_buff(&mut w, buff, now_tick, buff.sub_level, buff.aura);
    }
    let held = suppressed.iter().filter(|s| s.buff.on_buff_bar());
    if held.clone().next().is_some() {
        w.write_i16(held.clone().count().to_i16());
        for s in held {
            w.write_i32(s.buff.skill_id);
            w.write_short(s.buff.skill_level);
            w.write_short(s.buff.sub_level);
            w.write_i32(s.buff.abnormal_type_client_id);
            write_optional_int(&mut w, s.secs_left(now_tick));
        }
    }
    w.into_bytes()
}

/// Unlike the own buff bar, this lists every active effect except toggles; a
/// permanent one reads -1 seconds.
#[must_use]
pub fn ex_abnormal_status_update_from_target(
    object_id: i32,
    buffs: &data::model::components::skills::Buffs,
    skill_data: &data::SkillData,
    now_tick: u64,
) -> Vec<u8> {
    use data::model::skill::target::OperateType;
    let mut w = 0xE6_i16.writer();
    w.write_i32(object_id);
    let shown: Vec<_> = buffs
        .0
        .iter()
        .filter(|b| {
            !b.passive
                && b.in_use
                && !skill_data
                    .get(b.skill_id, b.skill_level)
                    .is_some_and(|s| s.operate_type == OperateType::Toggle)
        })
        .collect();
    w.write_i16(shown.len().to_i16());
    for buff in shown {
        w.write_i32(buff.skill_id);
        w.write_short(buff.skill_level);
        w.write_short(buff.sub_level);
        w.write_short(buff.abnormal_type_client_id);
        let time = if buff.aura {
            -1
        } else {
            buff.remaining_secs(now_tick)
        };
        write_optional_int(&mut w, time);
        w.write_i32(buff.effector_oid);
    }
    w.into_bytes()
}

/// `sub_level` is the skill's in `AbnormalStatusUpdate` and 0 in the other two
/// packets; `aura_untimed` sends an aura's time as -1 (not for `PartySpelled`).
pub(crate) fn write_spelled_buff(
    w: &mut PacketWriter,
    buff: &data::model::skill::active_buff::ActiveBuff,
    now_tick: u64,
    sub_level: i32,
    aura_untimed: bool,
) {
    w.write_i32(buff.skill_id);
    w.write_short(buff.skill_level);
    w.write_short(sub_level);
    w.write_i32(buff.abnormal_type_client_id);
    let time = if aura_untimed && buff.aura {
        -1
    } else {
        buff.remaining_secs(now_tick)
    };
    write_optional_int(w, time);
}

/// A value below `i16::MAX` is one short; otherwise an `i16::MAX` marker and
/// then the full int.
pub(crate) fn write_optional_int(w: &mut PacketWriter, value: i32) {
    if value >= i32::from(i16::MAX) {
        w.write_i16(i16::MAX);
        w.write_i32(value);
    } else {
        w.write_short(value);
    }
}

/// Destination equals the current position: sent on enter so that the client
/// fixes the character's position.
#[must_use]
pub fn move_to_location(object_id: i32, pos: &data::model::components::space::Position) -> Vec<u8> {
    let here = (pos.x, pos.y, pos.z);
    crate::server_packets::move_to_location(object_id, here, here)
}

#[must_use]
pub fn system_message(message_id: i16) -> Vec<u8> {
    0x62_u8.packet(&[I16(message_id), U8(0)])
}

pub const SM_WELCOME: i16 = 34;

/// The multiplier is truncated before it is scaled by 100, so x2.5 sends 200.
#[must_use]
pub fn ex_vitality_effect_info(p: &Player, bonus: f64, items_used: i32, max_items: i32) -> Vec<u8> {
    0x118_i16.packet(&[
        I32(p.vitality_points),
        I32(bonus.to_i32().saturating_mul(100)),
        I16(0),
        Short((max_items - items_used).max(0)),
        Short(max_items),
    ])
}

#[must_use]
pub fn ex_vitality_point_info(points: i32) -> Vec<u8> {
    0xA1_i16.ints(&[points])
}

#[must_use]
pub fn ex_get_bookmark_info(player: &data::model::Player) -> Vec<u8> {
    let mut w = 0x85_i16.writer();
    w.write_i32(0);
    w.write_i32(player.bookmark_slot);
    w.write_i32(player.bookmarks.len().to_i32());
    for b in player.bookmarks.values() {
        w.write_i32(b.id);
        w.write_i32(b.x);
        w.write_i32(b.y);
        w.write_i32(b.z);
        w.write_string(&b.name);
        w.write_i32(b.icon);
        w.write_string(&b.tag);
    }
    w.into_bytes()
}

fn write_inventory_block(w: &mut PacketWriter, inventory: &data::model::inventory::Inventory) {
    match inventory.block() {
        Some((mode, ids)) => {
            w.write_i16(ids.len().to_i16());
            w.write_u8(mode.client_id());
            for &id in ids {
                w.write_i32(id);
            }
        }
        None => w.write_i16(0),
    }
}

#[must_use]
pub fn ex_quest_item_list(
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    send_type: u8,
    owner: &OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data)
        .filter(|(_, t)| t.is_quest_item)
        .collect();
    let mut w = 0xC7_i16.writer();
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(entries.len().to_i32());
    } else {
        w.write_i16(0);
    }
    w.write_i32(entries.len().to_i32());
    for (item, template) in &entries {
        write_item_row(&mut w, item, template, false, owner);
    }
    write_inventory_block(&mut w, inventory);
    w.into_bytes()
}

#[must_use]
pub fn item_lists(
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    owner: &OwnerRows,
) -> [Vec<u8>; 4] {
    [
        item_list(inventory, data, 1, owner),
        item_list(inventory, data, 2, owner),
        ex_quest_item_list(inventory, data, 1, owner),
        ex_quest_item_list(inventory, data, 2, owner),
    ]
}

#[must_use]
pub fn ex_rp_item_link(
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
    owner: &OwnerRows,
) -> Vec<u8> {
    let mut w = 0x6D_i16.writer();
    write_item_row(&mut w, item, template, equipped, owner);
    w.into_bytes()
}

#[must_use]
pub fn ex_basic_action_list(data: &GameData) -> Vec<u8> {
    ex_basic_action_list_ids(data.action_data.action_ids())
}

#[must_use]
pub fn ex_basic_action_list_ids(ids: &[i32]) -> Vec<u8> {
    0x60_i16.rows(ids, |&id| [I32(id)])
}

pub const SUBJOB_NO_CHANGES: u8 = 0;
pub const SUBJOB_NEW_SLOT_USED: u8 = 1;
pub const SUBJOB_CLASS_CHANGED: u8 = 2;

#[must_use]
pub fn ex_subjob_info(p: &Player, info_type: u8) -> Vec<u8> {
    const TYPE_BASECLASS: u8 = 0;
    const TYPE_DUALCLASS: u8 = 1;
    const TYPE_SUBCLASS: u8 = 2;
    let mut w = 0xEA_i16.writer();
    w.write_u8(info_type);
    w.write_i32(p.class_id);
    w.write_i32(p.race);

    // The base class is the first row, so the count is never 0.
    w.write_i32(1 + p.subclasses.len().to_i32());
    w.write_i32(0);
    w.write_i32(p.base_class_id);
    w.write_i32(if p.is_subclass_active() {
        p.base_level
    } else {
        p.level
    });
    w.write_u8(TYPE_BASECLASS);
    for sub in &p.live_subclasses() {
        w.write_i32(sub.class_index);
        w.write_i32(sub.class_id);
        w.write_i32(sub.level);
        w.write_u8(if sub.dual {
            TYPE_DUALCLASS
        } else {
            TYPE_SUBCLASS
        });
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_user_info_inven_weight(
    object_id: i32,
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    max_load: i32,
) -> Vec<u8> {
    let load: i64 = total_load(inventory, data);
    let mut w = 0x166_i16.writer();
    w.write_i32(object_id);
    w.write_i32(load.to_i32());
    w.write_i32(max_load);
    w.into_bytes()
}

#[must_use]
pub fn ex_storage_max_count(
    race: i32,
    is_gm: bool,
    cfg: &data::config::CharacterConfig,
    mods: &data::model::components::stats::StatModifiers,
) -> Vec<u8> {
    use data::model::stats::Stat;
    let is_dwarf = race == data::enums::Race::Dwarf as i32;
    let bonus = |stat: Stat| data::model::stat_finalize::finalize(mods, stat, 0.0).to_i32();
    let mut w = 0x2F_i16.writer();
    w.write_i32(cfg.inventory_limit_for(race, is_gm) + bonus(Stat::InventoryNormal));
    let warehouse = if is_dwarf {
        cfg.warehouse_slots_dwarf
    } else {
        cfg.warehouse_slots_no_dwarf
    };
    w.write_i32(warehouse + bonus(Stat::StoragePrivate));
    w.write_i32(cfg.freight_slots);
    w.write_i32(cfg.warehouse_slots_clan);
    let (sell, buy) = if is_dwarf {
        (
            cfg.max_pvtstore_sell_slots_dwarf,
            cfg.max_pvtstore_buy_slots_dwarf,
        )
    } else {
        (
            cfg.max_pvtstore_sell_slots_other,
            cfg.max_pvtstore_buy_slots_other,
        )
    };
    w.write_i32(sell + bonus(Stat::TradeSell));
    w.write_i32(buy + bonus(Stat::TradeBuy));
    w.write_i32(cfg.dwarf_recipe_limit + bonus(Stat::RecipeDwarven));
    w.write_i32(cfg.common_recipe_limit + bonus(Stat::RecipeCommon));
    // Extra inventory slots come before the quest tab capacity.
    w.write_i32(bonus(Stat::InventoryNormal));
    w.write_i32(cfg.inventory_max_quest_items);
    w.write_i32(40);
    w.write_i32(40);
    w.into_bytes()
}

#[must_use]
pub fn ex_adena_inven_count(inventory: &data::model::inventory::Inventory) -> Vec<u8> {
    0x13E_i16.packet(&[
        I64(inventory.adena()),
        I16(inventory.items().len().to_i16()),
    ])
}

#[must_use]
pub fn ex_user_info_equip_slot(
    object_id: i32,
    inventory: &data::model::inventory::Inventory,
    appearance: &data::appearance_data::AppearanceData,
    race: i32,
    only: Option<usize>,
) -> Vec<u8> {
    let mut w = 0x156_i16.writer();
    w.write_i32(object_id);
    w.write_i16(InventorySlot::VALUES.len().to_i16());
    let masks = masks::build_mask::<5>(
        InventorySlot::VALUES
            .iter()
            .filter(|s| only.is_none_or(|i| s.slot() as usize == i))
            .map(data::enums::InventorySlot::mask),
    );
    w.write_bytes(&masks);
    for slot in InventorySlot::VALUES {
        // A block is written only for a slot set in the mask, so that the body
        // always follows the mask.
        if !masks::contains_mask(&masks, slot.mask()) {
            continue;
        }
        let pd = slot.slot();
        let augment = inventory.paperdoll_augmentation(pd);
        let object_id_val = inventory.paperdoll_object_id(pd);
        let item_id = inventory.paperdoll_item_id(pd);
        let visual_id = appearance.visual_id(&inventory.paperdoll_appearance(pd), race);
        w.write_i16(22);
        w.write_i32(object_id_val);
        w.write_i32(item_id);
        w.write_i32(augment.map_or(0, |(opt1, _)| opt1));
        w.write_i32(augment.map_or(0, |(_, opt2)| opt2));
        w.write_i32(visual_id);
    }
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use data::appearance_data::AppearanceData;
    use data::item_data::{self, ItemData};
    use data::model::attributes::ItemAttributes;
    use data::model::inventory::Inventory;
    use data::model::inventory::ItemAppearance;

    const JAVA_MASK_ALL_SLOTS: [u8; 5] = [0xff, 0xff, 0xff, 0xff, 0xfc];

    const JAVA_SLOTS: [(&str, usize, usize); 38] = [
        ("UNDER", 0, 0),
        ("REAR", 1, 8),
        ("LEAR", 2, 9),
        ("NECK", 3, 4),
        ("RFINGER", 4, 13),
        ("LFINGER", 5, 14),
        ("HEAD", 6, 1),
        ("RHAND", 7, 5),
        ("LHAND", 8, 7),
        ("GLOVES", 9, 10),
        ("CHEST", 10, 6),
        ("LEGS", 11, 11),
        ("FEET", 12, 12),
        ("CLOAK", 13, 28),
        ("LRHAND", 14, 5),
        ("HAIR", 15, 2),
        ("HAIR2", 16, 3),
        ("RBRACELET", 17, 16),
        ("LBRACELET", 18, 15),
        ("AGATHION1", 19, 17),
        ("AGATHION2", 20, 18),
        ("AGATHION3", 21, 19),
        ("AGATHION4", 22, 20),
        ("AGATHION5", 23, 21),
        ("DECO1", 24, 22),
        ("DECO2", 25, 23),
        ("DECO3", 26, 24),
        ("DECO4", 27, 25),
        ("DECO5", 28, 26),
        ("DECO6", 29, 27),
        ("BELT", 30, 29),
        ("BROOCH", 31, 30),
        ("BROOCH_JEWEL", 32, 31),
        ("BROOCH_JEWEL2", 33, 32),
        ("BROOCH_JEWEL3", 34, 33),
        ("BROOCH_JEWEL4", 35, 34),
        ("BROOCH_JEWEL5", 36, 35),
        ("BROOCH_JEWEL6", 37, 36),
    ];

    const JAVA_EQUIP_BLOCKS: [(i32, i32); 38] = [
        (1000, 2000),
        (1008, 2008),
        (1009, 2009),
        (1004, 2004),
        (1013, 2013),
        (1014, 2014),
        (1001, 2001),
        (1005, 2005),
        (1007, 2007),
        (1010, 2010),
        (1006, 2006),
        (1011, 2011),
        (1012, 2012),
        (1028, 2028),
        (1005, 2005),
        (1002, 2002),
        (1003, 2003),
        (1016, 2016),
        (1015, 2015),
        (1017, 2017),
        (1018, 2018),
        (1019, 2019),
        (1020, 2020),
        (1021, 2021),
        (1022, 2022),
        (1023, 2023),
        (1024, 2024),
        (1025, 2025),
        (1026, 2026),
        (1027, 2027),
        (1029, 2029),
        (1030, 2030),
        (1031, 2031),
        (1032, 2032),
        (1033, 2033),
        (1034, 2034),
        (1035, 2035),
        (1036, 2036),
    ];

    fn paperdoll_row(
        paperdoll_slot: i32,
        object_id: i32,
        item_id: i32,
    ) -> data::model::char_data::ItemRow {
        data::model::char_data::ItemRow {
            object_id,
            item_id,
            count: 1,
            enchant_level: 0,
            loc: "PAPERDOLL".to_string(),
            loc_data: paperdoll_slot,
            custom_type1: 0,
            custom_type2: 0,
            mana_left: -1,
            time: 0,
            augment_mineral: 0,
            augment_option1: 0,
            augment_option2: 0,
            ensoul_options: [0; 2],
            ensoul_special_option: 0,
            appearance: ItemAppearance::default(),
            attributes: ItemAttributes::default(),
        }
    }

    #[test]
    fn inventory_slot_order_matches_java() {
        assert_eq!(InventorySlot::VALUES.len(), JAVA_SLOTS.len());
        for (slot, &(name, bit, paperdoll)) in InventorySlot::VALUES.iter().zip(JAVA_SLOTS.iter()) {
            assert_eq!(slot.mask(), bit, "{name}: mask bit");
            assert_eq!(
                slot.slot() as usize,
                paperdoll,
                "{name}: backing paperdoll slot"
            );
        }
        assert_eq!(
            masks::build_mask::<5>(
                InventorySlot::VALUES
                    .iter()
                    .map(data::enums::InventorySlot::mask)
            ),
            JAVA_MASK_ALL_SLOTS,
            "all-slots mask bytes"
        );
    }

    #[test]
    fn ex_user_info_equip_slot_matches_java_golden() {
        let rows: Vec<_> = (0..data::model::inventory::PAPERDOLL_TOTAL_SLOTS.to_i32())
            .map(|i| paperdoll_row(i, 1000 + i, 2000 + i))
            .collect();
        let inv = Inventory::from_rows(&rows);

        let bytes = ex_user_info_equip_slot(3001, &inv, &AppearanceData::default(), 0, None);

        // Header: 1 (EX) + 2 (sub) + 4 (object id) + 2 (component count).
        assert_eq!(
            i16::from_le_bytes([bytes[7], bytes[8]]),
            38,
            "component count"
        );
        assert_eq!(&bytes[9..14], &JAVA_MASK_ALL_SLOTS, "mask bytes");

        // 38 blocks of 22 bytes: len(2) + obj(4) + item(4) + aug1(4) + aug2(4) + visual(4).
        let mut offset = 14usize;
        for (i, &(exp_obj, exp_item)) in JAVA_EQUIP_BLOCKS.iter().enumerate() {
            let block_len = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
            let obj = i32::from_le_bytes(bytes[offset + 2..offset + 6].try_into().unwrap());
            let item = i32::from_le_bytes(bytes[offset + 6..offset + 10].try_into().unwrap());
            assert_eq!(block_len, 22, "block {i} length");
            assert_eq!(
                (obj, item),
                (exp_obj, exp_item),
                "block {i} ({})",
                JAVA_SLOTS[i].0
            );
            offset += usize::try_from(block_len).unwrap();
        }
        assert_eq!(offset, bytes.len(), "no trailing bytes");
    }

    #[test]
    fn an_item_row_carries_the_type2_and_body_part_of_its_kind() {
        use std::fmt::Write as _;

        let cases = [
            ("Armor", "rear;lear", 2, 0x06),
            ("Armor", "rfinger;lfinger", 2, 0x30),
            ("Armor", "neck", 2, 0x08),
            ("Armor", "chest", 1, 0x400),
            ("Weapon", "rhand", 0, 0x80),
        ];
        let root = std::env::temp_dir().join(format!("l2r-item-row-{}", std::process::id()));
        let dir = root.join(item_data::ITEMS_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let mut items = String::new();
        for ((kind, part, ..), id) in cases.iter().zip(9000..) {
            let _ = write!(
                items,
                r#"<item id="{id}" name="{part}" type="{kind}"><set name="bodypart" val="{part}"/></item>"#
            );
        }
        std::fs::write(dir.join("items.xml"), format!("<list>{items}</list>")).unwrap();
        let catalog = ItemData::load_from(&format!("{}/", root.display()));
        std::fs::remove_dir_all(&root).unwrap();

        for ((_, part, type2, slot), id) in cases.into_iter().zip(9000..) {
            let item = ItemInstance::detached(5000, id, 1, 0);
            let mut w = PacketWriter::new();
            write_item_entry(&mut w, &item, catalog.get(id).expect(part), true);
            let bytes = w.into_bytes();
            // Layout (byte offsets): mask@0(1) obj@1(4) item@5(4) T1@9(1)
            // count@10(8) type2@18(1) ct1@19(1) equipped@20(2) bodypart@22(8) ...
            assert_eq!(bytes[18], type2, "{part}: type2");
            let written = i64::from_le_bytes(bytes[22..30].try_into().unwrap());
            assert_eq!(written, slot, "{part}: body part");
        }
    }
}
