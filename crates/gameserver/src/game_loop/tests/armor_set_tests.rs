//! `ArmorSetData` — the set bonuses a player gets for wearing matching armor.
//!
//! Driven against the **real dist data** rather than fixtures, because the
//! whole point of the port is the sets a player can actually assemble here,
//! and a synthetic set would not prove the parser reads them.
//!
//! Set 1 (Mithril) is the workhorse: `minimumPieces=2`, required
//! Helmet 47 (head) / Mithril Breastplate 58 (chest) / Mithril Gaiters 59
//! (legs), optional shield Hoplon 628, and skills that between them exercise
//! every gate — `3006` and `3502` level 1 at two pieces, `3502` level 2 at
//! three, one `optional="true"` (`3543`), and `13339` levels 1–5 at
//! `minimumEnchant` 6–10 with three pieces.

use super::*;

use crate::model::components::skills::SkillBook;
use crate::model::components::stats::BaseStats;
use crate::model::inventory::Inventory;

const PLAYER: i32 = 8001;
const CID: u32 = 1;

// Set 1 — Mithril.
const HELMET: i32 = 47;
const BREASTPLATE: i32 = 58;
const GAITERS: i32 = 59;
const HOPLON: i32 = 628;
const SKILL_PLAIN_A: i32 = 3006;
const SKILL_PLAIN_B: i32 = 3502;
const SKILL_OPTIONAL: i32 = 3543;
const SKILL_PLUS_SIX: i32 = 13339;

/// Object ids for the worn pieces; arbitrary but stable per item.
fn oid_of(item_id: i32) -> i32 {
    9000 + item_id
}

fn armor_set_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let root = crate::data::DIST_GAME;
    world.data.item_data = dist::items_owned();
    world.data.armor_sets = crate::data::armor_set_data::ArmorSetData::load_from(root);
    world.data.skill_data = dist::skills_owned();
    assert!(
        !world.data.armor_sets.is_empty(),
        "the dist armor sets loaded"
    );
    (world, db, l)
}

/// Put `item_id` in the bag and equip it through the real item path.
fn equip(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, item_id: i32) {
    let oid = oid_of(item_id);
    {
        let World { objects, data, .. } = world;
        let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
        inv.add_item(&data.item_data, oid, item_id, 1);
    }
    drain(rx);
    items::handle_use_item(world, CID, &use_item_body(oid));
}

/// Unequip a worn piece through the real item path (`UseItem` toggles).
fn unequip(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, item_id: i32) {
    drain(rx);
    items::handle_use_item(world, CID, &use_item_body(oid_of(item_id)));
}

fn has_skill(world: &World, skill_id: i32) -> bool {
    skill_level(world, skill_id) > 0
}

fn skill_level(world: &World, skill_id: i32) -> i32 {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .and_then(|b| b.0.get(&skill_id).copied())
        .unwrap_or(0)
}

/// Set the enchant level of an already-owned instance.
fn set_enchant(world: &mut World, item_id: i32, level: i32) {
    let inv = world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap();
    assert!(
        inv.set_item_enchant_level(item_id, level),
        "item {item_id} is owned"
    );
}

/// **The headline.** A set's passives arrive once their `minimumPieces` are
/// worn — the set's own two for the plain skills, three for the set skill's
/// second level — and leave the moment the set breaks.
#[test]
fn set_passives_arrive_by_piece_count_and_leave_when_the_set_breaks() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    equip(&mut world, &mut rx, HELMET);
    assert!(!has_skill(&world, SKILL_PLAIN_A), "one piece is not a set");

    equip(&mut world, &mut rx, BREASTPLATE);
    assert!(
        has_skill(&world, SKILL_PLAIN_A) && skill_level(&world, SKILL_PLAIN_B) == 1,
        "the second piece completes the set: both plain skills, the set skill at level 1"
    );

    equip(&mut world, &mut rx, GAITERS);
    assert_eq!(
        skill_level(&world, SKILL_PLAIN_B),
        2,
        "the third piece raises the set skill to level 2"
    );

    unequip(&mut world, &mut rx, GAITERS);
    unequip(&mut world, &mut rx, BREASTPLATE);
    assert!(
        !has_skill(&world, SKILL_PLAIN_A) && !has_skill(&world, SKILL_PLAIN_B),
        "breaking the set takes the passives back"
    );
}

