//! The enter-world packet burst (`EnterWorld.runImpl`). Inventory is real as
//! of G5, skills as of G6, shortcuts/macros as of G9.6, friends as of G10,
//! quest lists as of G11, hennas as of G16 and mail as of G30 (those builders
//! live in `server_packets.rs`, `game_loop::character::henna` and `game_loop::mail`);
//! stat/position/action/item packets carry real values.
//!
//! Opcodes: plain packets use a single-byte id; extended packets use `0xFE` +
//! a 2-byte little-endian sub-opcode.

use commons::network::PacketWriter;

use crate::data::GameData;
use crate::data::item_data::template::ItemTemplate;
use crate::enums::InventorySlot;
use crate::game_loop::stats::weight::total_load;
use crate::model::Player;
use crate::model::inventory::ItemInstance;
use crate::network::masks;

const EX: u8 = 0xFE;

fn ex(sub: i16) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(EX);
    w.write_i16(sub);
    w
}

/// `ItemListType.AUGMENT_BONUS` — the item carries three augmentation options.
const ITEM_MASK_AUGMENT_BONUS: u16 = 0x01;
/// `ItemListType.ELEMENTAL_ATTRIBUTE` — the item has an attack attribute or
/// a defence one above 0.
const ITEM_MASK_ELEMENTAL_ATTRIBUTE: u16 = 0x02;
/// `ItemListType.VISUAL_ID` — an appearance stone changed the item's look.
const ITEM_MASK_VISUAL_ID: u16 = 0x04;
/// `ItemListType.SOUL_CRYSTAL` — the item carries soul crystal options.
const ITEM_MASK_SOUL_CRYSTAL: u16 = 0x08;
/// `ItemListType.BLESSED` — the item is blessed.
const ITEM_MASK_BLESSED: u16 = 0x80;

/// `AbstractItemPacket.writeItem` (Essence), shared by `ItemList`,
/// `InventoryUpdate` and every store/trade/warehouse list: a short mask,
/// object id, item id, T1, count, type2, customType1, equipped, body part, a
/// short enchant level, mana, the protocol-270 zero byte, time, available, the
/// short "locked", then the masked blocks. The augment, attribute, visual
/// id, soul crystal and blessed blocks can be set today: pet evolve data is
/// not ported, so its bit stays clear.
pub(crate) fn write_item_entry(
    w: &mut PacketWriter,
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
) {
    let augmented = item.is_augmented();
    let ensouled = item.ensoul_options != [0; 2] || item.ensoul_special_option != 0;
    let attributes = item.attribute_block(template);
    let attributed = attributes[0] >= 0 || attributes[2..].iter().any(|&d| d > 0);
    let mut mask = 0;
    if augmented {
        mask |= ITEM_MASK_AUGMENT_BONUS;
    }
    if attributed {
        mask |= ITEM_MASK_ELEMENTAL_ATTRIBUTE;
    }
    if item.visual_id > 0 {
        mask |= ITEM_MASK_VISUAL_ID;
    }
    if ensouled {
        mask |= ITEM_MASK_SOUL_CRYSTAL;
    }
    if item.blessed {
        mask |= ITEM_MASK_BLESSED;
    }
    w.write_i16(mask as i16);
    w.write_i32(item.object_id);
    w.write_i32(item.item_id);
    w.write_u8(if equipped { 0xFF } else { 0 }); // T1
    w.write_i64(item.count);
    w.write_u8(template.type2 as u8);
    w.write_u8(item.custom_type1 as u8);
    w.write_i16(equipped as i16);
    w.write_i64(template.body_part);
    w.write_i16(item.enchant_level as i16);
    w.write_i32(item.mana_left.max(0));
    w.write_u8(0); // protocol 270
    // `ItemInfo`: the remaining seconds of a time-limited item, else -9999.
    w.write_i32(if item.is_time_limited() {
        ((item.time - commons::util::now_millis()) / 1000) as i32
    } else {
        -9999
    });
    w.write_u8(1); // available
    w.write_i16(0); // locked
    if augmented {
        for option in item.augment_options() {
            w.write_i32(option);
        }
    }
    if attributed {
        // `writeItemElemental`.
        for value in attributes {
            w.write_i16(value);
        }
    }
    if item.visual_id > 0 {
        w.write_i32(item.visual_id);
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
    if item.blessed {
        w.write_u8(1);
    }
}

/// Every inventory item paired with its template, dropping ids with no
/// template row. The four item-list packets (`ItemList`, `GMViewItemList`,
/// `ExQuestItemList`, `PetItemList`) all start here and differ only in the
/// quest-item filter they layer on top.
pub(crate) fn templated_items<'a>(
    inventory: &'a crate::model::inventory::Inventory,
    data: &'a GameData,
) -> impl Iterator<Item = (&'a ItemInstance, &'a ItemTemplate)> {
    inventory
        .items()
        .iter()
        .filter_map(|item| data.item_data.get(item.item_id).map(|t| (item, t)))
}

// ---- plain packets ----

/// `AbstractItemPacket.writeInventoryBlock`.
fn write_inventory_block(w: &mut PacketWriter, inventory: &crate::model::inventory::Inventory) {
    match inventory.inventory_block() {
        Some(block) => {
            w.write_i16(block.items.len() as i16);
            w.write_u8(block.client_id());
            for &id in &block.items {
                w.write_i32(id);
            }
        }
        None => w.write_i16(0),
    }
}

