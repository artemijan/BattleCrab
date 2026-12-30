//! Java `item/enums/BroochJewel`: the rubies and sapphires worn in the brooch.
//! The best one worn replaces the shot's animation and adds its bonus to the
//! shots — a ruby for a fighter's soulshots, a sapphire for a mage's
//! spiritshots.

use crate::model::inventory::Inventory;

/// One jewel: the item, the skill whose animation a charging shot shows (at
/// level 1), and what it adds to `Stat.SHOTS_BONUS`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BroochJewel {
    pub item_id: i32,
    pub skill_id: i32,
    pub bonus: f64,
}

const fn jewel(item_id: i32, skill_id: i32, bonus: f64) -> BroochJewel {
    BroochJewel {
        item_id,
        skill_id,
        bonus,
    }
}

/// Lowest first.
const RUBIES: [BroochJewel; 6] = [
    jewel(38855, 17814, 0.01),
    jewel(38856, 17814, 0.035),
    jewel(38857, 17815, 0.075),
    jewel(38858, 17816, 0.125),
    jewel(38859, 17817, 0.2),
    jewel(47688, 18715, 0.2), // Greater Ruby
];
const SAPPHIRES: [BroochJewel; 6] = [
    jewel(38927, 17818, 0.01),
    jewel(38928, 17818, 0.035),
    jewel(38929, 17819, 0.075),
    jewel(38930, 17820, 0.125),
    jewel(38931, 17821, 0.2),
    jewel(47689, 18718, 0.2), // Greater Sapphire
];

fn best_worn(
    inventory: &Inventory,
    jewels: &'static [BroochJewel],
) -> Option<&'static BroochJewel> {
    let worn = inventory.equipped_items();
    jewels
        .iter()
        .rev()
        .find(|j| worn.iter().any(|i| i.item_id == j.item_id))
}

/// Java `Player.getActiveRubyJewel()`.
pub fn active_ruby(inventory: &Inventory) -> Option<&'static BroochJewel> {
    best_worn(inventory, &RUBIES)
}

/// Java `Player.getActiveShappireJewel()`.
pub fn active_sapphire(inventory: &Inventory) -> Option<&'static BroochJewel> {
    best_worn(inventory, &SAPPHIRES)
}

/// The `Attack` packet's `_soulshotVisualSubstitute` for a player attacker:
/// the active ruby's item id, else the active sapphire's, else 0.
pub fn soulshot_visual_substitute(inventory: &Inventory) -> i32 {
    active_ruby(inventory)
        .or_else(|| active_sapphire(inventory))
        .map_or(0, |j| j.item_id)
}

/// `ShotsBonusFinalizer.isMageCaster`: a mage class that is not an Orc; the
/// Iss classes (171–175) count as fighters.
///
/// Unlike Java, the Earth mage line counts as a caster: it is an Orc line, but
/// a damage mage like the other races' wizards.
pub fn is_mage_caster(class_id: i32, race: i32) -> bool {
    if crate::model::class_names::is_earth_mage(class_id) {
        return true;
    }
    !(171..=175).contains(&class_id)
        && crate::model::class_names::is_mage(class_id)
        && race != crate::enums::Race::Orc as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iss_classes_are_not_mage_casters_and_earth_mages_are() {
        const HUMAN: i32 = 0;
        const ORC: i32 = crate::enums::Race::Orc as i32;
        assert!(is_mage_caster(94, HUMAN), "Archmage");
        assert!(!is_mage_caster(88, HUMAN), "Duelist");
        assert!(is_mage_caster(115, ORC), "Earth Lord");
        assert!(is_mage_caster(174, ORC), "Feoh Earth Lord");
        assert!(!is_mage_caster(116, ORC), "Doomcryer: an Orc mage");
        assert!(!is_mage_caster(171, HUMAN), "Iss Hierophant");
    }
}