/// A broken set takes its passives' **stat effects** back, not just the skills
/// from the book. Found by the parity recorder: after the Wooden set broke the
/// player kept its +41 max HP and +3 P. Def, because the buff of a skill no
/// longer in the book was nobody's to drop.
#[test]
fn breaking_a_set_drops_the_stat_effects_its_skills_carried() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let has_buff = |world: &World, id: i32| {
        world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == id))
    };

    equip(&mut world, &mut rx, HELMET);
    equip(&mut world, &mut rx, BREASTPLATE);
    equip(&mut world, &mut rx, GAITERS);
    let with_set = world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .max_hp;
    assert!(
        has_buff(&world, SKILL_PLAIN_B),
        "the completed set's passive is in effect"
    );

    unequip(&mut world, &mut rx, BREASTPLATE);
    unequip(&mut world, &mut rx, GAITERS);
    assert!(!has_skill(&world, SKILL_PLAIN_B));
    assert!(
        !has_buff(&world, SKILL_PLAIN_B),
        "the passive's effects left with the set"
    );
    let without = world
        .objects
        .get_component::<Vitals>(&PLAYER)
        .unwrap()
        .max_hp;
    assert!(
        without <= with_set,
        "max HP did not grow when the set broke"
    );
}

/// `optional="true"` — the skill needs one of the set's `<optionalItems>` (the
/// shield) on top of the required pieces. Getting the two `<item>` lists
/// confused would either grant this with no shield or count the shield toward
/// `minimumPieces`.
#[test]
fn the_optional_shield_gates_its_own_skill() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    for id in [HELMET, BREASTPLATE, GAITERS] {
        equip(&mut world, &mut rx, id);
    }
    assert!(
        has_skill(&world, SKILL_PLAIN_A),
        "the set itself is complete"
    );
    assert!(
        !has_skill(&world, SKILL_OPTIONAL),
        "no shield, no optional skill"
    );

    equip(&mut world, &mut rx, HOPLON);
    assert!(
        has_skill(&world, SKILL_OPTIONAL),
        "the shield unlocks the optional skill"
    );

    unequip(&mut world, &mut rx, HOPLON);
    assert!(
        !has_skill(&world, SKILL_OPTIONAL),
        "and takes it away again"
    );
    assert!(
        has_skill(&world, SKILL_PLAIN_A),
        "while the plain skills, which never needed it, stay"
    );
}

/// **The gap that started this.** `minimumEnchant` is a floor on the set's
/// *lowest* piece, not on any one of them — a +6/+6/+5 set does not qualify.
#[test]
fn the_plus_six_skill_needs_every_piece_at_six() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    for id in [HELMET, BREASTPLATE, GAITERS] {
        equip(&mut world, &mut rx, id);
    }
    assert!(
        !has_skill(&world, SKILL_PLUS_SIX),
        "a +0 set grants only the unenchanted skills"
    );

    // Two at +6, one at +5: the floor is 5, so still no.
    for id in [HELMET, BREASTPLATE] {
        set_enchant(&mut world, id, 6);
    }
    set_enchant(&mut world, GAITERS, 5);
    // Re-run the listener the way an equip would.
    crate::game_loop::items::armor_sets::refresh_armor_sets(&mut world, PLAYER);
    assert!(
        !has_skill(&world, SKILL_PLUS_SIX),
        "the LOWEST piece decides — +6/+6/+5 is a +5 set"
    );

    set_enchant(&mut world, GAITERS, 6);
    crate::game_loop::items::armor_sets::refresh_armor_sets(&mut world, PLAYER);
    assert_eq!(
        skill_level(&world, SKILL_PLUS_SIX),
        1,
        "every piece at +6 grants the set's enchant skill"
    );

    for id in [HELMET, BREASTPLATE, GAITERS] {
        set_enchant(&mut world, id, 7);
    }
    crate::game_loop::items::armor_sets::refresh_armor_sets(&mut world, PLAYER);
    assert_eq!(
        skill_level(&world, SKILL_PLUS_SIX),
        2,
        "+7 everywhere reaches the next tier"
    );
}

