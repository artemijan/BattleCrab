//! The enter-world packet burst (`EnterWorld.runImpl`). Inventory is real as
//! of G5, skills as of G6, shortcuts/macros as of G9.6, friends as of G10,
//! quest lists as of G11, hennas as of G16 and mail as of G30 (those builders
//! live in `server_packets.rs`, `game_loop::character::henna` and `game_loop::mail`);
//! stat/position/action/item packets carry real values.
//!
//! Opcodes: plain packets use a single-byte id; extended packets use `0xFE` +
//! a 2-byte little-endian sub-opcode.

use commons::network::PacketWriter;

use crate::masks;
use data::GameData;
use data::enums::InventorySlot;
use data::item_data::template::ItemTemplate;
use data::model::Player;
use data::model::inventory::ItemInstance;
use data::model::inventory::total_load;

const EX: u8 = 0xFE;

fn ex(sub: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(sub);
    w
}

/// `ItemListType.AUGMENT_BONUS` — the item carries two augmentation options.
const ITEM_MASK_AUGMENT_BONUS: u8 = 0x01;
/// `ItemListType.ELEMENTAL_ATTRIBUTE` — the item carries attributes.
const ITEM_MASK_ELEMENTAL_ATTRIBUTE: u8 = 0x02;
/// `ItemListType.ENCHANT_EFFECT` — the item has enchant options at its level.
const ITEM_MASK_ENCHANT_EFFECT: u8 = 0x04;
/// `ItemListType.VISUAL_ID` — the item has been restyled.
const ITEM_MASK_VISUAL_ID: u8 = 0x08;
/// `ItemListType.SOUL_CRYSTAL` — the item carries soul crystal options.
const ITEM_MASK_SOUL_CRYSTAL: u8 = 0x10;

/// `ItemInfo`'s attribute fields in `writeItemElemental` order: the attack
/// attribute's client id (-2 for none) and power, then the six defences.
pub fn item_elementals(item: &ItemInstance, template: &ItemTemplate) -> [i16; 8] {
    let attack = data::model::attributes::attack_attribute(item, template);
    let mut out = [
        attack.map_or(-2, |(el, _)| el.index() as i16),
        attack.map_or(0, |(_, v)| v as i16),
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    for el in data::model::stats::Element::ALL {
        out[2 + el.index()] = data::model::attributes::defence_attribute(item, template, el) as i16;
    }
    out
}

/// `AbstractItemPacket.writeItem` (protocol 140), shared by `ItemList`,
/// `InventoryUpdate` and every store/trade/warehouse list: mask, object id,
/// item id, T1, count, type2, customType1, equipped, body part, enchant level,
/// customType2, mana, time, available, two protocol-140 zero bytes, then the
/// masked blocks. A row with no player owner (a detached or clan-held item):
/// available, and the stored visual id.
pub fn write_item_entry(
    w: &mut PacketWriter,
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
) {
    write_item_row(w, item, template, equipped, &OwnerRows::default());
}

/// The two answers an `Item` row asks of the item's owning player
/// (`Item.asPlayer()`), which the packet builders cannot compute without the
/// world: the caller fills it with
/// `game_loop::items::conditions::owner_rows`. Both lists are empty in the
/// common case.
#[derive(Debug, Default, Clone)]
pub struct OwnerRows {
    /// Object ids whose `Item.isAvailable()` is false: the item's `<cond>`
    /// blocks fail on the owner, and the client draws the row red.
    pub unavailable: Vec<i32>,
    /// Object ids whose `Item.getVisualId()` is 0: the FIXED appearance stone
    /// that set the look excludes the owner's race.
    pub hidden_visuals: Vec<i32>,
}

impl OwnerRows {
    pub fn is_available(&self, object_id: i32) -> bool {
        !self.unavailable.contains(&object_id)
    }

    /// `getVisualId()` for `item`.
    pub fn visual_id(&self, item: &ItemInstance) -> i32 {
        if self.hidden_visuals.contains(&item.object_id) {
            0
        } else {
            item.appearance.visual_id
        }
    }
}

/// [`write_item_entry`] with the owner's answers ([`OwnerRows`]): the
/// "available" byte and the visual id.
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
    // T1: `isQuestItem() || equipped ? 0xFF : getLocation()` — the location
    // is `Item._locData`, the grid slot the client saved with
    // `RequestSaveInventoryOrder` (`writeByte`: its low byte).
    w.write_u8(if equipped || template.is_quest_item {
        0xFF
    } else {
        item.loc_data as u8
    });
    w.write_i64(item.count);
    w.write_u8(template.type2 as u8);
    w.write_u8(item.custom_type1 as u8);
    w.write_i16(equipped as i16);
    w.write_i64(template.body_part);
    w.write_u8(item.enchant_level as u8);
    w.write_u8(item.custom_type2 as u8);
    w.write_i32(item.mana_left);
    // `ItemInfo.getTime()`: `_time > 0 ? _time : _visualExpiration > 0 ?
    // _visualExpiration : -9999`, so a timed restyle shows its seconds left
    // where the item has none of its own left.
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
        visual_left as i32
    } else {
        -9999
    });
    w.write_u8(u8::from(available)); // `isAvailable()`: 0 draws it red
    w.write_i16(0); // security lock state: the client's `SecurityLock` (unsupported)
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
        // `writeItemEnsoulOptions`: each list is Java's non-null entries in
        // slot order, so an empty slot is skipped rather than written as 0.
        let regular: Vec<i32> = item
            .ensoul_options
            .into_iter()
            .filter(|&id| id != 0)
            .collect();
        w.write_u8(regular.len() as u8);
        for id in regular {
            w.write_i32(id);
        }
        let special = item.ensoul_special_option;
        w.write_u8(u8::from(special != 0));
        if special != 0 {
            w.write_i32(special);
        }
    }
}

