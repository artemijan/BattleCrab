//! Essence class transfer through the client's own window: the HUD alarm,
//! `ExRequestClassChangeVerifying` (may the button light?) and
//! `ExRequestClassChange` (the transfer itself, with its reward pack), plus
//! the class-kind predicates and `Player.canUseEquipment`, which the race and
//! class weapon rules hang off.

use crate::data::item_data::kinds::{ArmorType, ItemKind, WeaponType};
use crate::data::item_data::{SLOT_LR_HAND, SLOT_R_HAND};
use crate::enums::Race;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::network::server_packets;
use crate::world::World;
use commons::network::PacketReader;

/// The Essence class lines Java tags on the `Player` at load, from the
/// **base** template's class: `_isDeathKnight`, `_isVanguard`, `_isAssassin`,
/// `_isWarg`, `_isBloodRose`, `_isSamurai`. Java assigns them in an `else if`
/// chain, so a class in two of the categories only ever carries the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassKind {
    DeathKnight,
    Vanguard,
    Assassin,
    Warg,
    BloodRose,
    Samurai,
}

const CLASS_KIND_CATEGORIES: [(&str, ClassKind); 6] = [
    ("DEATH_KNIGHT_ALL_CLASS", ClassKind::DeathKnight),
    ("VANGUARD_ALL_CLASS", ClassKind::Vanguard),
    ("ASSASSIN_ALL_CLASS", ClassKind::Assassin),
    ("WARG_ALL_CLASS", ClassKind::Warg),
    ("BLOOD_ROSE_ALL_CLASS", ClassKind::BloodRose),
    ("SAMURAI_ALL_CLASS", ClassKind::Samurai),
];

/// The player's [`ClassKind`], read from the base class each call.
///
/// Java caches the flags in `Player.restore` and never recomputes them, so an
/// admin `//setclass` across lines keeps the old flag until relog. Every
/// player-facing transfer stays inside one line, where the cache and this
/// read agree.
pub(crate) fn class_kind(world: &World, oid: i32) -> Option<ClassKind> {
    let base = world.objects.get_component::<Player>(&oid)?.base_class_id;
    CLASS_KIND_CATEGORIES
        .iter()
        .find(|(category, _)| world.data.categories.contains(category, base))
        .map(|&(_, kind)| kind)
}

fn is_kind(world: &World, oid: i32, kind: ClassKind) -> bool {
    class_kind(world, oid) == Some(kind)
}

/// `Player.isInCategory(type)` — against the **active** class.
fn in_category(world: &World, oid: i32, category: &str) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| world.data.categories.contains(category, p.class_id))
}

/// `Player.canUseEquipment(item)`: the race and class weapon/armour rules
/// Essence layers over the item's own conditions.
pub(crate) fn can_use_equipment(world: &World, oid: i32, item_id: i32) -> bool {
    let items = &world.data.item_data;
    let Some(template) = items.get(item_id) else {
        return false;
    };
    let race = helpers::player_race(world, oid);
    match template.kind {
        ItemKind::Armor => {
            let refused = match items.armor_type(item_id) {
                // No shields for Death Knights, Sylphs, Vanguards, Assassins,
                // Element Weavers or Samurai.
                ArmorType::Shield => {
                    is_kind(world, oid, ClassKind::DeathKnight)
                        || race == Some(Race::Sylph)
                        || is_kind(world, oid, ClassKind::Vanguard)
                        || is_kind(world, oid, ClassKind::Assassin)
                        || in_category(world, oid, "HIGH_ELF_WEAVER")
                        || is_kind(world, oid, ClassKind::Samurai)
                }
                // No sigils for Divine Templars.
                ArmorType::Sigil => in_category(world, oid, "HIGH_ELF_TEMPLAR"),
                _ => false,
            };
            if refused {
                return false;
            }
        }
        ItemKind::Weapon => {
            let weapon = items.weapon_type(item_id);
            // Fishing rods are open to everyone.
            if weapon == WeaponType::FishingRod {
                return template.is_equipable();
            }
            if weapon == WeaponType::Pistols {
                // Pistols are Sylph-only.
                if race != Some(Race::Sylph) {
                    return false;
                }
            } else if !weapon_allowed(world, oid, race, weapon, template.body_part) {
                return false;
            }
        }
        ItemKind::Etc => {}
    }
    template.is_equipable()
}