/// Java `Inventory.getArmorMinEnchant` — the byte `UserInfo`/`CharInfo` carry,
/// and what draws the +6 glow. It is 0 while the set is incomplete even if the
/// worn piece is enchanted, because `getLowestSetEnchant` bails on the piece
/// count first.
#[test]
fn the_armor_min_enchant_byte_follows_the_completed_set() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    equip(&mut world, &mut rx, HELMET);
    set_enchant(&mut world, HELMET, 6);
    assert_eq!(
        crate::game_loop::items::armor_sets::max_set_enchant(&world, PLAYER),
        0,
        "an incomplete set reports 0 however enchanted its piece is"
    );

    equip(&mut world, &mut rx, BREASTPLATE);
    set_enchant(&mut world, BREASTPLATE, 4);
    assert_eq!(
        crate::game_loop::items::armor_sets::max_set_enchant(&world, PLAYER),
        4,
        "a complete set reports its lowest piece"
    );
}

/// `<stats>` — flat base-stat bonuses, folded into `BaseStats` the way a henna
/// is. Set 15 (Elven Mithril) is INT −1 / WIT +1 over Mithril Tunic 437 /
/// Mithril Stockings 470 / Elven Mithril Gloves 2450, two pieces making it.
#[test]
fn a_complete_set_adds_its_flat_base_stats() {
    const TUNIC: i32 = 437;
    const STOCKINGS: i32 = 470;
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    let set = world.data.armor_sets.get(15).expect("set 15 loaded");
    assert_eq!(set.stats.int_, -1.0, "set 15 is the INT −1 one");
    assert_eq!(set.stats.wit, 1.0);
    assert_eq!(set.minimum_pieces, 2);

    let before = *world
        .objects
        .get_component::<BaseStats>(&PLAYER)
        .expect("base stats");

    equip(&mut world, &mut rx, TUNIC);
    assert_eq!(
        *world.objects.get_component::<BaseStats>(&PLAYER).unwrap(),
        before,
        "an incomplete set contributes nothing"
    );

    equip(&mut world, &mut rx, STOCKINGS);
    let after = *world.objects.get_component::<BaseStats>(&PLAYER).unwrap();
    assert_eq!(after.wit, before.wit + 1, "WIT +1 on completion");
    assert_eq!(
        after.int_,
        before.int_ - 1,
        "and the INT −1 that pays for it"
    );

    unequip(&mut world, &mut rx, STOCKINGS);
    assert_eq!(
        *world.objects.get_component::<BaseStats>(&PLAYER).unwrap(),
        before,
        "breaking the set restores the base"
    );
}

/// Java grants set skills with `addSkill(skill, false)` — `store = false`, so
/// they never reach `character_skills`. Here the whole `SkillBook` is
/// persisted, so the filter is what keeps them out; without it a set bonus
/// would become permanent the first time the character was saved.
#[test]
fn set_skills_never_reach_the_persisted_skill_book() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);

    for id in [HELMET, BREASTPLATE, GAITERS] {
        equip(&mut world, &mut rx, id);
    }
    assert!(
        has_skill(&world, SKILL_PLAIN_A),
        "the set is granting in-memory"
    );
    assert!(
        world.data.armor_sets.is_armor_set_skill(SKILL_PLAIN_A),
        "and the persistence filter recognises it"
    );

    let saved = build_save_data(&world, PLAYER).expect("save data");
    assert!(
        !saved.skills.iter().any(|&(id, _, _)| id == SKILL_PLAIN_A),
        "a set-granted skill is absent from what gets flushed"
    );
}