/// Every inventory item paired with its template, dropping ids with no
/// template row. The four item-list packets (`ItemList`, `GMViewItemList`,
/// `ExQuestItemList`, `PetItemList`) all start here and differ only in the
/// quest-item filter they layer on top.
pub(crate) fn templated_items<'a>(
    inventory: &'a data::model::inventory::Inventory,
    data: &'a GameData,
) -> impl Iterator<Item = (&'a ItemInstance, &'a ItemTemplate)> {
    inventory
        .items()
        .iter()
        .filter_map(|item| data.item_data.get(item.item_id).map(|t| (item, t)))
}

// ---- plain packets ----

/// `ItemList` (0x11), protocol 140: Java sends it twice, `send_type` 1 (the
/// header: no items) and then 2 (the items). Quest items go in
/// `ExQuestItemList` instead. `owner` is the inventory owner's
/// [`OwnerRows`].
pub fn item_list(
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    send_type: u8,
    owner: &OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data)
        .filter(|(_, t)| !t.is_quest_item)
        .collect();

    let mut w = PacketWriter::new();
    w.write_u8(0x11);
    if send_type == 2 {
        w.write_u8(send_type);
        w.write_i32(entries.len() as i32);
        w.write_i32(entries.len() as i32);
        for (item, template) in &entries {
            let equipped = inventory.paperdoll_slot_of(item.object_id).is_some();
            write_item_row(&mut w, item, template, equipped, owner);
        }
    } else {
        w.write_u8(1);
        w.write_i32(0);
        w.write_i32(entries.len() as i32);
    }
    write_inventory_block(&mut w, inventory);
    w.into_bytes()
}

/// `GMViewItemList` (0x9A) — a GM's view of a player's or pet's inventory.
/// Protocol 140 sends it as `send_type` 1 (owner name and inventory limit) and
/// 2 (the item count again); both carry the items, with no quest-item filter.
/// `owner` is the owner's [`OwnerRows`] (a pet's bag passes none: Java's
/// `isAvailable()` is true at the `PET` location, and `asPlayer()` is null).
pub fn gm_view_item_list(
    send_type: u8,
    name: &str,
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    inventory_limit: i32,
    owner: &OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data).collect();
    let mut w = PacketWriter::new();
    w.write_u8(0x9A);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(entries.len() as i32);
    } else {
        w.write_string(name);
        w.write_i32(inventory_limit);
    }
    w.write_i32(entries.len() as i32);
    for (item, template) in &entries {
        let equipped = inventory.paperdoll_slot_of(item.object_id).is_some();
        write_item_row(&mut w, item, template, equipped, owner);
    }
    w.into_bytes()
}

/// `InventoryUpdate` (0x21) from [`ItemChange`](data::model::inventory::ItemChange)s — the one builder every
/// inventory delta goes through. The change type is the variant (1 = added,
/// 2 = modified, 3 = removed), decided where the mutation happened; Java picks
/// the same way in `PlayerInventory.addItem`:
///
/// ```java
/// if (item.isStackable() && (item.getCount() > count)) playerIU.addModifiedItem(item);
/// else                                                 playerIU.addNewItem(item);
/// ```
///
/// and the add/modify distinction is load-bearing — type 1 tells the client to
/// create the inventory slot, type 2 only refreshes one it already has.
/// `inventory` supplies the equipped flag (an arrow stack still on the
/// paperdoll, an enchant landing on a worn piece); a `Removed` instance is by
/// definition off the paperdoll, and the entry falls back to unequipped when
/// the owner has no inventory at all. `owner` is the owner's [`OwnerRows`].
pub fn inventory_update_changes(
    data: &GameData,
    inventory: Option<&data::model::inventory::Inventory>,
    changes: &[data::model::inventory::ItemChange],
    owner: &OwnerRows,
) -> Vec<u8> {
    item_changes_packet(0x21, data, inventory, changes, owner)
}

/// `PetInventoryUpdate` (0xB4) — Java's `Pet.destroyItem` /
/// `destroyItemByItemId` / `transferItem` tell the owner what changed in the
/// pet's bag. The same `AbstractInventoryUpdate.writeItems` body as
/// [`inventory_update_changes`]; `inventory` is the pet's, for the worn flag.
/// Every row is available: Java's `isAvailable()` is true for a `PET` item.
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

/// `AbstractInventoryUpdate.writeItems` behind `opcode`.
fn item_changes_packet(
    opcode: u8,
    data: &GameData,
    inventory: Option<&data::model::inventory::Inventory>,
    changes: &[data::model::inventory::ItemChange],
    owner: &OwnerRows,
) -> Vec<u8> {
    use data::model::inventory::ItemChange;
    let mut w = PacketWriter::new();
    // A change whose template is missing is skipped, so count what is
    // actually written. Java keys the entries by object id
    // (`_items.put(objectId, …)`), so a second change of one item replaces
    // the first rather than adding a row.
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
    // Protocol 140: `byte 0, int 0, int n` in place of the `short n`.
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(entries.len() as i32);
    for (kind, item, template) in entries {
        let equipped = kind != 3
            && inventory.is_some_and(|inv| inv.paperdoll_slot_of(item.object_id).is_some());
        w.write_i16(kind);
        write_item_row(&mut w, item, template, equipped, owner);
    }
    w.into_bytes()
}

/// `SkillList` (0x5F), one entry per known skill (Java `Player.sendSkillList`
/// via `SkillList.addSkill`): passive flag, level, sub-level, id, reuse-delay
/// group (`Skill.reuseDelayGroup`, -1 when ungrouped), disabled (a clan
/// skill while the clan's reputation is negative), enchantable; toggles last.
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