/// The non-pistol half of `canUseEquipment`'s weapon branch. Java's chain is
/// one `if / else if` ladder: the first arm that matches decides, so an Orc
/// is never asked the Ancient Sword question, and a human Assassin is.
fn weapon_allowed(
    world: &World,
    oid: i32,
    race: Option<Race>,
    weapon: WeaponType,
    body_part: i64,
) -> bool {
    match race {
        // No rapiers for Dwarves.
        Some(Race::Dwarf) => weapon != WeaponType::Rapier,
        // No rapiers for Orcs, and a Vanguard Rider holds only a pole.
        Some(Race::Orc) => {
            weapon != WeaponType::Rapier
                && (!is_kind(world, oid, ClassKind::Vanguard) || weapon == WeaponType::Pole)
        }
        // A Sylph holds only pistols, and those were handled above.
        Some(Race::Sylph) => false,
        _ if is_kind(world, oid, ClassKind::Assassin) => weapon == WeaponType::Dagger,
        _ if is_kind(world, oid, ClassKind::Warg) => {
            matches!(weapon, WeaponType::Fist | WeaponType::DualFist)
        }
        // Element Weavers: two-handed blunts only.
        _ if in_category(world, oid, "HIGH_ELF_WEAVER") => {
            weapon == WeaponType::Blunt && body_part == SLOT_LR_HAND
        }
        // Divine Templars and Samurai: one-handed swords only.
        _ if in_category(world, oid, "HIGH_ELF_TEMPLAR")
            || is_kind(world, oid, ClassKind::Samurai) =>
        {
            weapon == WeaponType::Sword && body_part == SLOT_R_HAND
        }
        // Ancient swords are Kamael-only.
        Some(Race::Kamael) => true,
        _ => weapon != WeaponType::AncientSword,
    }
}

/// `Player.disarmUnusableEquipment`: every worn item [`can_use_equipment`]
/// refuses comes off, each with its "unequipped" line; then one
/// `InventoryUpdate` and a `broadcastUserInfo` if anything moved.
pub(crate) fn disarm_unusable_equipment(world: &mut World, oid: i32) {
    use crate::model::inventory::Inventory;
    use crate::network::server_packets::{SmParam, sm_ids};

    let worn: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|inv| {
            inv.equipped_items()
                .into_iter()
                .map(|item| (item.object_id, item.item_id, item.enchant_level))
                .collect()
        })
        .unwrap_or_default();
    let client_id = helpers::client_for_player(world, oid).unwrap_or(0);
    let mut changed = false;
    for (item_oid, item_id, enchant) in worn {
        if can_use_equipment(world, oid, item_id) {
            continue;
        }
        crate::game_loop::items::unequip_if_worn(world, client_id, oid, item_oid);
        changed = true;
        if enchant > 0 {
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::THE_EQUIPMENT_S1_S2_HAS_BEEN_REMOVED,
                &[SmParam::Int(enchant), SmParam::ItemName(item_id)],
            );
        } else {
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_HAS_BEEN_UNEQUIPPED,
                &[SmParam::ItemName(item_id)],
            );
        }
    }
    if changed {
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
}

// ---------------------------------------------------------------------------
// The class-change window.

/// `ItemSound.quest_fanfare_2`, played on a completed transfer.
const TRANSFER_FANFARE: &str = "ItemSound.quest_fanfare_2";

