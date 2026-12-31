//! Items that produce other items: extractable packs and the `GiveItem` /
//! `GiveItemRandom` item skills, including the weighted groups and the
//! enchant rolled onto what they create.

use super::*;
use data::item_data::kinds::{ActionType, ItemHandler, ItemKind};
use data::item_data::template::{CapsuledItem, ItemTemplate};
use data::item_data::{SLOT_L_EAR, SLOT_NONE, SLOT_R_EAR, SLOT_R_HAND};
use data::model::skill::effects::{RestorationGroup, RestorationItem, SkillEffect};
use network::server_packets::sm_ids;

const PLAYER: i32 = 3001;
/// The object id of the pack or scroll that is used.
const USED: i32 = 9001;
const PACK: i32 = 15_195;
const SCROLL: i32 = 9_999;
/// What comes out: two plain items, a pair of earrings, a stack and a weapon.
const CLOTH: i32 = 15_230;
const STAFF: i32 = 15_270;
const EARRING: i32 = 14_966;
const ARROW: i32 = 1_344;
const BLADE: i32 = 6_001;

fn granting_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4000_0000..0x4000_0100;
    for (item_id, kind, body_part) in [
        (CLOTH, ItemKind::Etc, SLOT_NONE),
        (STAFF, ItemKind::Etc, SLOT_NONE),
        (EARRING, ItemKind::Armor, SLOT_L_EAR | SLOT_R_EAR),
        (BLADE, ItemKind::Weapon, SLOT_R_HAND),
    ] {
        world
            .data
            .item_data
            .insert_for_test(gear(item_id, kind, body_part));
    }
    add_quest_items(&mut world, &[(ARROW, "Mithril Arrow", false)]);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    drain(&mut rx);
    (world, rx)
}

/// A pack that always gives each of `contents`: `(item, count, enchant range)`.
fn carry_pack(world: &mut World, contents: &[(i32, i64, (i32, i32))]) {
    let capsuled_items = contents
        .iter()
        .map(
            |&(item_id, count, (min_enchant, max_enchant))| CapsuledItem {
                item_id,
                min: count,
                max: count,
                chance: 100_000,
                min_enchant,
                max_enchant,
            },
        )
        .collect();
    world.data.item_data.insert_for_test(ItemTemplate {
        handler: ItemHandler::ExtractableItems,
        capsuled_items,
        ..gear(PACK, ItemKind::Etc, SLOT_NONE)
    });
    give_item(world, PLAYER, USED, PACK, 1);
}

/// A scroll whose skill has `effect`.
fn carry_scroll(world: &mut World, effect: SkillEffect) {
    const SKILL: i32 = 22_490;
    world.data.skill_data.insert_for_test(Skill {
        id: SKILL,
        level: 1,
        magic_type: 2,
        effects: vec![effect],
        ..Default::default()
    });
    world.data.item_data.insert_for_test(ItemTemplate {
        is_stackable: true,
        immediate_effect: true,
        default_action: ActionType::SkillReduce,
        handler: ItemHandler::ItemSkills,
        item_skills: vec![(SKILL, 1)],
        ..gear(SCROLL, ItemKind::Etc, SLOT_NONE)
    });
    give_item(world, PLAYER, USED, SCROLL, 1);
}

/// The bag as `(item, count, enchant)` per instance, sorted.
fn held(world: &World) -> Vec<(i32, i64, i32)> {
    let mut rows: Vec<_> = world
        .bag(PLAYER)
        .items()
        .iter()
        .map(|i| (i.item_id, i.count, i.enchant_level))
        .collect();
    rows.sort_unstable();
    rows
}

/// The "You have obtained ..." lines of `out`.
fn obtained(out: &[Vec<u8>]) -> Vec<i16> {
    ids_after_opcode(out, server_packets::opcodes::SYSTEM_MESSAGE)
        .into_iter()
        .filter(|id| {
            [
                sm_ids::YOU_HAVE_OBTAINED_S1,
                sm_ids::YOU_HAVE_OBTAINED_S2_S1,
                sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
            ]
            .contains(id)
        })
        .collect()
}