/// One row of `Player.getSkillList()` as the skill packets write it
/// (`SkillList`, `GMViewSkillInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillListRow {
    pub id: i32,
    pub level: i32,
    /// The enchant sub-level, or an item grant's `subLevel`.
    pub sub_level: i32,
    pub passive: bool,
    pub reuse_delay_group: i32,
    /// A clan skill while the clan's reputation is below 0.
    pub disabled: bool,
    /// `skill.isEnchantable()`: the skill has an enchant route.
    pub enchantable: bool,
}

/// `Player.getSkillList()`: the rows of [`skill_list`], in its order.
pub fn skill_list_rows(
    skills: &data::model::components::skills::SkillBook,
    enchants: &data::model::components::skills::SkillEnchants,
    clan_skills: &data::model::components::skills::ClanSkills,
    option_skills: &data::model::components::skills::OptionSkills,
    clan_reputation_negative: bool,
    data: &GameData,
) -> Vec<SkillListRow> {
    // Java `sendSkillList` writes the player's own skills *and* everything it
    // added transiently with `addSkill(…, false)` — clan skills and the augment
    // options' active skills — in one list. Merge so an id present in more than
    // one source isn't double-written; the player's own level wins.
    let mut merged: rustc_hash::FxHashMap<i32, i32> = skills.0.clone();
    for (&id, &lvl) in &clan_skills.0 {
        merged.entry(id).or_insert(lvl);
    }
    for (&id, &lvl) in &option_skills.0 {
        merged.entry(id).or_insert(lvl);
    }
    // `Player.getSkillList`: a `blockActionUseSkill` skill, an alchemy skill
    // (`ExAlchemySkillList` shows those), or one with `displayInList` false,
    // stays off the list.
    merged.retain(|&id, &mut lvl| {
        !data.skill_trees.is_alchemy_skill(id, lvl)
            && data
                .skill_data
                .get(id, lvl)
                .is_none_or(|s| !s.block_action_use_skill && s.display_in_list)
    });
    // `_skills.sort(comparing(isToggle))`: toggles go last. Java's sort is
    // stable over `getAllSkills()`'s hash order; the id breaks ties here so the
    // list does not change order from one send to the next.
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
            // The enchant sub-level (1001–3020) — how the client shows the
            // +N — or, for an item grant the book does not hold, the item
            // line's `subLevel` (a talisman's variant).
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

/// `SkillList` (0x5F) from [`skill_list_rows`].
pub fn skill_list_from_rows(rows: &[SkillListRow]) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x5F);
    w.write_i32(rows.len() as i32);
    for row in rows {
        w.write_i32(row.passive as i32);
        w.write_i16(row.level as i16);
        w.write_i16(row.sub_level as i16);
        w.write_i32(row.id);
        w.write_i32(row.reuse_delay_group);
        w.write_u8(row.disabled as u8);
        w.write_u8(row.enchantable as u8);
    }
    // `_lastLearnedSkillId`: 0 unless `sendSkillList(id)` set it (the learn
    // path patches this int).
    w.write_i32(0);
    w.into_bytes()
}

/// `OnEventTrigger` (0xCF) — toggle a client-side emitter (bridges, castle
/// gates FX, …). `//event_trigger`'s payload.
pub fn event_trigger(emitter_id: i32, enabled: bool) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xCF);
    w.write_i32(emitter_id);
    w.write_u8(enabled as u8);
    w.into_bytes()
}

/// `ExChangeNpcState` (0xFE 0xBF) — an NPC's display-effect state
/// (`//set_displayeffect`).
pub fn ex_change_npc_state(object_id: i32, state: i32) -> Vec<u8> {
    let mut w = ex(0xBF);
    w.write_i32(object_id);
    w.write_i32(state);
    w.into_bytes()
}

/// `ExStartScenePlayer` (0xFE 0x9A) — play a client cinematic
/// (`//playmovie`; `game_loop::admin::effects` holds the `MovieHolder`
/// bookkeeping — the `InMovie` state, the end notice and the escape vote).
pub fn ex_start_scene_player(movie_id: i32) -> Vec<u8> {
    let mut w = ex(0x9A);
    w.write_i32(movie_id);
    w.into_bytes()
}

/// `ExStopScenePlayer` (0xFE 0xE7) — end the cinematic `movie_id` early
/// (Java `Player.stopMovie`, reached from the escape vote).
pub fn ex_stop_scene_player(movie_id: i32) -> Vec<u8> {
    let mut w = ex(0xE7);
    w.write_i32(movie_id);
    w.into_bytes()
}

/// `ExEnchantSkillInfo` (0xFE 0x2A) — the routes a skill can enchant into
/// (PLAN_G19_SKILL_ENCHANT.md). Java's per-route entry math ported verbatim,
/// including the `min(subLevel + 1, route + MAX_ENCHANT − 1)` clamp against
/// the cost-table size (30) rather than the route's real 20-step span.
pub fn ex_enchant_skill_info(
    skill_id: i32,
    level: i32,
    sub: i32,
    current_sub: i32,
    route_starts: &[i32],
    max_enchant: i32,
) -> Vec<u8> {
    let mut w = ex(0x2A);
    w.write_i32(skill_id);
    w.write_i16(level as i16);
    w.write_i16(sub as i16);
    w.write_i32(((sub % 1000) != max_enchant) as i32);
    w.write_i32((sub > 1000) as i32);
    w.write_i32(route_starts.len() as i32);
    for &route in route_starts {
        let route_id = route / 1000;
        let current_route_id = sub / 1000;
        let sub_level = if current_sub > 0 {
            route + (current_sub % 1000) - 1
        } else {
            route
        };
        w.write_i16(level as i16);
        w.write_i16(if current_route_id != route_id {
            sub_level as i16
        } else {
            (sub_level + 1).min(route + (max_enchant - 1)) as i16
        });
    }
    w.into_bytes()
}