/// `ExRequestClassChange` (0x167): the client picked `class_id` in the
/// transfer window.
///
/// The class must advance from the current one, and the tier gates the
/// level: a base class moves at 18, a first-transfer class at 38, a second at
/// 76. A forged id that is not a next class is logged and dropped, as Java
/// does.
pub(crate) fn handle_ex_request_class_change(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(class_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = helpers::player_of(world, client_id) else {
        return;
    };
    let Some((current, level)) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.class_id, p.level))
    else {
        return;
    };
    if !world
        .data
        .skill_trees
        .next_classes(current)
        .contains(&class_id)
    {
        tracing::warn!("player {oid} tried to change class from {current} to {class_id}!");
        return;
    }

    let categories = &world.data.categories;
    let can_change = if in_category(world, oid, "FIRST_CLASS_GROUP") && level >= 18 {
        categories.contains("SECOND_CLASS_GROUP", class_id)
    } else if in_category(world, oid, "SECOND_CLASS_GROUP") && level >= 38 {
        categories.contains("THIRD_CLASS_GROUP", class_id)
    } else if in_category(world, oid, "THIRD_CLASS_GROUP") && level >= 76 {
        categories.contains("FOURTH_CLASS_GROUP", class_id)
    } else {
        false
    };
    if !can_change {
        return;
    }

    // `setPlayerClass` + `setBaseClass` (or the subclass slot's class):
    // `set_class_id` moves whichever the active slot owns.
    crate::game_loop::character::subclass::set_class_id(world, oid, class_id);

    if !world.cfg.character.disable_tutorial {
        for &(item_id, count) in transfer_rewards(class_id) {
            give_reward(world, client_id, oid, item_id, count);
        }
        // `ASSASSIN_FEMALE_3` / `ASSASSIN_MALE_3` get one assassination
        // point instead of items.
        if matches!(class_id, 224 | 228) {
            crate::game_loop::character::class_points::set_assassination_points(world, oid, 1);
        }
    }
    // Java's `THIRD_CLASS_GROUP` elemental-spirit upgrade is E9. Its
    // `AUTO_LEARN_SKILLS` pass repeats the one `set_class_id`'s
    // `rewardSkills` already ran, as do its `broadcastUserInfo` and
    // `sendSkillList`.

    crate::game_loop::net::store_player_now(world, oid);
    helpers::send_to_client(
        world,
        client_id,
        server_packets::play_sound(TRANSFER_FANFARE),
    );

    // The alarm for the *next* transfer, when the tutorial quests are off and
    // the level already qualifies. `level` is the one read before the change.
    if world.cfg.character.disable_tutorial
        && !in_category(world, oid, "FOURTH_CLASS_GROUP")
        && ((in_category(world, oid, "SECOND_CLASS_GROUP") && level >= 38)
            || (in_category(world, oid, "THIRD_CLASS_GROUP") && level >= 76))
    {
        send_alarm(world, oid);
    }
}

/// `player.addItem(ItemProcessType.REWARD, id, count, player, true)`: the
/// item, its "You have obtained" line and the `InventoryUpdate`.
fn give_reward(world: &mut World, client_id: u32, oid: i32, item_id: i32, count: i64) {
    let Some(changes) = inventory::add_inventory_item_changes(world, oid, item_id, count) else {
        tracing::warn!("class change reward: object-id pool exhausted, dropping {item_id}x{count}");
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::obtained_item_sm(item_id, count),
    );
    inventory::send_inventory_update(world, oid, changes);
}

