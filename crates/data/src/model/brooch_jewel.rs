use crate::model::inventory::Inventory;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BroochJewel {
    pub item_id: i32,
    pub skill_id: i32,
    pub bonus: f64,
}

/// `(item_id, skill_id, bonus)`, lowest first.
type Jewels = [(i32, i32, f64); 6];

const RUBIES: Jewels = [
    (38855, 17814, 0.01),
    (38856, 17814, 0.035),
    (38857, 17815, 0.075),
    (38858, 17816, 0.125),
    (38859, 17817, 0.2),
    (47688, 18715, 0.2),
];
const SAPPHIRES: Jewels = [
    (38927, 17818, 0.01),
    (38928, 17818, 0.035),
    (38929, 17819, 0.075),
    (38930, 17820, 0.125),
    (38931, 17821, 0.2),
    (47689, 18718, 0.2),
];

fn best_worn(inventory: &Inventory, jewels: &Jewels) -> Option<BroochJewel> {
    let worn = inventory.equipped_items();
    let is_worn = |jewel: &&(i32, i32, f64)| worn.iter().any(|i| i.item_id == jewel.0);
    let &(item_id, skill_id, bonus) = jewels.iter().rev().find(is_worn)?;
    Some(BroochJewel {
        item_id,
        skill_id,
        bonus,
    })
}

#[must_use]
pub fn active_ruby(inventory: &Inventory) -> Option<BroochJewel> {
    best_worn(inventory, &RUBIES)
}

#[must_use]
pub fn active_sapphire(inventory: &Inventory) -> Option<BroochJewel> {
    best_worn(inventory, &SAPPHIRES)
}

/// The active ruby's item id, else the active sapphire's, else 0.
#[must_use]
pub fn soulshot_visual_substitute(inventory: &Inventory) -> i32 {
    active_ruby(inventory)
        .or_else(|| active_sapphire(inventory))
        .map_or(0, |j| j.item_id)
}

/// The Earth mage line counts as a caster although it is an Orc line; the Iss
/// classes (171–175) count as fighters.
#[must_use]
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