/// `ExEnchantSkillInfoDetail` (0xFE 0x5F) — one step's SP/chance/item cost.
/// `cost` is `(sp, chance, items)` off the step's `EnchantSkillGroups` row;
/// Java writes the four header fields alone when the row does not exist.
pub fn ex_enchant_skill_info_detail(
    enchant_type: i32,
    skill_id: i32,
    level: i32,
    sub: i32,
    cost: Option<(i64, i32, &[(i32, i64)])>,
) -> Vec<u8> {
    let mut w = ex(0x5F);
    w.write_i32(enchant_type);
    w.write_i32(skill_id);
    w.write_i16(level as i16);
    w.write_i16(sub as i16);
    if let Some((sp, chance, items)) = cost {
        w.write_i64(sp);
        w.write_i32(chance);
        w.write_i32(items.len() as i32);
        for &(id, count) in items {
            w.write_i32(id);
            w.write_i32(count as i32);
        }
    }
    w.into_bytes()
}

/// `ExEnchantSkillResult` (0xFE 0xA8).
pub fn ex_enchant_skill_result(success: bool) -> Vec<u8> {
    let mut w = ex(0xA8);
    w.write_i32(success as i32);
    w.into_bytes()
}

/// `AcquireSkillList` (0x90, protocol 140) — `getAvailableSkills` followed by
/// `getNextAvailableSkills`, or nothing while transformed. Per entry: int
/// level, the dual-class level, whether the skill is new to the player, the
/// required items, and the `<removeSkill>` entries the player knows.
///
/// Java's set order is unspecified; this keeps the tree's. An Ertheia counts
/// as awakened only on the dual class. The `isSubclassLocked` skip has
/// nothing to guard: a class switch finishes within one tick.
pub fn acquire_skill_list(
    p: &Player,
    skills: &data::model::components::skills::SkillBook,
    // `hasReplacedSkill`: an original a `ReplaceSkillBySkill` swapped out is
    // not offered again.
    replaced: Option<&data::model::components::skills::ReplacedSkills>,
    data: &GameData,
    // `Config.PLAYER_MAXIMUM_LEVEL` (already `+ 1`).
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
    let mut w = PacketWriter::new();
    w.write_u8(crate::server_packets::opcodes::ACQUIRE_SKILL_LIST);
    w.write_i16(learnable.len() as i16);
    for s in &learnable {
        w.write_i32(s.skill_id);
        w.write_i32(s.skill_level);
        w.write_i64(s.level_up_sp);
        w.write_u8(s.get_level as u8);
        w.write_u8(s.get_dual_class_level as u8);
        w.write_u8(!skills.0.contains_key(&s.skill_id) as u8); // new skill
        // `getRequiredItems()` — the books the client lists beside the skill.
        // Java writes them unconditionally here (unlike `AcquireSkillInfo`, which
        // drops Divine Inspiration's when `DivineInspirationSpBookNeeded` is
        // off), so they go out verbatim even on a dist that waives the cost.
        w.write_u8(s.required_items.len() as u8);
        for &(item_id, count) in &s.required_items {
            w.write_i32(item_id);
            w.write_i64(count);
        }
        // The `<removeSkill>` entries the player knows, with their level.
        let removed: Vec<(i32, i32)> = s
            .remove_skills
            .iter()
            .filter_map(|&(id, _)| skills.0.get(&id).map(|&lvl| (id, lvl)))
            .collect();
        w.write_u8(removed.len() as u8);
        for (id, lvl) in removed {
            w.write_i32(id);
            w.write_i32(lvl);
        }
    }
    w.into_bytes()
}

/// `EtcStatusUpdate` (0xF9). Death-penalty is still 0 (not modeled);
/// `charges` (G19, `Player.charges` — the Force resource), `souls`
/// (`Player.souls`), the weight penalty (`refresh_weight_penalty`) and the weapon/armor grade-penalty
/// bytes (`refresh_expertise_penalty`) all carry real state.
pub fn etc_status_update(
    charges: i32,
    souls: i32,
    weight_penalty: i32,
    weapon_grade_penalty: i32,
    armor_grade_penalty: i32,
    mask: u8,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xF9);
    w.write_u8(charges as u8);
    w.write_i32(weight_penalty); // 0-4, drives the overweight icon
    w.write_u8(weapon_grade_penalty as u8); // weapon grade penalty [1-4]
    w.write_u8(armor_grade_penalty as u8); // armor grade penalty [1-4]
    w.write_u8(0); // death penalty
    w.write_u8(souls as u8);
    // Mask (Java `EtcStatusUpdate._mask`): bit 0x01 = message-refusal / silence
    // / chat-ban, 0x02 = danger area, 0x04 = charm of courage.
    w.write_u8(mask);
    w.into_bytes()
}

/// `QuestList` (0x86): every STARTED quest as `(id, condBitSet)` plus the
/// 128-byte one-time mask of COMPLETED quests (Java packs `id % 10000` into
/// it, skipping the 256..10255 and >11023 id ranges that don't fit the
/// client's table). `id_of` is the quest registry's name → id lookup.
pub fn quest_list(
    quests: &data::model::components::social::Quests,
    id_of: impl Fn(&str) -> Option<i32>,
) -> Vec<u8> {
    let mut active: Vec<(i32, i32)> = Vec::new();
    let mut one_time_mask = [0u8; 128];
    // `getAllQuestStates()` walks a `ConcurrentSkipListMap` keyed by
    // `String.CASE_INSENSITIVE_ORDER`: the started quests go out in that
    // name order (the quest names are ASCII).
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
            one_time_mask[(quest_id % 10000) as usize / 8] |= 1 << (quest_id % 8);
        }
    }
    let mut w = PacketWriter::new();
    w.write_u8(0x86);
    w.write_i16(active.len() as i16);
    for (id, cond) in active {
        w.write_i32(id);
        w.write_i32(cond);
    }
    w.write_bytes(&one_time_mask);
    w.into_bytes()
}