/// `ItemList` (0x11), protocol 140: Java sends it twice, `send_type` 1 (the
/// header: no items) and then 2 (the items). Quest items go in
/// `ExQuestItemList` instead.
pub fn item_list(
    inventory: &crate::model::inventory::Inventory,
    data: &GameData,
    send_type: u8,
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
            write_item_entry(&mut w, item, template, equipped);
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
pub fn gm_view_item_list(
    send_type: u8,
    name: &str,
    inventory: &crate::model::inventory::Inventory,
    data: &GameData,
    inventory_limit: i32,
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
        write_item_entry(&mut w, item, template, equipped);
    }
    w.into_bytes()
}

/// `InventoryUpdate` (0x21) from [`ItemChange`]s — the one builder every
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
/// the owner has no inventory at all.
pub fn inventory_update_changes(
    data: &GameData,
    inventory: Option<&crate::model::inventory::Inventory>,
    changes: &[crate::model::inventory::ItemChange],
) -> Vec<u8> {
    abstract_inventory_update(0x21, data, inventory, changes)
}

/// `PetInventoryUpdate` (0xB4): the same `AbstractInventoryUpdate` body over
/// the pet's bag.
pub fn pet_inventory_update(
    data: &GameData,
    inventory: Option<&crate::model::inventory::Inventory>,
    changes: &[crate::model::inventory::ItemChange],
) -> Vec<u8> {
    abstract_inventory_update(
        super::server_packets::opcodes::PET_INVENTORY_UPDATE,
        data,
        inventory,
        changes,
    )
}

/// `AbstractInventoryUpdate.writeItems` under `opcode`.
fn abstract_inventory_update(
    opcode: u8,
    data: &GameData,
    inventory: Option<&crate::model::inventory::Inventory>,
    changes: &[crate::model::inventory::ItemChange],
) -> Vec<u8> {
    use crate::model::inventory::ItemChange;
    let mut w = PacketWriter::new();
    // A change whose template is missing is skipped, so count what is
    // actually written.
    let entries: Vec<_> = changes
        .iter()
        .filter_map(|change| {
            let (kind, item) = match change {
                ItemChange::Added(item) => (1i16, item),
                ItemChange::Modified(item) => (2i16, item),
                ItemChange::Removed(item) => (3i16, item),
            };
            data.item_data.get(item.item_id).map(|t| (kind, item, t))
        })
        .collect();
    w.write_u8(opcode);
    // Protocol 140: `byte 0, int 0, int n` in place of the `short n`.
    w.write_u8(0);
    w.write_i32(0);
    w.write_i32(entries.len() as i32);
    for (kind, item, template) in entries {
        let equipped = kind != 3
            && inventory.is_some_and(|inv| inv.paperdoll_slot_of(item.object_id).is_some());
        w.write_i16(kind);
        write_item_entry(&mut w, item, template, equipped);
    }
    w.into_bytes()
}