/// The bug this guards: `UseItem` on a non-equipable `EtcItem` used to be a
/// silent no-op (`is_equipable() == false` → early return before any handler
/// dispatch existed), so pack/box items like "Mage Class Equipment Set"
/// never unpacked in-game. `ExtractableItems` destroys the pack, with its own
/// "$s1 disappeared.", and grants its `<capsuled_items>`; `sendMessage` then
/// runs once per instance in its `extractedItems` map.
#[test]
fn a_pack_is_spent_for_its_contents() {
    struct Case {
        label: &'static str,
        contents: &'static [(i32, i64, (i32, i32))],
        rate: f64,
        rolls: &'static [i32],
        held: &'static [(i32, i64, i32)],
        obtained: &'static [i16],
    }
    let cases = [
        Case {
            label: "two different items",
            contents: &[(CLOTH, 1, (0, 0)), (STAFF, 1, (0, 0))],
            rate: 1.0,
            rolls: &[],
            held: &[(CLOTH, 1, 0), (STAFF, 1, 0)],
            obtained: &[sm_ids::YOU_HAVE_OBTAINED_S1, sm_ids::YOU_HAVE_OBTAINED_S1],
        },
        // `min == max == 2` on a non-stackable item (the real "Jewelry Pack")
        // used to be one instance with `count == 2`, which the paperdoll can't
        // represent: one icon in the bag, and equipping it made the pair
        // disappear. `ItemContainer.addItem` makes an instance per unit.
        Case {
            label: "a pair of earrings",
            contents: &[(EARRING, 2, (0, 0))],
            rate: 1.0,
            rolls: &[],
            held: &[(EARRING, 1, 0), (EARRING, 1, 0)],
            obtained: &[sm_ids::YOU_HAVE_OBTAINED_S1, sm_ids::YOU_HAVE_OBTAINED_S1],
        },
        // Round 8: `minEnchant`/`maxEnchant` (203 entries on this dist, e.g.
        // the +7 shirts of pack 23087) is `Rnd.get(min, max)` per instance.
        // The chance roll, then one enchant roll each: +3 and +7.
        Case {
            label: "an enchant range",
            contents: &[(EARRING, 2, (3, 7))],
            rate: 1.0,
            rolls: &[0, 0, 4],
            held: &[(EARRING, 1, 3), (EARRING, 1, 7)],
            obtained: &[
                sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
                sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
            ],
        },
        // Round 10: `RateExtractable` multiplies the product's min and max,
        // and a stack is reported once, with its count.
        Case {
            label: "a stack at RateExtractable 2",
            contents: &[(ARROW, 2, (0, 0))],
            rate: 2.0,
            rolls: &[],
            held: &[(ARROW, 4, 0)],
            obtained: &[sm_ids::YOU_HAVE_OBTAINED_S2_S1],
        },
    ];
    for case in cases {
        let label = case.label;
        let (mut world, mut rx) = granting_world();
        world.cfg.rates.rate_extractable = case.rate;
        carry_pack(&mut world, case.contents);
        world.force_rolls(case.rolls.iter().copied());

        use_item(&mut world, USED);

        assert_eq!(held(&world), case.held, "{label}: the bag, pack gone");
        let out = drain(&mut rx);
        assert!(has_sm(&out, sm_ids::S1_DISAPPEARED), "{label}: the pack");
        assert_eq!(obtained(&out), case.obtained, "{label}");
    }
}

/// Wearing one earring of a pack's pair must not touch (or vanish) the other.
#[test]
fn one_earring_of_a_packs_pair_can_be_worn() {
    let (mut world, _rx) = granting_world();
    carry_pack(&mut world, &[(EARRING, 2, (0, 0))]);
    use_item(&mut world, USED);
    let pair: Vec<i32> = world
        .bag(PLAYER)
        .items()
        .iter()
        .map(|i| i.object_id)
        .collect();

    use_item(&mut world, pair[0]);

    let bag = world.bag(PLAYER);
    assert!(bag.paperdoll_slot_of(pair[0]).is_some(), "worn");
    assert!(bag.paperdoll_slot_of(pair[1]).is_none());
    assert_eq!(item_count(&world, PLAYER, EARRING), 2, "still both");
}