/// `AbnormalStatusUpdate` (0x85): one entry per active buff (Java
/// `BuffInfo` list) — display id/level/sub-level, `AbnormalType` client id,
/// remaining seconds. `now_tick` is `world.tick` (10 ticks/s) so the
/// remaining time can be derived from each buff's `expires_at_tick`.
///
/// Not Java's: while a cancel keeps some of the buffs `suppressed`, they
/// follow as a second list of the same shape, whose time is the seconds until
/// the buff works again. A client that does not know it stops reading before.
pub fn abnormal_status_update(
    buffs: &data::model::components::skills::Buffs,
    suppressed: &[data::model::components::skills::SuppressedBuff],
    now_tick: u64,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x85);
    // Passive stand-ins (grade penalties) drive stats but never show as an
    // abnormal icon — Java adds them via `addSkill`, not the effect list.
    // `displayed` is Java's `isDisplayedForEffected()` gate on the same loop:
    // a self-continuous skill's debuff is felt but never shown. A healing
    // potion goes to the short-buff slot instead (`AbnormalStatusUpdate.addSkill`).
    let shown = buffs.0.iter().filter(|b| b.on_buff_bar());
    w.write_i16(shown.clone().count() as i16);
    for buff in shown {
        // Permanent (toggle / 0-`abnormalTime`) buffs carry a `u64::MAX`
        // sentinel expiry → Java's `-1` "infinite" duration.
        // The same entry `PartySpelled` writes: display id/level, sub-level,
        // the abnormal type as an int and `writeOptionalInt(time)` — so a
        // buff over 32 767 s keeps its real duration instead of wrapping.
        // `skill.getSubLevel()`, and `isAura() || isToggle() ? -1 : getTime()`
        // (a toggle already reads -1: it lands permanent).
        write_spelled_buff(&mut w, buff, now_tick, buff.sub_level, buff.aura);
    }
    let held = suppressed.iter().filter(|s| s.buff.on_buff_bar());
    if held.clone().next().is_some() {
        w.write_i16(held.clone().count() as i16);
        for s in held {
            w.write_i32(s.buff.skill_id);
            w.write_i16(s.buff.skill_level as i16);
            w.write_i16(s.buff.sub_level as i16);
            w.write_i32(s.buff.abnormal_type_client_id);
            write_optional_int(&mut w, s.secs_left(now_tick));
        }
    }
    w.into_bytes()
}

/// `ExAbnormalStatusUpdateFromTarget` (0xFE:0xE6): the buff/debuff row shown in
/// the *target window* — sent to every player who has `object_id` selected when
/// its effects change (Java `EffectList.updateEffectIcons` → the status
/// listeners). Java takes every in-use entry of `getEffects()` (the active
/// list — passives live apart) except toggles: unlike the self bar there is
/// no `isDisplayedForEffected` gate. A permanent entry reads `-1` seconds
/// (`getTime()`), and the effector id feeds the "cast by" tooltip.
pub fn ex_abnormal_status_update_from_target(
    object_id: i32,
    buffs: &data::model::components::skills::Buffs,
    skill_data: &data::SkillData,
    now_tick: u64,
) -> Vec<u8> {
    use data::model::skill::target::OperateType;
    let mut w = ex(0xE6);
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
    w.write_i16(shown.len() as i16);
    for buff in shown {
        w.write_i32(buff.skill_id); // displayId
        w.write_i16(buff.skill_level as i16); // displayLevel
        w.write_i16(buff.sub_level as i16); // subLevel
        w.write_i16(buff.abnormal_type_client_id as i16); // abnormalType (short here)
        // `writeOptionalInt(skill.isAura() ? -1 : info.getTime())`.
        let time = if buff.aura {
            -1
        } else {
            buff.remaining_secs(now_tick)
        };
        write_optional_int(&mut w, time);
        w.write_i32(buff.effector_oid); // effectorObjectId
    }
    w.into_bytes()
}

/// One `BuffInfo` row of `AbnormalStatusUpdate`, `ExOlympiadSpelledInfo` and
/// `PartySpelled`: display id, display level, sub-level, the `AbnormalType`
/// client id and `writeOptionalInt(time)`.
///
/// `sub_level` is what the row writes there (`AbnormalStatusUpdate` the
/// skill's, the other two 0); `aura_untimed` turns an aura's time into -1
/// (`PartySpelled` alone does not).
pub(crate) fn write_spelled_buff(
    w: &mut PacketWriter,
    buff: &data::model::skill::active_buff::ActiveBuff,
    now_tick: u64,
    sub_level: i32,
    aura_untimed: bool,
) {
    w.write_i32(buff.skill_id);
    w.write_i16(buff.skill_level as i16);
    w.write_i16(sub_level as i16);
    w.write_i32(buff.abnormal_type_client_id);
    let time = if aura_untimed && buff.aura {
        -1
    } else {
        buff.remaining_secs(now_tick)
    };
    write_optional_int(w, time);
}

/// Java `ServerPacket.writeOptionalInt`: a value below `Short.MAX_VALUE` is one
/// short; otherwise a `Short.MAX_VALUE` marker short followed by the full int.
pub(crate) fn write_optional_int(w: &mut PacketWriter, value: i32) {
    if value >= i16::MAX as i32 {
        w.write_i16(i16::MAX);
        w.write_i32(value);
    } else {
        w.write_i16(value as i16);
    }
}

/// `MoveToLocation` (0x2F): destination == current position (Java sends this on
/// enter so the client fixes the character's position).
pub fn move_to_location(object_id: i32, pos: &data::model::components::space::Position) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x2F);
    w.write_i32(object_id);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.write_i32(pos.x);
    w.write_i32(pos.y);
    w.write_i32(pos.z);
    w.into_bytes()
}

/// `SystemMessage` (0x62) with no parameters (e.g. the welcome message id 34).
pub fn system_message(message_id: i16) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x62);
    w.write_i16(message_id);
    w.write_u8(0); // parameter count
    w.into_bytes()
}