/// A character who logs out wearing a set must log back in still wearing its
/// bonus. This is the exact shape that regressed for augment options — worn
/// gear contributed nothing through a relog because only the equip listener
/// ever applied it — and set skills are more exposed, because they are
/// *stripped from the loaded rows* on the way in and exist only if something
/// re-derives them.
#[test]
fn a_worn_set_survives_a_relog() {
    use crate::db::ItemRow;
    use crate::model::inventory::PaperdollSlot;

    let (world, _db, _l) = armor_set_world();
    let mut chr = dummy_char(PLAYER, "Setter");
    let paperdoll = |item_id: i32, slot: PaperdollSlot| ItemRow {
        enchant_level: 6,
        ..item_row(oid_of(item_id), item_id, 1, slot)
    };
    chr.items = vec![
        paperdoll(HELMET, PaperdollSlot::Head),
        paperdoll(BREASTPLATE, PaperdollSlot::Chest),
        paperdoll(GAITERS, PaperdollSlot::Legs),
    ];
    // As if an older build had flushed a set skill into `character_skills`
    // before the filter existed: it must be dropped on load and then re-granted
    // on its own merit, not inherited.
    chr.skills = vec![(SKILL_PLAIN_A, 1, 0), (SKILL_PLUS_SIX, 1, 0)];

    let bundle = Player::from_char(&world.data, &chr);

    assert!(
        bundle.skills.0.contains_key(&SKILL_PLAIN_A),
        "the worn set's plain passive is re-granted at login"
    );
    assert!(
        bundle.skills.0.contains_key(&SKILL_PLUS_SIX),
        "and the +6 skill, since every piece is at +6"
    );

    // Now the same stored rows with the gear *not* worn: the stale skill rows
    // must not survive, or a sold set would leave a permanent bonus.
    let mut naked = dummy_char(PLAYER, "Setter");
    naked.skills = vec![(SKILL_PLAIN_A, 1, 0), (SKILL_PLUS_SIX, 1, 0)];
    let bundle = Player::from_char(&world.data, &naked);
    assert!(
        !bundle.skills.0.contains_key(&SKILL_PLAIN_A)
            && !bundle.skills.0.contains_key(&SKILL_PLUS_SIX),
        "stale set-skill rows are dropped when the set isn't worn"
    );
}

/// Pin what the dist actually loads. `armor_set_world`'s `is_empty` check would
/// pass on a parser that read one set out of 51.
#[test]
fn the_dist_armor_sets_load_as_censused() {
    let (world, _db, _l) = armor_set_world();
    let sets = &world.data.armor_sets;
    assert_eq!(sets.len(), 51, "every <set> in data/stats/armorsets");

    let mithril = sets.get(1).expect("set 1");
    assert_eq!(mithril.minimum_pieces, 2);
    assert_eq!(mithril.required_items, vec![BREASTPLATE, GAITERS, HELMET]);
    assert_eq!(mithril.optional_items, vec![HOPLON]);
    assert_eq!(mithril.skills.len(), 9);

    // The by-item index has to reach a set from any of its pieces, the shield
    // included — Java builds it from `concat(required, optional)`.
    for piece in [HELMET, BREASTPLATE, GAITERS, HOPLON] {
        assert!(
            sets.sets_for_item(piece).contains(&1),
            "item {piece} indexes back to set 1"
        );
    }
}

/// A passive skill the worn item grants itself **and** its enchant option
/// grants again pumps once: Java's `addSkill` keys the skill map by id, so two
/// sources are one skill. The Dragon Pendant Lv. 2 (91245) carries skill 45041
/// on its own `<skills>` row and in its +0 enchant option; the port folded the
/// option's copy into a buff of its own and applied the +20 M. Def. twice.
/// Found by the parity recorder (jewelry scenario).
#[test]
fn a_skill_granted_by_the_item_and_its_option_pumps_once() {
    let (mut world, _db, _l) = armor_set_world();
    // The enchant options are what grant the second copy.
    world.data.options = crate::data::option_data::OptionData::load_from(crate::data::DIST_GAME);
    world.data.enchant_item_options =
        crate::data::enchant_item_options_data::EnchantItemOptionsData::load_from(
            crate::data::DIST_GAME,
            &world.data.item_data,
            &world.data.options,
        );
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let m_def = |w: &World| {
        w.objects
            .get_component::<crate::model::components::stats::CombatStats>(&PLAYER)
            .unwrap()
            .m_def
    };
    let before = m_def(&world);
    equip(&mut world, &mut rx, 91245);
    assert_eq!(
        m_def(&world) - before,
        20.0,
        "the pendant's M. Def. +20, once"
    );
    // Taking it off takes both grants away.
    unequip(&mut world, &mut rx, 91245);
    assert_eq!(m_def(&world), before);
}

/// A shield whose only stats are its block rate and defence still has them: the
/// Young Knight's Shield (95689, every new fighter's) lost both because its
/// `<stats>` block held no other stat, so the block and the `UserInfo` sheet
/// read 0. Found by the parity recorder (`ExUserViewInfoParameter`).
#[test]
fn a_shield_with_only_block_stats_keeps_them() {
    let items = dist::items_owned();
    let stats = items.item_stats(95689).expect("the shield's stats");
    assert_eq!((stats.shield_def, stats.shield_rate), (Some(47), Some(20)));
}