/// The bug this guards: `extract_item` used to grant capsule rewards with no
/// capacity check at all, so a full inventory would silently overflow.
/// `ExtractableItems.useItem` refuses (leaving the box untouched) once
/// non-quest item count reaches 80% of the inventory cap
/// (`Player.isInventoryUnder80(false)`).
#[test]
fn a_pack_stays_shut_when_the_bag_is_over_80_percent() {
    let (mut world, mut rx) = granting_world();
    world.cfg.character.inventory_max_no_dwarf = 80;
    // 65 items, the pack itself included.
    for i in 0..64 {
        give_item(&mut world, PLAYER, 9100 + i, 20_000 + i, 1);
    }
    carry_pack(&mut world, &[(CLOTH, 1, (0, 0))]);

    use_item(&mut world, USED);

    assert_eq!(item_count(&world, PLAYER, PACK), 1, "not consumed");
    assert_eq!(item_count(&world, PLAYER, CLOTH), 0, "nothing granted");
    let refusal = sm_ids::YOU_VE_EXCEEDED_THE_LIMIT_AND_CANNOT_RETRIEVE_THE_ITEM_PLEASE_CHECK_YOUR_LIMIT_IN_THE_INVENTORY;
    let ids = ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE);
    assert_eq!(
        ids.iter().filter(|&&id| id == refusal).count(),
        1,
        "the limit message sent"
    );
}

/// The bug this guards: a `Restoration`-effect skill (e.g. the "Mysterious
/// Blessed Spiritshot Pack" line, item 22599 → skill 22490) used to parse
/// with an empty effect list — `SkillEffect::GiveItem`/`GiveItemRandom`
/// didn't exist yet — so `use_item_skills` still consumed the pack (a skill
/// was found and "cast") but granted nothing: the pack just disappeared.
#[test]
fn item_skill_give_item_grants_reward_and_consumes_pack() {
    let (mut world, mut rx) = granting_world();
    let effect = SkillEffect::GiveItem {
        item_id: ARROW,
        item_count: 5000,
        item_enchant_level: 0,
    };
    carry_scroll(&mut world, effect);

    use_item(&mut world, USED);

    assert_eq!(held(&world), [(ARROW, 5000, 0)], "granted, scroll spent");
    assert_eq!(
        obtained(&drain(&mut rx)),
        [sm_ids::YOU_HAVE_OBTAINED_S2_S1],
        "reward message sent"
    );
}

/// `RestorationRandom` (e.g. "Quiver of Arrow"-shaped skills): exactly one
/// weighted group is picked and its items granted together, matching Java's
/// `100 * Rnd.nextDouble()` roulette roll against the raw 0-100 `chance`
/// values.
///
/// The roulette's `roll_f64` reads a forced value `v` as `v / 1_000_000`, so
/// `600_000` → 0.6 → `100 * 0.6 = 60`. (No magic-crit roll: only the damage and
/// heal handlers take one.)
#[test]
fn item_skill_give_item_random_grants_one_weighted_group() {
    let group =
        |chance: f64, item_id: i32, count: i64, (min_enchant, max_enchant)| RestorationGroup {
            chance,
            items: vec![RestorationItem {
                item_id,
                count,
                min_enchant,
                max_enchant,
            }],
        };
    let quiver = vec![
        group(30.0, ARROW, 700, (0, 0)),
        group(50.0, ARROW, 1400, (0, 0)),
        group(20.0, ARROW, 2800, (0, 0)),
    ];
    // Label, groups, RateExtractable, rolls, what is held, its message.
    let cases = [
        (
            "roll 60 lands in the 30..80 (second) slice",
            quiver,
            1.0,
            vec![600_000],
            (ARROW, 1400, 0),
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
        ),
        // `maxEnchant > 0` rolls `Rnd.get(min, max)` (inclusive) onto the
        // created non-stackable item: 3 + 1.
        (
            "an enchant range",
            vec![group(100.0, BLADE, 1, (3, 5))],
            1.0,
            vec![500_000, 1],
            (BLADE, 1, 4),
            sm_ids::YOU_HAVE_OBTAINED_A_S1_S2,
        ),
        // Round 8: `(long) (count * RATE_EXTRACTABLE)`, once the raw count.
        (
            "RateExtractable 2.5",
            vec![group(100.0, ARROW, 3, (0, 0))],
            2.5,
            vec![500_000],
            (ARROW, 7, 0),
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
        ),
    ];
    for (label, groups, rate, rolls, reward, line) in cases {
        let (mut world, mut rx) = granting_world();
        world.cfg.rates.rate_extractable = rate;
        carry_scroll(&mut world, SkillEffect::GiveItemRandom { groups });
        world.force_rolls(rolls);

        use_item(&mut world, USED);

        assert_eq!(held(&world), [reward], "{label}");
        assert_eq!(obtained(&drain(&mut rx)), [line], "{label}");
    }
}