/// System message id `WELCOME_TO_THE_WORLD_OF_LINEAGE_II`.
pub const SM_WELCOME: i16 = 34;

// ---- extended packets ----

/// `ExVitalityEffectInfo` (0x118) — the vitality gauge's tooltip block, sent
/// on enter-world when `EnableVitality`.
///
/// `bonus` is Java's `(int) player.getStat().getVitalityExpBonus() * 100` —
/// the cast binds tighter than the multiply, so the *truncated* multiplier is
/// what gets scaled (×2.0 → 200; a hypothetical ×2.5 would also send 200, not
/// 250). Faithful to Java, quirk included.
pub fn ex_vitality_effect_info(p: &Player, bonus: f64, items_used: i32, max_items: i32) -> Vec<u8> {
    let mut w = ex(0x118);
    w.write_i32(p.vitality_points);
    w.write_i32((bonus as i32) * 100);
    w.write_i16(0); // vitality additional bonus in % (Java hard-codes 0)
    w.write_i16((max_items - items_used).max(0) as i16);
    w.write_i16(max_items as i16);
    w.into_bytes()
}

/// `ExVitalityPointInfo` (0xA1) — the running pool, pushed whenever it moves
/// (`PlayerStat.setVitalityPoints`).
pub fn ex_vitality_point_info(points: i32) -> Vec<u8> {
    let mut w = ex(0xA1);
    w.write_i32(points);
    w.into_bytes()
}

/// `ExGetBookMarkInfoPacket` (0x85) — the My Teleports window: the slot
/// count, then every saved location in id order.
pub fn ex_get_bookmark_info(player: &data::model::Player) -> Vec<u8> {
    let mut w = ex(0x85);
    w.write_i32(0); // dummy
    w.write_i32(player.bookmark_slot);
    w.write_i32(player.bookmarks.len() as i32);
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

/// `AbstractItemPacket.writeInventoryBlock`: the transformation's item block,
/// or an empty count.
fn write_inventory_block(w: &mut PacketWriter, inventory: &data::model::inventory::Inventory) {
    match inventory.block() {
        Some((mode, ids)) => {
            w.write_i16(ids.len() as i16);
            w.write_u8(mode.client_id());
            for &id in ids {
                w.write_i32(id);
            }
        }
        None => w.write_i16(0),
    }
}

/// `ExQuestItemList` (0xC7) — the quest-inventory tab, the `is_quest_item`
/// complement of `item_list`. Sent as `send_type` 1 then 2 like `ItemList`,
/// but both carry the items.
pub fn ex_quest_item_list(
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    send_type: u8,
    owner: &OwnerRows,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data)
        .filter(|(_, t)| t.is_quest_item)
        .collect();
    let mut w = ex(0xC7);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(entries.len() as i32);
    } else {
        w.write_i16(0);
    }
    w.write_i32(entries.len() as i32);
    for (item, template) in &entries {
        write_item_row(&mut w, item, template, false, owner);
    }
    write_inventory_block(&mut w, inventory);
    w.into_bytes()
}

/// The four packets of `Player.sendItemList` and the enter-world burst:
/// `ItemList` 1 and 2, then `ExQuestItemList` 1 and 2.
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

/// `ExRpItemLink` (0x6D) — the answer to `RequestExRqItemLink`: the item row
/// behind a shift-clicked chat link, so the client can pop its description
/// window. Java's `ExRpItemLink` is an `AbstractItemPacket` whose entire body
/// is one `writeItem`; `owner` is the owner's [`OwnerRows`].
pub fn ex_rp_item_link(
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
    owner: &OwnerRows,
) -> Vec<u8> {
    let mut w = ex(0x6D);
    write_item_row(&mut w, item, template, equipped, owner);
    w.into_bytes()
}

/// `ExBasicActionList` (0x60) — the default action-bar ids from `ActionData`.
/// Java's `ExBasicActionList.STATIC_PACKET`, which is also what a player gets
/// back when a transform ends.
pub fn ex_basic_action_list(data: &GameData) -> Vec<u8> {
    ex_basic_action_list_ids(data.action_data.action_ids())
}

/// `ExBasicActionList` (0x60) over an explicit id list — a transform's
/// `<actions>` block, sent by Java's `Transform.onTransform` in place of the
/// default bar so the client offers only what that form can do.
pub fn ex_basic_action_list_ids(ids: &[i32]) -> Vec<u8> {
    let mut w = ex(0x60);
    w.write_i32(ids.len() as i32);
    for &id in ids {
        w.write_i32(id);
    }
    w.into_bytes()
}

/// `SubclassInfoType.NO_CHANGES`.
pub const SUBJOB_NO_CHANGES: u8 = 0;
/// `SubclassInfoType.NEW_SLOT_USED`.
pub const SUBJOB_NEW_SLOT_USED: u8 = 1;
/// `SubclassInfoType.CLASS_CHANGED`.
pub const SUBJOB_CLASS_CHANGED: u8 = 2;