/// Everything the client hears when it puts an item on and takes it off, in
/// Java's `useEquippableItem` order. Found by the parity recorder, which
/// replayed the same clicks on the Java server: the port sent a bare
/// `ExUserInfoEquipSlot`, `UserInfo`, `InventoryUpdate` and nothing else.
#[test]
fn an_equip_click_sends_javas_traffic() {
    use crate::network::server_packets::sm_ids;
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    // The stat broadcast is not sent before the character has entered the world.
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
        .entered_world = true;
    let ops = |packets: &[Vec<u8>]| -> Vec<String> {
        packets
            .iter()
            .map(|p| {
                if p[0] == 0xFE {
                    format!("fe:{:02x}{:02x}", p[2], p[1])
                } else {
                    format!("{:02x}", p[0])
                }
            })
            .collect()
    };

    // Equip: the equip slots, the line, `updateUserInfo` (a `UserInfo` and its
    // three sheets), the `InventoryUpdate`…
    let oid = oid_of(HELMET);
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
        inv.add_item(&data.item_data, oid, HELMET, 1);
    }
    drain(&mut rx);
    items::handle_use_item(&mut world, CID, &use_item_body(oid));
    let on = drain(&mut rx);
    let kinds = ops(&on);
    assert_eq!(kinds[0], "fe:0159", "the equip slots first: {kinds:?}");
    assert_eq!(sm_id(&on[1]), sm_ids::YOU_HAVE_EQUIPPED_YOUR_S1);
    assert_eq!(
        &kinds[2..6],
        ["32", "fe:02b0", "fe:034d", "fe:034e"],
        "UserInfo, then updateUserInfo's three sheets: {kinds:?}"
    );
    assert!(kinds.contains(&"21".to_string()), "the InventoryUpdate");

    // …then, as Java's tasks fall due: the stat broadcast (50 ms) and the
    // equip slots once more (100 ms); the boost stats 300 ms out.
    world.tick += 2;
    apply_due_tasks(&mut world);
    let later = ops(&drain(&mut rx));
    assert!(
        later.contains(&"32".to_string()),
        "the partial UserInfo: {later:?}"
    );
    assert!(
        later.contains(&"fe:0159".to_string()),
        "the delayed equip slots: {later:?}"
    );
    world.tick += 30;
    apply_due_tasks(&mut world);
    let boosts = ops(&drain(&mut rx));
    assert_eq!(
        boosts.iter().filter(|k| *k == "fe:024e").count(),
        3,
        "the three boost rows once the 300 ms task runs: {boosts:?}"
    );

    // Unequip: the line goes out *first*.
    items::handle_use_item(&mut world, CID, &use_item_body(oid));
    let off = drain(&mut rx);
    assert_eq!(sm_id(&off[0]), sm_ids::S1_UNEQUIPPED);
    assert_eq!(ops(&off)[1], "fe:0159");
}

/// A skill a worn item grants goes to the client in `SkillList` and
/// `AcquireSkillList`, once, 300 ms later (`Player.sendSkillList` folds calls).
#[test]
fn an_option_skill_list_goes_out_once_after_300_ms() {
    let (mut world, _db, _l) = armor_set_world();
    world.data.options = crate::data::option_data::OptionData::load_from(crate::data::DIST_GAME);
    world.data.enchant_item_options =
        crate::data::enchant_item_options_data::EnchantItemOptionsData::load_from(
            crate::data::DIST_GAME,
            &world.data.item_data,
            &world.data.options,
        );
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    equip(&mut world, &mut rx, 91245);
    let immediate = drain(&mut rx);
    assert!(
        !immediate.iter().any(|p| p[0] == 0x5F),
        "no SkillList inside the click"
    );
    world.tick += 4;
    apply_due_tasks(&mut world);
    let list = drain(&mut rx);
    assert_eq!(
        list.iter().filter(|p| p[0] == 0x5F).count(),
        1,
        "one SkillList"
    );
    assert_eq!(
        list.iter().filter(|p| p[0] == 0x90).count(),
        1,
        "and one AcquireSkillList"
    );
}