/// The 1st-transfer packs `ExRequestClassChange` hard-codes, by the class
/// just reached. Every other class gets nothing.
fn transfer_rewards(class_id: i32) -> &'static [(i32, i64)] {
    const ADEN_SWORD: i32 = 93028;
    const ADEN_DAGGER: i32 = 93029;
    const ADEN_BOW: i32 = 93030;
    const ADEN_CLUB: i32 = 93031;
    const ADEN_TWO_HANDED_SWORD: i32 = 93032;
    const ADEN_TWO_HANDED_BLUNT: i32 = 93033;
    const ADEN_SPEAR: i32 = 93034;
    const ADEN_FIST: i32 = 93035;
    const ADEN_RAPIER: i32 = 93036;
    const ADEN_ANCIENT_SWORD: i32 = 93037;
    const BONE_ARROW: i32 = 1341;
    const MOON_ARMOR_SET: i32 = 93493;
    const MOON_SHELL_SET: i32 = 93494;
    const MOON_CAPE_SET: i32 = 93495;
    const GIFT_BOX: i32 = 93496;
    const ORC_GIFT_BOX: i32 = 93497;
    const ELEMENTAL_ORB: i32 = 94892;
    const ADEN_PISTOLS: i32 = 94897;
    const MAINGAUCHE: i32 = 94998;
    const SWORD_OF_REVOLUTION: i32 = 129;

    match class_id {
        // KNIGHT, ELVEN_KNIGHT, PALUS_KNIGHT, the three DEATH_BLADEs,
        // DIVINE_TEMPLAR_1.
        4 | 19 | 32 | 197 | 201 | 205 | 241 => {
            &[(ADEN_SWORD, 1), (MOON_ARMOR_SET, 1), (GIFT_BOX, 1)]
        }
        // WARRIOR
        1 => &[
            (ADEN_SWORD, 1),
            (ADEN_SPEAR, 1),
            (MOON_ARMOR_SET, 1),
            (GIFT_BOX, 1),
        ],
        // ROGUE, ELVEN_SCOUT, ASSASSIN
        7 | 22 | 35 => &[
            (ADEN_DAGGER, 1),
            (ADEN_BOW, 1),
            (BONE_ARROW, 2000),
            (MOON_SHELL_SET, 1),
            (GIFT_BOX, 1),
        ],
        // WARG_1
        248 => &[(ADEN_FIST, 1), (MOON_SHELL_SET, 1), (GIFT_BOX, 1)],
        // WIZARD, CLERIC, ELVEN_WIZARD, ORACLE, DARK_WIZARD, SHILLIEN_ORACLE,
        // ORC_SHAMAN, ELEMENT_WEAVER_1
        11 | 15 | 26 | 29 | 39 | 42 | 50 | 237 => &[
            (ADEN_TWO_HANDED_BLUNT, 1),
            (MOON_CAPE_SET, 1),
            (GIFT_BOX, 1),
        ],
        // ORC_RAIDER
        45 => &[
            (ADEN_TWO_HANDED_SWORD, 1),
            (MOON_ARMOR_SET, 1),
            (ORC_GIFT_BOX, 1),
        ],
        // ORC_MONK
        47 => &[(ADEN_FIST, 1), (MOON_ARMOR_SET, 1), (ORC_GIFT_BOX, 1)],
        // SCAVENGER, ARTISAN
        54 | 56 => &[
            (ADEN_CLUB, 1),
            (ADEN_SPEAR, 1),
            (MOON_ARMOR_SET, 1),
            (GIFT_BOX, 1),
        ],
        // TROOPER
        125 => &[(ADEN_ANCIENT_SWORD, 1), (MOON_SHELL_SET, 1), (GIFT_BOX, 1)],
        // WARDER
        126 => &[
            (ADEN_BOW, 1),
            (BONE_ARROW, 2000),
            (MOON_SHELL_SET, 1),
            (GIFT_BOX, 1),
        ],
        // SOUL_FINDER
        193 => &[(ADEN_RAPIER, 1), (MOON_SHELL_SET, 1), (GIFT_BOX, 1)],
        // SHARPSHOOTER
        209 => &[
            (ELEMENTAL_ORB, 1),
            (ADEN_PISTOLS, 1),
            (MOON_SHELL_SET, 1),
            (GIFT_BOX, 1),
        ],
        // RIDER
        218 => &[(ADEN_SPEAR, 1), (MOON_ARMOR_SET, 1), (GIFT_BOX, 1)],
        // ASSASSIN_MALE_1, ASSASSIN_FEMALE_1
        222 | 226 => &[(MAINGAUCHE, 1), (MOON_SHELL_SET, 1), (GIFT_BOX, 1)],
        // BLOOD_ROSE_1
        252 => &[(MAINGAUCHE, 1), (MOON_CAPE_SET, 1), (GIFT_BOX, 1)],
        // HATAMOTO
        261 => &[(SWORD_OF_REVOLUTION, 1), (MOON_ARMOR_SET, 1), (GIFT_BOX, 1)],
        _ => &[],
    }
}

