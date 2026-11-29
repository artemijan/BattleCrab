//! Port of `enums/BroochJewel`: the ruby, sapphire and onyx jewels worn in
//! the brooch, and which one is "active" (`Player.updateActiveBroochJewel`).
//!
//! The active ruby swaps the soulshot charge visual and the `Attack`
//! packet's shot visual, and adds its bonus to `SHOTS_BONUS` for a non-mage;
//! the active sapphire does the same for spiritshots, for a mage, and also
//! feeds `calcManaDam`. Java keeps the two on the player and refreshes them
//! on every brooch or jewel equip change; reading them off the paperdoll is
//! the same answer.
//!
//! Java quirks kept:
//! - The scan runs from the last entry down to index 1, so `RUBY_LV1`
//!   (70451) is never active.
//! - The onyx jewels count as both a ruby and a sapphire. They sit between
//!   the rubies and the sapphires in the table, so an onyx outranks any ruby
//!   and any sapphire outranks an onyx.

use crate::model::inventory::Inventory;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BroochJewel {
    pub item_id: i32,
    pub skill_id: i32,
    pub skill_level: i32,
    pub bonus: f64,
    pub is_ruby: bool,
    pub is_sapphire: bool,
}

const fn jewel(
    item_id: i32,
    skill_id: i32,
    skill_level: i32,
    bonus: f64,
    is_ruby: bool,
    is_sapphire: bool,
) -> BroochJewel {
    BroochJewel {
        item_id,
        skill_id,
        skill_level,
        bonus,
        is_ruby,
        is_sapphire,
    }
}

/// `BroochJewel.values()`, in declaration order.
pub const JEWELS: [BroochJewel; 48] = [
    jewel(70451, 17817, 1, 0.02, true, false), // RUBY_LV1
    jewel(70452, 17817, 1, 0.03, true, false), // RUBY_LV2
    jewel(70453, 17817, 1, 0.05, true, false), // RUBY_LV3
    jewel(70454, 17817, 1, 0.08, true, false), // RUBY_LV4
    jewel(70455, 17817, 1, 0.16, true, false), // RUBY_LV5
    jewel(71368, 17817, 1, 0.17, true, false), // GREATER_RUBY_LV1
    jewel(71369, 17817, 1, 0.18, true, false), // GREATER_RUBY_LV2
    jewel(71370, 17817, 1, 0.19, true, false), // GREATER_RUBY_LV3
    jewel(71371, 17817, 1, 0.2, true, false),  // GREATER_RUBY_LV4
    jewel(71372, 17817, 1, 0.2, true, false),  // GREATER_RUBY_LV5
    jewel(90328, 59150, 1, 0.02, true, false), // RUBY_LV1_2
    jewel(90329, 59150, 1, 0.03, true, false), // RUBY_LV2_2
    jewel(90330, 59150, 1, 0.05, true, false), // RUBY_LV3_2
    jewel(90331, 59150, 1, 0.08, true, false), // RUBY_LV4_2
    jewel(90332, 59150, 1, 0.16, true, false), // RUBY_LV5_2
    jewel(91320, 59150, 1, 0.17, true, false), // GREATER_RUBY_LV1_2
    jewel(91321, 59150, 1, 0.18, true, false), // GREATER_RUBY_LV2_2
    jewel(91322, 59150, 1, 0.19, true, false), // GREATER_RUBY_LV3_2
    jewel(91323, 59150, 1, 0.2, true, false),  // GREATER_RUBY_LV4_2
    jewel(91324, 59150, 1, 0.2, true, false),  // GREATER_RUBY_LV5_2
    jewel(92066, 50198, 1, 0.02, true, true),  // ONYX_LV1
    jewel(92067, 50198, 2, 0.03, true, true),  // ONYX_LV2
    jewel(92068, 50198, 3, 0.05, true, true),  // ONYX_LV3
    jewel(92069, 50198, 4, 0.08, true, true),  // ONYX_LV4
    jewel(94521, 50198, 5, 0.12, true, true),  // ONYX_LV5
    jewel(92070, 50198, 6, 0.16, true, true),  // ONYX_LV6
    jewel(92071, 50198, 7, 0.2, true, true),   // ONYX_LV7
    jewel(92072, 50198, 8, 0.25, true, true),  // ONYX_LV8
    jewel(70456, 17821, 1, 0.02, false, true), // SAPPHIRE_LV1
    jewel(70457, 17821, 1, 0.03, false, true), // SAPPHIRE_LV2
    jewel(70458, 17821, 1, 0.05, false, true), // SAPPHIRE_LV3
    jewel(70459, 17821, 1, 0.08, false, true), // SAPPHIRE_LV4
    jewel(70460, 17821, 1, 0.16, false, true), // SAPPHIRE_LV5
    jewel(71373, 17821, 1, 0.17, false, true), // GREATER_SAPPHIRE_LV1
    jewel(71374, 17821, 1, 0.18, false, true), // GREATER_SAPPHIRE_LV2
    jewel(71375, 17821, 1, 0.19, false, true), // GREATER_SAPPHIRE_LV3
    jewel(71376, 17821, 1, 0.2, false, true),  // GREATER_SAPPHIRE_LV4
    jewel(71377, 17821, 1, 0.2, false, true),  // GREATER_SAPPHIRE_LV5
    jewel(90333, 59151, 1, 0.02, false, true), // SAPPHIRE_LV1_2
    jewel(90334, 59151, 1, 0.03, false, true), // SAPPHIRE_LV2_2
    jewel(90335, 59151, 1, 0.05, false, true), // SAPPHIRE_LV3_2
    jewel(90336, 59151, 1, 0.08, false, true), // SAPPHIRE_LV4_2
    jewel(90337, 59151, 1, 0.16, false, true), // SAPPHIRE_LV5_2
    jewel(91325, 59151, 1, 0.17, false, true), // GREATER_SAPPHIRE_LV1_2
    jewel(91326, 59151, 1, 0.18, false, true), // GREATER_SAPPHIRE_LV2_2
    jewel(91327, 59151, 1, 0.19, false, true), // GREATER_SAPPHIRE_LV3_2
    jewel(91328, 59151, 1, 0.2, false, true),  // GREATER_SAPPHIRE_LV4_2
    jewel(91329, 59151, 1, 0.2, false, true),  // GREATER_SAPPHIRE_LV5_2
];

/// The first jewel, scanning from the end down to index 1, that `is` picks
/// and the inventory wears.
fn active(inv: &Inventory, is: impl Fn(&BroochJewel) -> bool) -> Option<&'static BroochJewel> {
    let worn: Vec<i32> = inv.equipped_items().iter().map(|i| i.item_id).collect();
    JEWELS[1..]
        .iter()
        .rev()
        .find(|j| is(j) && worn.contains(&j.item_id))
}

/// `Player.getActiveRubyJewel()`.
pub fn active_ruby(inv: &Inventory) -> Option<&'static BroochJewel> {
    active(inv, |j| j.is_ruby)
}

/// `Player.getActiveShappireJewel()`.
pub fn active_sapphire(inv: &Inventory) -> Option<&'static BroochJewel> {
    active(inv, |j| j.is_sapphire)
}