/// `SkillList` (0x5F), one entry per known skill (Java `Player.sendSkillList`
/// via `SkillList.addSkill`): passive flag, level, sub-level, id, reuse-delay
/// group (`Skill.reuseDelayGroup`, -1 when ungrouped), disabled (a clan
/// skill — on the pledge or squad tree — while `clan_negative`, the clan's
/// reputation being below 0), and whether the skill is enchantable
/// (`SkillEnchantData` lists it).
pub fn skill_list(
    skills: &crate::model::components::skills::SkillBook,
    enchants: &crate::model::components::skills::SkillEnchants,
    clan_skills: &crate::model::components::skills::ClanSkills,
    option_skills: &crate::model::components::skills::OptionSkills,
    replaced: &crate::model::components::skills::ReplacedSkills,
    clan_negative: bool,
    last_learned_skill_id: i32,
    data: &GameData,
) -> Vec<u8> {
    // Java `sendSkillList` writes the player's own skills *and* everything it
    // added transiently with `addSkill(…, false)` — clan skills and the augment
    // options' active skills — in one list. Merge so an id present in more than
    // one source isn't double-written; the player's own level wins.
    let mut merged: std::collections::HashMap<i32, i32> = skills.0.clone();
    for (&id, &lvl) in &clan_skills.0 {
        merged.entry(id).or_insert(lvl);
    }
    for (&id, &lvl) in &option_skills.0 {
        merged.entry(id).or_insert(lvl);
    }
    // `_skills.sort(comparingInt(isToggle ? 1 : 0))`: toggles last. Java's
    // order before the stable sort is its skill map's; here it is the id.
    let mut entries: Vec<(i32, i32)> = merged.into_iter().collect();
    entries.sort_by_key(|&(id, level)| {
        let toggle = data
            .skill_data
            .get(replaced.original_of(id), level)
            .is_some_and(|s| s.operate_type == crate::model::skill::target::OperateType::Toggle);
        (toggle, id)
    });
    let mut w = PacketWriter::new();
    w.write_u8(0x5F);
    w.write_i32(entries.len() as i32);
    for &(book_id, level) in &entries {
        // "Consider skill replacements": a replacement is written as its
        // original, at the replacement's level, so the client keeps using the
        // original's id.
        let skill_id = replaced.original_of(book_id);
        let skill = data.skill_data.get(skill_id, level);
        let passive = skill
            .is_some_and(|s| s.operate_type == crate::model::skill::target::OperateType::Passive);
        w.write_i32(passive as i32);
        w.write_i16(level as i16);
        // The enchant sub-level (1001–3020) — how the client shows the +N.
        w.write_i16(enchants.0.get(&book_id).copied().unwrap_or(0) as i16);
        w.write_i32(skill_id);
        w.write_i32(skill.map_or(-1, |s| s.reuse_delay_group));
        // `skill.isClanSkill() && (_clan.getReputationScore() < 0)`.
        let clan_skill = data.pledge_skill_trees.contains(false, book_id, level)
            || data.pledge_skill_trees.contains(true, book_id, level);
        w.write_u8(u8::from(clan_negative && clan_skill));
        w.write_u8(data.skill_enchant.is_enchantable(skill_id) as u8);
    }
    // `_lastLearnedSkillId`: 0 unless `sendSkillList(id)` named one.
    w.write_i32(last_learned_skill_id);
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

/// `ExChangeNpcState` (0xFE 0xC2) — an NPC's display-effect state
/// (`//set_displayeffect`).
pub fn ex_change_npc_state(object_id: i32, state: i32) -> Vec<u8> {
    let mut w = ex(0xC2);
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

/// `ExStopScenePlayer` (0xFE 0xEA) — end the cinematic `movie_id` early
/// (Java `Player.stopMovie`, reached from the escape vote).
pub fn ex_stop_scene_player(movie_id: i32) -> Vec<u8> {
    let mut w = ex(0xEA);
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
pub fn ex_enchant_skill_info_detail(
    enchant_type: i32,
    skill_id: i32,
    level: i32,
    sub: i32,
    sp: i64,
    chance: i32,
    items: &[(i32, i64)],
) -> Vec<u8> {
    let mut w = ex(0x5F);
    w.write_i32(enchant_type);
    w.write_i32(skill_id);
    w.write_i16(level as i16);
    w.write_i16(sub as i16);
    w.write_i64(sp);
    w.write_i32(chance);
    w.write_i32(items.len() as i32);
    for &(id, count) in items {
        w.write_i32(id);
        w.write_i32(count as i32);
    }
    w.into_bytes()
}

/// `ExEnchantSkillResult` (0xFE 0xA8). Essence inverts the flag: its
/// `STATIC_PACKET_TRUE` writes 0.
pub fn ex_enchant_skill_result(success: bool) -> Vec<u8> {
    let mut w = ex(0xA8);
    w.write_i32(i32::from(!success));
    w.into_bytes()
}

/// `ExSkillEnchantInfo` (0xFE 0x33F) — the star enchant window for one
/// skill: its sub-level, the star's charged exp and cap, the next step's
/// odds ×100, and the adena fee (Java writes 1000000 whatever the star's
/// `feeAdena`).
pub fn ex_skill_enchant_info(
    skill_id: i32,
    sub: i32,
    exp: i32,
    exp_max: i32,
    chance: i32,
) -> Vec<u8> {
    let mut w = ex(0x33F);
    w.write_i32(skill_id);
    w.write_i32(sub);
    w.write_i32(exp);
    w.write_i32(exp_max);
    w.write_i32(chance * 100);
    // `calculatePacketSize` of a plain adena `ItemInfo`: the 45-byte fixed
    // part, no mask bits.
    w.write_i16(45);
    w.write_i32(crate::data::item_data::ADENA_ID);
    w.write_i64(1_000_000);
    w.into_bytes()
}

/// `ExSkillEnchantCharge` (0xFE 0x340).
pub fn ex_skill_enchant_charge(skill_id: i32, result: i32) -> Vec<u8> {
    let mut w = ex(0x340);
    w.write_i32(skill_id);
    w.write_i32(result);
    w.into_bytes()
}

/// `ExExtractSkillEnchant` (0xFE 0x38E) — 0 success, 1 failure.
pub fn ex_extract_skill_enchant(result: u8, skill_id: i32, level: i32, sub: i32) -> Vec<u8> {
    let mut w = ex(0x38E);
    w.write_u8(result);
    w.write_i32(skill_id);
    w.write_i32(level);
    w.write_i32(sub);
    w.into_bytes()
}

/// `ExRequestSkillEnchantConfirm` (0xFE 0x38F) — 0 success, 1 failure.
pub fn ex_request_skill_enchant_confirm(
    result: u8,
    skill_id: i32,
    level: i32,
    sub: i32,
) -> Vec<u8> {
    let mut w = ex(0x38F);
    w.write_u8(result);
    w.write_i32(skill_id);
    w.write_i32(level);
    w.write_i32(sub);
    w.into_bytes()
}

/// `AcquireSkillList` (0x90, protocol 140) — `getAvailableSkills` followed by
/// `getNextAvailableSkills`, or nothing while transformed. Per entry: int
/// level, the dual-class level, whether the skill is new to the player, the
/// required items, and the `<removeSkill>` entries the player knows.
///
/// Java's set order is unspecified; this keeps the tree's. Dual class is not
/// modeled, so an Ertheia never counts as awakened here, and the
/// `isSubclassLocked` skip has nothing to guard: a class switch finishes
/// within one tick.
pub fn acquire_skill_list(
    p: &Player,
    skills: &crate::model::components::skills::SkillBook,
    replaced: Option<&crate::model::components::skills::ReplacedSkills>,
    data: &GameData,
    // `Config.PLAYER_MAXIMUM_LEVEL` (already `+ 1`).
    max_player_level: i32,
) -> Vec<u8> {
    let learner = crate::data::skill_tree::Learner {
        class_id: p.class_id,
        level: p.level,
        known: &skills.0,
        replaced,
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
    }
    let mut w = PacketWriter::new();
    w.write_u8(0x90);
    w.write_i16(learnable.len() as i16);
    for s in &learnable {
        // "Consider skill replacements": the id the player casts.
        let skill_id = replaced.map_or(s.skill_id, |r| r.replacement_of(s.skill_id));
        w.write_i32(skill_id);
        w.write_i32(s.skill_level);
        w.write_i64(s.level_up_sp);
        w.write_u8(s.get_level as u8);
        w.write_u8(s.get_dual_class_level as u8);
        w.write_u8(!skills.0.contains_key(&skill_id) as u8); // new skill
        // `getRequiredItems()` — the books the client lists beside the skill.
        // Java writes them unconditionally here (unlike `AcquireSkillInfo`, which
        // drops Divine Inspiration's when `DivineInspirationSpBookNeeded` is
        // off), so they go out verbatim even on a dist that waives the cost.
        // Each group's first alternative (`item.get(0)`).
        w.write_u8(s.required_items.len() as u8);
        for &(item_id, count) in s.required_items.iter().filter_map(|g| g.first()) {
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

/// `EtcStatusUpdate` (0xF9). The grade-penalty bytes are always 0 (Essence has
/// no expertise) and death-penalty is not modeled; `charges` (G19,
/// `Player.charges` — the Force resource), the two soul pools and the
/// weight penalty (`refresh_weight_penalty`) carry real state. The shadow
/// and light souls follow the mask, shadow first.
pub fn etc_status_update(
    charges: i32,
    (light_souls, shadow_souls): (i32, i32),
    weight_penalty: i32,
    message_refusal: bool,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xF9);
    w.write_u8(charges as u8);
    w.write_i32(weight_penalty); // 0-4, drives the overweight icon
    w.write_u8(0); // weapon grade penalty
    w.write_u8(0); // armor grade penalty
    w.write_u8(0); // death penalty
    w.write_u8(0); // the old soul count
    // Mask (Java `EtcStatusUpdate._mask`): bit 0x01 = message-refusal / silence
    // / chat-ban, 0x02 = danger area, 0x04 = charm of courage. Only silence is
    // modeled; this is what draws the chat-block icon.
    w.write_u8(if message_refusal { 1 } else { 0 });
    w.write_u8(shadow_souls as u8);
    w.write_u8(light_souls as u8);
    w.into_bytes()
}

/// `QuestList` (0x86): every STARTED quest as `(id, condBitSet)` plus the
/// 128-byte one-time mask of COMPLETED quests (Java packs `id % 10000` into
/// it, skipping the 256..10255 and >11023 id ranges that don't fit the
/// client's table).
pub fn quest_list(
    quests: &crate::model::components::social::Quests,
    registry: &crate::game_loop::quests::QuestRegistry,
) -> Vec<u8> {
    let mut active: Vec<(i32, i32)> = Vec::new();
    let mut one_time_mask = [0u8; 128];
    for (name, qs) in &quests.0 {
        let Some(quest_id) = registry.quest_id(name) else {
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
pub fn abnormal_status_update(
    buffs: &crate::model::components::skills::Buffs,
    now_tick: u64,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0x85);
    // Passive stand-ins (grade penalties) drive stats but never show as an
    // abnormal icon — Java adds them via `addSkill`, not the effect list.
    // `displayed` is Java's `isDisplayedForEffected()` gate on the same loop:
    // a self-continuous skill's debuff is felt but never shown. A healing
    // potion goes out as `ShortBuffStatusUpdate` instead.
    let shown = buffs
        .0
        .iter()
        .filter(|b| !b.passive && b.in_use && b.displayed && !b.is_healing_potion());
    w.write_i16(shown.clone().count() as i16);
    for buff in shown {
        w.write_i32(buff.skill_id);
        w.write_i16(buff.skill_level as i16);
        w.write_i16(0); // sub-level
        w.write_i32(buff.abnormal_type_client_id);
        // `writeOptionalInt(isAura() || isToggle() ? -1 : getTime())`.
        w.write_optional_int(if buff.aura || buff.toggle {
            -1
        } else {
            buff.time(now_tick)
        });
    }
    w.into_bytes()
}

/// `ShortBuffStatusUpdate` (0xFA): the healing-potion slot beside the buff
/// bar (`EffectList.shortBuffStatusUpdate`). All zeros is Java's
/// `RESET_SHORT_BUFF`, which clears it.
pub fn short_buff_status_update(
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    duration: i32,
) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(0xFA);
    w.write_i32(skill_id);
    w.write_i16(skill_level as i16);
    w.write_i16(skill_sub_level as i16);
    w.write_i32(duration);
    w.into_bytes()
}

/// `ExAbnormalStatusUpdateFromTarget` (0xFE:0xE6): the buff/debuff row shown in
/// the *target window* — sent to every player who has `object_id` selected when
/// its effects change (Java `EffectList.updateEffectIcons` → the status
/// listeners). Toggles and passive stand-ins are excluded. The effector
/// (caster) id is written as 0 — `ActiveBuff` doesn't track it, and it only
/// feeds the "cast by" tooltip.
pub fn ex_abnormal_status_update_from_target(
    object_id: i32,
    buffs: &crate::model::components::skills::Buffs,
    now_tick: u64,
) -> Vec<u8> {
    let mut w = ex(0xE9);
    w.write_i32(object_id);
    let shown: Vec<_> = buffs
        .0
        .iter()
        // Java's constructor keeps every in-use info that is not a toggle —
        // no `isDisplayedForEffected` gate and no healing-potion split here.
        .filter(|b| !b.passive && !b.toggle)
        .collect();
    w.write_i16(shown.len() as i16);
    for buff in shown {
        let remaining_secs = if buff.aura { -1 } else { buff.time(now_tick) };
        w.write_i32(buff.skill_id); // displayId
        w.write_i16(buff.skill_level as i16); // displayLevel
        w.write_i16(0); // subLevel
        w.write_i16(buff.abnormal_type_client_id as i16); // abnormalType (short here)
        w.write_optional_int(remaining_secs); // writeOptionalInt(isAura() ? -1 : getTime())
        w.write_i32(0); // effectorObjectId
    }
    w.into_bytes()
}

/// `MoveToLocation` (0x2F): destination == current position (Java sends this on
/// enter so the client fixes the character's position).
pub fn move_to_location(
    object_id: i32,
    pos: &crate::model::components::space::Position,
) -> Vec<u8> {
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

/// `ExVitalityEffectInfo` (0x11B) — the vitality gauge's tooltip block, sent
/// on enter-world when `EnableVitality`.
///
/// `bonus` is Java's `(int) player.getStat().getVitalityExpBonus() * 100` —
/// the cast binds tighter than the multiply, so the *truncated* multiplier is
/// what gets scaled (×2.0 → 200; a hypothetical ×2.5 would also send 200, not
/// 250). Faithful to Java, quirk included.
pub fn ex_vitality_effect_info(p: &Player, bonus: f64, items_used: i32, max_items: i32) -> Vec<u8> {
    let mut w = ex(0x11B);
    w.write_i32(p.vitality_points);
    w.write_i32((bonus as i32) * 100);
    w.write_i16(0); // vitality additional bonus in % (Java hard-codes 0)
    // Both are `int`s written as shorts, so `Integer.MAX_VALUE` goes out as -1.
    w.write_i16(max_items.wrapping_sub(items_used) as i16);
    w.write_i16(max_items as i16);
    w.into_bytes()
}

/// `BonusExpType.VITALITY` — the `ExUserBoostStat` row for the vitality bonus.
pub const BOOST_VITALITY: u8 = 1;

/// `ExUserBoostStat` (0x24E) — one row of the exp-bonus tooltip: the
/// `BonusExpType` id, how many sources and the bonus in percent (Java writes
/// it as a short). For VITALITY Java sends count 1 and
/// `(int) (getVitalityExpBonus() * 100)` when that is positive, else 0/0.
pub fn ex_user_boost_stat(kind: u8, count: u8, bonus: i16) -> Vec<u8> {
    let mut w = ex(0x24E);
    w.write_u8(kind);
    w.write_u8(count);
    w.write_i16(bonus);
    w.into_bytes()
}

/// `ExVitalityPointInfo` (0xA1) — the running pool, pushed whenever it moves
/// (`PlayerStat.setVitalityPoints`).
pub fn ex_vitality_point_info(points: i32) -> Vec<u8> {
    let mut w = ex(0xA1);
    w.write_i32(points);
    w.into_bytes()
}

/// `ExGetBookMarkInfoPacket` (0x85) — no teleport bookmarks.
pub fn ex_get_bookmark_info() -> Vec<u8> {
    let mut w = ex(0x85);
    w.write_i32(0); // dummy
    w.write_i32(0); // bookmark slot
    w.write_i32(0); // bookmark count
    w.into_bytes()
}

/// `ExQuestItemList` (0xCA) — the quest-inventory tab, the `is_quest_item`
/// complement of `item_list`. Sent as `send_type` 1 then 2 like `ItemList`,
/// but both carry the items.
pub fn ex_quest_item_list(
    inventory: &crate::model::inventory::Inventory,
    data: &GameData,
    send_type: u8,
) -> Vec<u8> {
    let entries: Vec<_> = templated_items(inventory, data)
        .filter(|(_, t)| t.is_quest_item)
        .collect();
    let mut w = ex(0xCA);
    w.write_u8(send_type);
    if send_type == 2 {
        w.write_i32(entries.len() as i32);
    } else {
        w.write_i16(0);
    }
    w.write_i32(entries.len() as i32);
    for (item, template) in &entries {
        write_item_entry(&mut w, item, template, false);
    }
    write_inventory_block(&mut w, inventory);
    w.into_bytes()
}

/// The four packets of `Player.sendItemList` and the enter-world burst:
/// `ItemList` 1 and 2, then `ExQuestItemList` 1 and 2.
pub fn item_lists(inventory: &crate::model::inventory::Inventory, data: &GameData) -> [Vec<u8>; 4] {
    [
        item_list(inventory, data, 1),
        item_list(inventory, data, 2),
        ex_quest_item_list(inventory, data, 1),
        ex_quest_item_list(inventory, data, 2),
    ]
}

/// `ExRpItemLink` (0x6D) — the answer to `RequestExRqItemLink`: the item row
/// behind a shift-clicked chat link, so the client can pop its description
/// window. Essence prefixes the `writeItem` with whether the owner is online,
/// their object id (both 0 when not), and a 0 Java guesses is a chat color.
pub fn ex_rp_item_link(
    owner: Option<i32>,
    item: &ItemInstance,
    template: &ItemTemplate,
    equipped: bool,
) -> Vec<u8> {
    let mut w = ex(0x6D);
    w.write_u8(u8::from(owner.is_some()));
    w.write_i32(owner.unwrap_or(0));
    w.write_i32(0);
    write_item_entry(&mut w, item, template, equipped);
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
/// `SubclassInfoType.CLASS_CHANGED`.
pub const SUBJOB_CLASS_CHANGED: u8 = 2;

/// `ExSubjobInfo` (0xED); `info_type` is the `SubclassInfoType` ordinal.
pub fn ex_subjob_info(p: &Player, info_type: u8) -> Vec<u8> {
    let mut w = ex(0xED);
    w.write_u8(info_type);
    w.write_i32(p.class_id);
    w.write_i32(p.race);

    // Java `_subs.add(0, new SubInfo(player))` puts the **base class** first,
    // then one row per subclass — so the count is never 0, even for a
    // character that has never subclassed. It was hard-coded to 0 here, which
    // predates G17 landing subclasses; the client's class list stayed empty.
    //
    // `SubclassType`: 0 = BASECLASS, 1 = DUALCLASS, 2 = SUBCLASS. Interlude
    // has no dual class, so a subclass row is always type 2.
    const TYPE_BASECLASS: u8 = 0;
    const TYPE_SUBCLASS: u8 = 2;
    w.write_i32(1 + p.subclasses.len() as i32);
    w.write_i32(0); // index 0 — the base class
    w.write_i32(p.base_class_id);
    w.write_i32(p.base_level);
    w.write_u8(TYPE_BASECLASS);
    for sub in &p.subclasses {
        w.write_i32(sub.class_index);
        w.write_i32(sub.class_id);
        w.write_i32(sub.level);
        w.write_u8(TYPE_SUBCLASS);
    }
    w.into_bytes()
}

/// `ExUserInfoInvenWeight` (0x169) — the client's weight bar: carried over
/// limit. `max_load` comes from `weight::max_load`; it used to be a hard-coded
/// 80000, so the bar was drawn against the wrong denominator for every
/// character regardless of CON.
pub fn ex_user_info_inven_weight(
    object_id: i32,
    inventory: &crate::model::inventory::Inventory,
    data: &GameData,
    max_load: i32,
) -> Vec<u8> {
    let load: i64 = total_load(inventory, data);
    let mut w = ex(0x169);
    w.write_i32(object_id);
    w.write_i32(load as i32);
    w.write_i32(max_load);
    w.into_bytes()
}

/// `ExStorageMaxCount` (0x2F) — the capacity figures the client's inventory
/// window reports as "X out of Y available"; without this packet the client
/// never learns a max and shows 0. `_inventory`/`_inventoryQuestItems` are
/// the two limits this port actually enforces (`Inventory::non_quest_size`/
/// `quest_size`). The inventory/warehouse/trade/recipe fields fold in the
/// real `EnlargeSlot` passive bonuses (Expand Inventory/Warehouse/Trade/
/// Common/Dwarven Craft) via `mods`; the clan-warehouse slots come from a
/// system not implemented yet, so that field still carries Java's static
/// config default. The numbers reported here are enforced at their use
/// sites: the warehouse deposit's over-limit reject
/// (`warehouse::handle_deposit`) and both private-store slot caps
/// (`private_store::handle_set_list`/`handle_set_list_buy`).
///
/// Essence drops the freight field ("Removed with 152") and appends the fixed
/// artifact capacity. The extra-slots bonus comes before the quest-tab
/// capacity, as Essence Java writes them; the swap the Interlude port made
/// for the protocol-110 client does not apply to this one.
pub fn ex_storage_max_count(
    race: i32,
    is_gm: bool,
    cfg: &crate::config::CharacterConfig,
    mods: &crate::model::components::stats::StatModifiers,
) -> Vec<u8> {
    use crate::model::stats::Stat;
    let is_dwarf = race == crate::enums::Race::Dwarf as i32;
    let f = |stat: Stat, base: i32| {
        crate::model::stat_finalize::finalize(mods, stat, base as f64) as i32
    };
    let mut w = ex(0x2F);
    w.write_i32(f(
        Stat::InventoryNormal,
        cfg.inventory_limit_for(race, is_gm),
    ));
    w.write_i32(f(Stat::StoragePrivate, if is_dwarf { 120 } else { 100 })); // warehouse (Java defaults)
    w.write_i32(cfg.warehouse_slots_clan); // `WAREHOUSE_SLOTS_CLAN`
    w.write_i32(f(Stat::TradeSell, if is_dwarf { 4 } else { 3 })); // private sell (Java defaults)
    w.write_i32(f(Stat::TradeBuy, if is_dwarf { 5 } else { 4 })); // private buy (Java defaults)
    w.write_i32(f(Stat::RecipeDwarven, cfg.dwarf_recipe_limit)); // dwarf recipe book
    w.write_i32(f(Stat::RecipeCommon, cfg.common_recipe_limit)); // common recipe book
    // Java `getStat().getValue(Stat.INVENTORY_NORMAL, 0)` — the *bonus alone*
    // (the first field already includes it in the total).
    w.write_i32(f(Stat::InventoryNormal, 0));
    w.write_i32(cfg.inventory_max_quest_items); // quest-items tab capacity
    w.write_i32(40);
    w.write_i32(40);
    w.write_i32(0x64); // artifact slots (fixed)
    w.into_bytes()
}

/// `ExAdenaInvenCount` (0x141).
pub fn ex_adena_inven_count(inventory: &crate::model::inventory::Inventory) -> Vec<u8> {
    let mut w = ex(0x141);
    w.write_i64(inventory.adena());
    w.write_i16(inventory.items().len() as i16);
    w.into_bytes()
}

/// `ExUserInfoEquipSlot` (0x159) — masked, all 60 `InventorySlot` components
/// (an 8-byte mask), values read from the real paperdoll. Each block carries
/// the three augment options.
pub fn ex_user_info_equip_slot(
    object_id: i32,
    inventory: &crate::model::inventory::Inventory,
    transmog: bool,
    look: crate::model::inventory::StyleLook,
) -> Vec<u8> {
    // Java's `addAll=true` constructor: every slot component is in the mask.
    ex_user_info_equip_slots(object_id, inventory, transmog, look, &InventorySlot::VALUES)
}

/// `ExUserInfoEquipSlot` built with `addAll=false` and then
/// `addComponentType` for each of `slots`: the same packet with only those
/// blocks.
pub fn ex_user_info_equip_slots(
    object_id: i32,
    inventory: &crate::model::inventory::Inventory,
    transmog: bool,
    look: crate::model::inventory::StyleLook,
    slots: &[InventorySlot],
) -> Vec<u8> {
    let mut w = ex(0x159);
    w.write_i32(object_id);
    w.write_i16(InventorySlot::VALUES.len() as i16);
    let masks = masks::build_mask::<8>(slots.iter().map(|s| s.mask()));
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
        // `getPaperdollItemId`, the transmog look first.
        let item_id = inventory.paperdoll_display_id(pd, transmog);
        let visual_id = inventory.paperdoll_visual_id(pd, look);
        w.write_i16(26); // block length, itself included: 2 + 4 * 6
        w.write_i32(object_id_val);
        w.write_i32(item_id);
        for option in augment.unwrap_or_default() {
            w.write_i32(option);
        }
        w.write_i32(visual_id);
    }
    w.into_bytes()
}

/// `ExEnterWorld` (0x1CA): the server clock, so the client can show server
/// time. Java writes the system zone's standard offset (negated) and its DST
/// amount; this port keeps every clock in UTC, so both are 0.
pub fn ex_enter_world(epoch_seconds: i32, max_free_teleport_level: i32) -> Vec<u8> {
    let mut w = ex(0x1CA);
    w.write_i32(epoch_seconds);
    w.write_i32(0); // -standard offset
    w.write_i32(0); // daylight saving
    w.write_i32(max_free_teleport_level);
    w.into_bytes()
}

/// `ExBloodyCoinCount` (0x20A): the L-Coins in the bag.
pub fn ex_bloody_coin_count(count: i64) -> Vec<u8> {
    let mut w = ex(0x20A);
    w.write_i64(count);
    w.into_bytes()
}

/// `ExPledgeCoinInfo` (0x2B8): the honor coins (`HONOR_COINS` variable).
pub fn ex_pledge_coin_info(count: i64) -> Vec<u8> {
    let mut w = ex(0x2B8);
    w.write_i64(count);
    w.into_bytes()
}

/// `ExBrPremiumState` (0xDD): `premium` is Java's
/// `hasPremiumStatus() || getVipTier() > 0`.
pub fn ex_br_premium_state(object_id: i32, premium: bool) -> Vec<u8> {
    let mut w = ex(0xDD);
    w.write_i32(object_id);
    w.write_u8(premium as u8);
    w.into_bytes()
}

/// `ExItemAnnounceSetting` (0x24D): the client-settings announce flag.
pub fn ex_item_announce_setting(announce_disabled: bool) -> Vec<u8> {
    let mut w = ex(0x24D);
    w.write_u8(announce_disabled as u8);
    w.into_bytes()
}

/// `ItemDeletionInfo` (0x27D): `ItemDeletionInfoManager`'s item → epoch
/// second deletions, then skills (always none).
pub fn item_deletion_info(items: &std::collections::BTreeMap<i32, i32>) -> Vec<u8> {
    let mut w = ex(0x27D);
    w.write_i32(items.len() as i32);
    for (&id, &date) in items {
        w.write_i32(id);
        w.write_i32(date);
    }
    w.write_i32(0); // skills
    w.into_bytes()
}

/// `ExPledgeWaitingListAlarm` (0x14A) — no body.
pub fn ex_pledge_waiting_list_alarm() -> Vec<u8> {
    ex(0x14A).into_bytes()
}

/// `ExRotation` (0xC5).
pub fn ex_rotation(object_id: i32, heading: i32) -> Vec<u8> {
    let mut w = ex(0xC5);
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
    use crate::data::item_data::kinds::ItemKind;
    use crate::data::item_data::template::ItemTemplate;
    use crate::data::item_data::{self, ItemData};
    use crate::model::inventory::Inventory;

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
            crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
        inv.equip_item(
            &catalog,
            101,
            crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );

        let bytes = ex_user_info_equip_slot(3001, &inv, false, Default::default());
        // ex(0x159): 1 (EX) + 2 (sub) = 3; + 4 (object id) + 2 (slot count) + 8 (mask) = 17.
        let mut offset = 17usize;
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
    // Transcribed from Essence's `network/enums/InventorySlot.java` (wire
    // order and backing slot) and `Inventory.PAPERDOLL_*` (slot indices), with
    // the mask laid out as `AbstractMaskPacket.addComponentType` sets it. If
    // any assertion here fails, the Rust port diverged from the Java client
    // wire format for equipped items (the reported jewelry display bug).

    /// The ExUserInfoEquipSlot mask when every one of the 60 components is set.
    const JAVA_MASK_ALL_SLOTS: [u8; 8] = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xf0];

    /// `(InventorySlot name, mask bit, backing paperdoll index)` in wire order.
    const JAVA_SLOTS: [(&str, usize, usize); 60] = [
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
        ("ARTIFACT_BOOK", 38, 37),
        ("ARTIFACT1", 39, 38),
        ("ARTIFACT2", 40, 39),
        ("ARTIFACT3", 41, 40),
        ("ARTIFACT4", 42, 41),
        ("ARTIFACT5", 43, 42),
        ("ARTIFACT6", 44, 43),
        ("ARTIFACT7", 45, 44),
        ("ARTIFACT8", 46, 45),
        ("ARTIFACT9", 47, 46),
        ("ARTIFACT10", 48, 47),
        ("ARTIFACT11", 49, 48),
        ("ARTIFACT12", 50, 49),
        ("ARTIFACT13", 51, 50),
        ("ARTIFACT14", 52, 51),
        ("ARTIFACT15", 53, 52),
        ("ARTIFACT16", 54, 53),
        ("ARTIFACT17", 55, 54),
        ("ARTIFACT18", 56, 55),
        ("ARTIFACT19", 57, 56),
        ("ARTIFACT20", 58, 57),
        ("ARTIFACT21", 59, 58),
    ];

    /// `(object_id, item_id)` block each component reports when paperdoll slot
    /// `i` holds `(1000 + i, 2000 + i)`. RHAND and LRHAND repeat paperdoll 5.
    const JAVA_EQUIP_BLOCKS: [(i32, i32); 60] = [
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
        (1037, 2037),
        (1038, 2038),
        (1039, 2039),
        (1040, 2040),
        (1041, 2041),
        (1042, 2042),
        (1043, 2043),
        (1044, 2044),
        (1045, 2045),
        (1046, 2046),
        (1047, 2047),
        (1048, 2048),
        (1049, 2049),
        (1050, 2050),
        (1051, 2051),
        (1052, 2052),
        (1053, 2053),
        (1054, 2054),
        (1055, 2055),
        (1056, 2056),
        (1057, 2057),
        (1058, 2058),
    ];

    fn paperdoll_row(paperdoll_slot: i32, object_id: i32, item_id: i32) -> crate::db::ItemRow {
        crate::db::ItemRow {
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
            augment_option3: 0,
            ensoul_options: [0; 2],
            ensoul_special_option: 0,
            transmog_id: 0,
            blessed: false,
            visual_id: 0,
            visual_stone_id: 0,
            elementals: Default::default(),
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
            masks::build_mask::<8>(InventorySlot::VALUES.iter().map(|s| s.mask())),
            JAVA_MASK_ALL_SLOTS,
            "all-slots mask bytes"
        );
    }

    #[test]
    fn ex_user_info_equip_slot_matches_java_golden() {
        // Fill every paperdoll slot with (1000+i, 2000+i) and byte-compare the
        // produced ExUserInfoEquipSlot against the Java dump.
        let rows: Vec<_> = (0..crate::model::inventory::PAPERDOLL_TOTAL_SLOTS as i32)
            .map(|i| paperdoll_row(i, 1000 + i, 2000 + i))
            .collect();
        let inv = Inventory::from_rows(&rows);

        let bytes = ex_user_info_equip_slot(3001, &inv, false, Default::default());

        // Header: 1 (EX) + 2 (sub) + 4 (object id) + 2 (component count).
        assert_eq!(
            i16::from_le_bytes([bytes[7], bytes[8]]),
            60,
            "component count"
        );
        // Mask bytes.
        assert_eq!(&bytes[9..17], &JAVA_MASK_ALL_SLOTS, "mask bytes");

        // 60 blocks of 26 bytes: len(2) + obj(4) + item(4) + aug1..3(12) + visual(4).
        let mut offset = 17usize;
        for (i, &(exp_obj, exp_item)) in JAVA_EQUIP_BLOCKS.iter().enumerate() {
            let block_len = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
            let obj = i32::from_le_bytes(bytes[offset + 2..offset + 6].try_into().unwrap());
            let item = i32::from_le_bytes(bytes[offset + 6..offset + 10].try_into().unwrap());
            assert_eq!(block_len, 26, "block {i} length");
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

    #[test]
    fn jewelry_item_list_slot_field_matches_java_golden() {
        // AbstractItemPacket.writeItem writes `getBodyPart()` as the item's
        // "Slot" (the field the inventory window reads to place jewelry). Golden
        // bitmasks come straight from the Java ItemData.SLOTS table.
        let cases: [(&str, i64, i32, i32); 3] = [
            // (label, body_part, expected slot long, expected type2)
            ("earring", item_data::SLOT_LR_EAR, 6, 2),
            ("ring", item_data::SLOT_LR_FINGER, 48, 2),
            ("necklace", item_data::SLOT_NECK, 8, 2),
        ];
        for (label, body_part, exp_slot, exp_type2) in cases {
            let mut t = earring(9000);
            t.body_part = body_part;
            t.type2 = exp_type2;
            let item = ItemInstance::detached(5000, 9000, 1, 0);
            let mut w = PacketWriter::new();
            write_item_entry(&mut w, &item, &t, true);
            let bytes = w.into_bytes();
            // Layout (byte offsets): mask@0(2) obj@2(4) item@6(4) T1@10(1)
            // count@11(8) type2@19(1) ct1@20(1) equipped@21(2) bodypart@23(8) ...
            let type2 = bytes[19];
            let slot = i64::from_le_bytes(bytes[23..31].try_into().unwrap());
            assert_eq!(type2 as i32, exp_type2, "{label} type2");
            assert_eq!(slot as i32, exp_slot, "{label} body-part slot field");
        }
    }
}