/// `ExRequestClassChangeVerifying` (0x168): the client asks whether its
/// current class may transfer now, and lights the button if so.
///
/// A third-transfer class has nowhere to go. The second and first transfers
/// gate on level 76 and 40; a base class gates on its race's tutorial quest
/// being completed.
pub(crate) fn handle_ex_request_class_change_verifying(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let Some(class_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = helpers::player_of(world, client_id) else {
        return;
    };
    let Some((current, level)) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| (p.class_id, p.level))
    else {
        return;
    };
    if class_id != current || in_category(world, oid, "FOURTH_CLASS_GROUP") {
        return;
    }
    let allowed = if in_category(world, oid, "THIRD_CLASS_GROUP") {
        level >= 76
    } else if in_category(world, oid, "SECOND_CLASS_GROUP") {
        level >= 40
    } else if in_category(world, oid, "FIRST_CLASS_GROUP") {
        first_class_quest_completed(world, oid)
    } else {
        true
    };
    if allowed {
        send_alarm(world, oid);
    }
}

/// `firstClassCheck`: the tutorial quest a base class has to finish before
/// its first transfer.
///
/// Java resolves the quest through `ScriptManager.getQuest(id)`, which is
/// `null` until the Essence quests land (E10) and would throw there; here an
/// unregistered quest simply leaves the check unpassed.
fn first_class_quest_completed(world: &World, oid: i32) -> bool {
    let quest_id = match class_kind(world, oid) {
        Some(ClassKind::DeathKnight) => Some(10101),
        Some(ClassKind::Assassin) => Some(10123),
        Some(ClassKind::Warg) => Some(10144),
        _ => match helpers::player_race(world, oid) {
            Some(Race::Human) => {
                let fighter = world
                    .objects
                    .get_component::<Player>(&oid)
                    .is_some_and(|p| p.class_id == 0);
                Some(if fighter { 10009 } else { 10020 })
            }
            Some(Race::Elf) => Some(10033),
            Some(Race::DarkElf) => Some(10046),
            Some(Race::Orc) => Some(10057),
            Some(Race::Dwarf) => Some(10079),
            Some(Race::Kamael) => Some(10090),
            Some(Race::Sylph) => Some(10112),
            Some(Race::HighElf) => Some(10123),
            _ => None,
        },
    };
    let Some(name) = quest_id
        .and_then(|id| world.quests.by_id(id))
        .map(|script| script.name())
    else {
        return false;
    };
    world
        .objects
        .get_component::<crate::model::components::social::Quests>(&oid)
        .and_then(|q| q.0.get(name))
        .is_some_and(|qs| qs.state == crate::model::quest::state::COMPLETED)
}

fn send_alarm(world: &World, oid: i32) {
    helpers::send_to_player(world, oid, server_packets::ex_class_change_set_alarm());
}

/// The `SecondClassChange` / `ThirdClassChange` scripts, which listen to both
/// `ON_PLAYER_LEVEL_CHANGED` and `ON_PLAYER_LOGIN` with the same body: a
/// first-transfer class at 40 or above, or a second-transfer class at 76 or
/// above, gets the alarm. The two scripts are independent, so a class in both
/// groups would get it twice.
pub(crate) fn notify_transfer_alarm(world: &World, oid: i32) {
    let Some(level) = world.objects.get_component::<Player>(&oid).map(|p| p.level) else {
        return;
    };
    if level >= 40 && in_category(world, oid, "SECOND_CLASS_GROUP") {
        send_alarm(world, oid);
    }
    if level >= 76 && in_category(world, oid, "THIRD_CLASS_GROUP") {
        send_alarm(world, oid);
    }
}