/// `ExSubjobInfo` (0xEA) with its `SubclassInfoType`.
pub fn ex_subjob_info(p: &Player, info_type: u8) -> Vec<u8> {
    let mut w = ex(0xEA);
    w.write_u8(info_type);
    w.write_i32(p.class_id);
    w.write_i32(p.race);

    // Java `_subs.add(0, new SubInfo(player))` puts the **base class** first,
    // then one row per subclass — so the count is never 0, even for a
    // character that has never subclassed. It was hard-coded to 0 here, which
    // predates G17 landing subclasses; the client's class list stayed empty.
    //
    // `SubclassType`: 0 = BASECLASS, 1 = DUALCLASS, 2 = SUBCLASS.
    const TYPE_BASECLASS: u8 = 0;
    const TYPE_DUALCLASS: u8 = 1;
    const TYPE_SUBCLASS: u8 = 2;
    w.write_i32(1 + p.subclasses.len() as i32);
    w.write_i32(0); // index 0 — the base class
    w.write_i32(p.base_class_id);
    // `getStat().getBaseLevel()`: the live level while the base class is the
    // active one; the banked slots' levels the same way.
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

/// `ExUserInfoInvenWeight` (0x166) — the client's weight bar: carried over
/// limit. `max_load` comes from `weight::max_load`; it used to be a hard-coded
/// 80000, so the bar was drawn against the wrong denominator for every
/// character regardless of CON.
pub fn ex_user_info_inven_weight(
    object_id: i32,
    inventory: &data::model::inventory::Inventory,
    data: &GameData,
    max_load: i32,
) -> Vec<u8> {
    let load: i64 = total_load(inventory, data);
    let mut w = ex(0x166);
    w.write_i32(object_id);
    w.write_i32(load as i32);
    w.write_i32(max_load);
    w.into_bytes()
}

/// `ExStorageMaxCount` (0x2F) — the capacity figures the client's inventory
/// window reports as "X out of Y available"; without this packet the client
/// never learns a max and shows 0. Every limit is Java's getter: the config
/// base plus the stat bonus alone (`getValue(stat, 0)`), so the `EnlargeSlot`
/// passives (Expand Inventory/Warehouse/Trade/Common/Dwarven Craft) show.
/// The numbers reported here are enforced at their use sites: the warehouse
/// deposit's over-limit reject (`warehouse::handle_deposit`) and both
/// private-store slot caps (`private_store::sell::handle_set_list`/
/// `handle_set_list_buy`).
///
/// The field order is Salvation's: `_inventoryExtraSlots` before
/// `_inventoryQuestItems`. An earlier chronicle's client read them the other
/// way round, and this writer had kept that swap.
pub fn ex_storage_max_count(
    race: i32,
    is_gm: bool,
    cfg: &data::config::CharacterConfig,
    mods: &data::model::components::stats::StatModifiers,
) -> Vec<u8> {
    use data::model::stats::Stat;
    let is_dwarf = race == data::enums::Race::Dwarf as i32;
    // `(int) getStat().getValue(stat, 0)`: the bonus alone, which every Java
    // limit getter adds to its config base.
    let bonus = |stat: Stat| data::model::stat_finalize::finalize(mods, stat, 0.0) as i32;
    let mut w = ex(0x2F);
    // `getInventoryLimit()`.
    w.write_i32(cfg.inventory_limit_for(race, is_gm) + bonus(Stat::InventoryNormal));
    // `getWareHouseLimit()`.
    let warehouse = if is_dwarf {
        cfg.warehouse_slots_dwarf
    } else {
        cfg.warehouse_slots_no_dwarf
    };
    w.write_i32(warehouse + bonus(Stat::StoragePrivate));
    w.write_i32(cfg.freight_slots); // `ALT_FREIGHT_SLOTS`
    w.write_i32(cfg.warehouse_slots_clan); // `WAREHOUSE_SLOTS_CLAN`
    // `getPrivateSellStoreLimit()` / `getPrivateBuyStoreLimit()`: the config
    // slots plus the stat's own value.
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
    w.write_i32(cfg.dwarf_recipe_limit + bonus(Stat::RecipeDwarven)); // dwarf recipe book
    w.write_i32(cfg.common_recipe_limit + bonus(Stat::RecipeCommon)); // common recipe book
    // `_inventoryExtraSlots` then `_inventoryQuestItems`, in that order (they
    // were swapped here, so the client read the quest tab's capacity as the
    // extra-slot count and the other way round).
    w.write_i32(bonus(Stat::InventoryNormal));
    w.write_i32(cfg.inventory_max_quest_items); // quest-items tab capacity
    w.write_i32(40);
    w.write_i32(40);
    w.into_bytes()
}

/// `ExAdenaInvenCount` (0x13E).
pub fn ex_adena_inven_count(inventory: &data::model::inventory::Inventory) -> Vec<u8> {
    let mut w = ex(0x13E);
    w.write_i64(inventory.adena());
    w.write_i16(inventory.items().len() as i16);
    w.into_bytes()
}

/// `ExUserInfoEquipSlot` (0x156) — masked `InventorySlot` components, values
/// read from the real paperdoll. `only` is the paperdoll index of the one
/// slot to send (Java's `addAll=false` plus `addComponentType`); `None` sends
/// all 33.
pub fn ex_user_info_equip_slot(
    object_id: i32,
    inventory: &data::model::inventory::Inventory,
    appearance: &data::appearance_data::AppearanceData,
    race: i32,
    only: Option<usize>,
) -> Vec<u8> {
    let mut w = ex(0x156);
    w.write_i32(object_id);
    w.write_i16(InventorySlot::VALUES.len() as i16);
    let masks = masks::build_mask::<5>(
        InventorySlot::VALUES
            .iter()
            .filter(|s| only.is_none_or(|i| s.slot() as usize == i))
            .map(|s| s.mask()),
    );
    w.write_bytes(&masks);
    for slot in InventorySlot::VALUES {
        // Match Java `writeImpl`: only write a block for slots set in the mask,
        // so the body always follows the mask (no desync if the mask goes partial).
        if !masks::contains_mask(&masks, slot.mask()) {
            continue;
        }
        let pd = slot.slot();
        let augment = inventory.paperdoll_augmentation(pd);
        let object_id_val = inventory.paperdoll_object_id(pd);
        let item_id = inventory.paperdoll_item_id(pd);
        let visual_id = appearance.visual_id(&inventory.paperdoll_appearance(pd), race);
        w.write_i16(22); // block length: 10 + 4 * 3
        w.write_i32(object_id_val);
        w.write_i32(item_id);
        w.write_i32(augment.map_or(0, |(opt1, _)| opt1));
        w.write_i32(augment.map_or(0, |(_, opt2)| opt2));
        w.write_i32(visual_id);
    }
    w.into_bytes()
}

/// `ExRotation` (0xC2).
pub fn ex_rotation(object_id: i32, heading: i32) -> Vec<u8> {
    let mut w = ex(0xC2);
    w.write_i32(object_id);
    w.write_i32(heading);
    w.into_bytes()
}

/// `ExAutoSoulShot` (0x0C).
pub fn ex_auto_soul_shot(item_id: i32, enable: bool, kind: i32) -> Vec<u8> {
    let mut w = ex(0x0C);
    w.write_i32(item_id);
    w.write_i32(enable as i32);
    w.write_i32(kind);
    w.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use data::item_data::kinds::ItemKind;
    use data::item_data::template::ItemTemplate;
    use data::item_data::{self, ItemData};
    use data::model::inventory::Inventory;

    fn earring(id: i32) -> ItemTemplate {
        ItemTemplate {
            item_id: id,
            name: format!("earring{id}"),
            kind: ItemKind::Armor,
            body_part: item_data::SLOT_L_EAR | item_data::SLOT_R_EAR,
            is_stackable: false,
            is_quest_item: false,
            ..ItemTemplate::for_test()
        }
    }

    #[test]
    fn ex_user_info_equip_slot_reports_both_ear_slots() {
        let catalog = ItemData::from_templates(vec![earring(501), earring(502)]);
        let mut inv = Inventory::new();
        inv.add_item(&catalog, 100, 501, 1);
        inv.add_item(&catalog, 101, 502, 1);
        inv.equip_item(
            &catalog,
            100,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
        inv.equip_item(
            &catalog,
            101,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );

        let bytes = ex_user_info_equip_slot(3001, &inv, &Default::default(), 0, None);
        // ex(0x156): 1 (EX) + 2 (sub) = 3; + 4 (object id) + 2 (slot count) + 5 (mask) = 14.
        let mut offset = 14usize;
        let mut found_rear = None;
        let mut found_lear = None;
        for slot in InventorySlot::VALUES {
            let block_len = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as usize;
            let obj_id = i32::from_le_bytes(bytes[offset + 2..offset + 6].try_into().unwrap());
            let item_id = i32::from_le_bytes(bytes[offset + 6..offset + 10].try_into().unwrap());
            match slot {
                InventorySlot::REar => found_rear = Some((obj_id, item_id)),
                InventorySlot::LEar => found_lear = Some((obj_id, item_id)),
                _ => {}
            }
            offset += block_len;
        }
        assert_eq!(
            offset,
            bytes.len(),
            "block lengths must account for every byte written"
        );
        assert_eq!(
            found_lear,
            Some((100, 501)),
            "first earring fills LEar (equip_item fills left first)"
        );
        assert_eq!(
            found_rear,
            Some((101, 502)),
            "second earring fills the free REar slot"
        );
    }

    // ---- Java ground-truth golden (jewelry-in-inventory differential) ----
    //
    // Transcribed from Salvation's `network/enums/InventorySlot.java` (wire
    // order and backing slot) and `Inventory.PAPERDOLL_*` (slot indices), with
    // the mask laid out as `AbstractMaskPacket.addComponentType` sets it. If
    // any assertion here fails, the Rust port diverged from the Java client
    // wire format for equipped items (the reported jewelry display bug).

    /// The ExUserInfoEquipSlot mask when every one of the 38 components is set.
    const JAVA_MASK_ALL_SLOTS: [u8; 5] = [0xff, 0xff, 0xff, 0xff, 0xfc];

    /// `(InventorySlot name, mask bit, backing paperdoll index)` in wire order.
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

    /// `(object_id, item_id)` block each component reports when paperdoll slot
    /// `i` holds `(1000 + i, 2000 + i)`. RHAND and LRHAND repeat paperdoll 5.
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
            appearance: Default::default(),
            attributes: Default::default(),
        }
    }

    #[test]
    fn inventory_slot_order_matches_java() {
        // Wire order, mask bit (= ordinal), and backing paperdoll index must all
        // line up with the Java enum, or jewelry lands in the wrong slot.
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
            masks::build_mask::<5>(InventorySlot::VALUES.iter().map(|s| s.mask())),
            JAVA_MASK_ALL_SLOTS,
            "all-slots mask bytes"
        );
    }

    #[test]
    fn ex_user_info_equip_slot_matches_java_golden() {
        // Fill every paperdoll slot with (1000+i, 2000+i) and byte-compare the
        // produced ExUserInfoEquipSlot against the Java dump.
        let rows: Vec<_> = (0..data::model::inventory::PAPERDOLL_TOTAL_SLOTS as i32)
            .map(|i| paperdoll_row(i, 1000 + i, 2000 + i))
            .collect();
        let inv = Inventory::from_rows(&rows);

        let bytes = ex_user_info_equip_slot(3001, &inv, &Default::default(), 0, None);

        // Header: 1 (EX) + 2 (sub) + 4 (object id) + 2 (component count).
        assert_eq!(
            i16::from_le_bytes([bytes[7], bytes[8]]),
            38,
            "component count"
        );
        // Mask bytes.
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
            offset += block_len as usize;
        }
        assert_eq!(offset, bytes.len(), "no trailing bytes");
    }

    /// `AbstractItemPacket.writeItem` writes the item's `type2` and
    /// `getBodyPart()`, by which the inventory window places it. The numbers are
    /// Java's `ItemTemplate.TYPE2_*` and `ItemData.SLOTS`.
    #[test]
    fn an_item_row_carries_the_type2_and_body_part_of_its_kind() {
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
        let items: String = cases
            .iter()
            .zip(9000..)
            .map(|((kind, part, ..), id)| {
                format!(
                    r#"<item id="{id}" name="{part}" type="{kind}"><set name="bodypart" val="{part}"/></item>"#
                )
            })
            .collect();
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
