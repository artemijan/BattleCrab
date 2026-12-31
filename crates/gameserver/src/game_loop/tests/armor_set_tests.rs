use super::*;

use data::model::components::skills::SkillBook;
use data::model::components::stats::BaseStats;

const PLAYER: i32 = 8001;
const CID: u32 = 1;

const HELMET: i32 = 47;
const BREASTPLATE: i32 = 58;
const GAITERS: i32 = 59;
const HOPLON: i32 = 628;
const SKILL_PLAIN_A: i32 = 3006;
const SKILL_PLAIN_B: i32 = 3502;
const SKILL_OPTIONAL: i32 = 3543;
const SKILL_PLUS_SIX: i32 = 3612;

fn oid_of(item_id: i32) -> i32 {
    9000 + item_id
}

fn armor_set_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let root = data::DIST_GAME;
    world.data.item_data = dist::items_owned();
    world.data.armor_sets = data::armor_set_data::ArmorSetData::load_from(root).into();
    world.data.skill_data = dist::skills_owned();
    assert!(
        !world.data.armor_sets.is_empty(),
        "the dist armor sets loaded"
    );
    (world, db, l)
}

fn equip(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, item_id: i32) {
    let oid = oid_of(item_id);
    give_item(world, PLAYER, oid, item_id, 1);
    drain(rx);
    items::handle_use_item(world, CID, &use_item_body(oid));
}

fn unequip(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, item_id: i32) {
    drain(rx);
    items::handle_use_item(world, CID, &use_item_body(oid_of(item_id)));
}

fn equip_again(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, item_id: i32) {
    unequip(world, rx, item_id);
    let worn = world.bag(PLAYER).paperdoll_slot_of(oid_of(item_id));
    assert!(worn.is_some(), "item {item_id} is worn again");
}

fn wearing_the_set() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (world, ..) = armor_set_world();
    let (mut world, mut rx) = with_player(world, PLAYER);
    for id in [HELMET, BREASTPLATE, GAITERS] {
        equip(&mut world, &mut rx, id);
    }
    (world, rx)
}

fn set_enchant(world: &mut World, item_id: i32, level: i32) {
    let inv = world.bag_mut(PLAYER);
    assert!(
        inv.set_item_enchant_level(item_id, level),
        "item {item_id} is owned"
    );
}

#[test]
fn set_passives_follow_the_pieces_and_the_optional_one_the_shield() {
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let plain = |w: &World| [SKILL_PLAIN_A, SKILL_PLAIN_B].map(|id| knows(w, id, PLAYER));
    let optional = |w: &World| knows(w, SKILL_OPTIONAL, PLAYER);

    equip(&mut world, &mut rx, HELMET);
    equip(&mut world, &mut rx, BREASTPLATE);
    assert_eq!(
        plain(&world),
        [false; 2],
        "two of three pieces is not a set"
    );

    equip(&mut world, &mut rx, GAITERS);
    assert_eq!(
        plain(&world),
        [true; 2],
        "the third piece completes the set and grants both plain skills"
    );
    assert!(!optional(&world), "no shield, no optional skill");

    equip(&mut world, &mut rx, HOPLON);
    assert!(optional(&world), "the shield unlocks the optional skill");
    unequip(&mut world, &mut rx, HOPLON);
    assert!(!optional(&world), "and takes it away again");
    assert_eq!(
        plain(&world),
        [true; 2],
        "while the plain skills, which never needed it, stay"
    );

    unequip(&mut world, &mut rx, GAITERS);
    assert_eq!(
        plain(&world),
        [false; 2],
        "breaking the set takes the passives back"
    );
    equip_again(&mut world, &mut rx, HOPLON);
    assert_eq!(plain(&world), [false; 2], "the shield is no third piece");
}

#[test]
fn the_lowest_piece_decides_the_sets_enchant() {
    use crate::game_loop::items::armor_sets::{max_set_enchant, refresh_armor_sets};
    let (mut world, mut rx) = wearing_the_set();
    assert!(
        !knows(&world, SKILL_PLUS_SIX, PLAYER),
        "a +0 set grants only the unenchanted skills"
    );

    unequip(&mut world, &mut rx, GAITERS);
    for id in [HELMET, BREASTPLATE] {
        set_enchant(&mut world, id, 6);
    }
    assert_eq!(
        max_set_enchant(&world, PLAYER),
        0,
        "an incomplete set reports 0 however enchanted its pieces are"
    );

    equip_again(&mut world, &mut rx, GAITERS);
    for (gaiters, plus_six) in [(4, false), (5, false), (6, true)] {
        set_enchant(&mut world, GAITERS, gaiters);
        refresh_armor_sets(&mut world, PLAYER);
        assert_eq!(
            max_set_enchant(&world, PLAYER),
            gaiters,
            "a complete set reports its lowest piece"
        );
        assert_eq!(
            knows(&world, SKILL_PLUS_SIX, PLAYER),
            plus_six,
            "+6/+6/+{gaiters}: the LOWEST piece decides"
        );
    }
}

#[test]
fn a_complete_set_adds_its_flat_base_stats() {
    let (mut world, _db, _l) = armor_set_world();
    world.data.armor_sets = crate::game_loop::testutils::with_datapack_file(
        data::armor_set_data::ARMOR_SET_DIR,
        &format!(
            r#"<list><set id="1" minimumPieces="3">
                <requiredItems>
                    <item id="{HELMET}"/><item id="{BREASTPLATE}"/><item id="{GAITERS}"/>
                </requiredItems>
                <stats>
                    <stat type="STR" val="4"/><stat type="DEX" val="5"/>
                    <stat type="CON" val="-1"/><stat type="INT" val="6"/>
                    <stat type="WIT" val="7"/><stat type="MEN" val="8"/>
                    <stat type="LUC" val="9"/><stat type="CHA" val="10"/>
                </stats>
            </set></list>"#
        ),
        data::armor_set_data::ArmorSetData::load_from,
    )
    .into();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let base = |w: &World| {
        let b = w.comp::<BaseStats>(PLAYER);
        [b.str_, b.dex, b.con, b.int_, b.wit, b.men, b.luc, b.cha]
    };
    let before = base(&world);

    equip(&mut world, &mut rx, HELMET);
    equip(&mut world, &mut rx, BREASTPLATE);
    assert_eq!(base(&world), before, "an incomplete set adds nothing");

    equip(&mut world, &mut rx, GAITERS);
    let after = base(&world);
    let added: [i32; 8] = std::array::from_fn(|i| after[i] - before[i]);
    assert_eq!(added, [4, 5, -1, 6, 7, 8, 9, 10]);

    unequip(&mut world, &mut rx, GAITERS);
    assert_eq!(base(&world), before, "breaking the set restores the base");
}

#[test]
fn set_skills_never_reach_the_persisted_skill_book() {
    let (world, _rx) = wearing_the_set();
    assert!(
        knows(&world, SKILL_PLAIN_A, PLAYER),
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

#[test]
fn a_worn_set_survives_a_relog() {
    use data::model::char_data::ItemRow;
    use data::model::inventory::PaperdollSlot;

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

    let mut naked = dummy_char(PLAYER, "Setter");
    naked.skills = vec![(SKILL_PLAIN_A, 1, 0), (SKILL_PLUS_SIX, 1, 0)];
    let bundle = Player::from_char(&world.data, &naked);
    assert!(
        !bundle.skills.0.contains_key(&SKILL_PLAIN_A)
            && !bundle.skills.0.contains_key(&SKILL_PLUS_SIX),
        "stale set-skill rows are dropped when the set isn't worn"
    );
}

#[test]
fn a_dynasty_set_opens_the_cloak_slot_and_breaking_it_takes_the_cloak_off() {
    const ZAKENS_CLOAK: i32 = 21716;
    const DYNASTY: [i32; 5] = [9416, 9421, 9422, 9423, 9424];
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    set_level(&mut world, PLAYER, 80);
    let cloak_worn = |w: &World| {
        w.bag(PLAYER)
            .equipped_items()
            .iter()
            .any(|i| i.item_id == ZAKENS_CLOAK)
    };

    equip(&mut world, &mut rx, ZAKENS_CLOAK);
    assert!(!cloak_worn(&world), "no set, no cloak slot");

    for piece in DYNASTY {
        equip(&mut world, &mut rx, piece);
    }
    assert!(knows(&world, 3412, PLAYER));
    assert!(crate::game_loop::skills::effects::can_equip_cloak(
        &world, PLAYER
    ));
    unequip(&mut world, &mut rx, ZAKENS_CLOAK);
    assert!(cloak_worn(&world), "the full set opens the slot");

    unequip(&mut world, &mut rx, 9424);
    assert!(!knows(&world, 3412, PLAYER));
    assert!(!cloak_worn(&world), "breaking the set takes the cloak off");
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_CLOAK_HAS_BEEN_UNEQUIPPED_BECAUSE_YOUR_ARMOR_SET_IS_NO_LONGER_COMPLETE
    ));
}

#[test]
fn a_cloak_in_the_bag_turns_usable_with_the_tunic_and_back() {
    const TWILIGHT_TUNIC: i32 = 17350;
    const DIMENSIONAL_CLOAK: i32 = 37093;
    let (mut world, _db, _l) = armor_set_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.player_mut(PLAYER).level = 90;
    let r_grade = world
        .data
        .item_data
        .get(TWILIGHT_TUNIC)
        .unwrap()
        .crystal_type
        .level();
    world.comp_mut::<SkillBook>(PLAYER).0.insert(239, r_grade);
    let cloak = oid_of(DIMENSIONAL_CLOAK);
    give_item(&mut world, PLAYER, cloak, DIMENSIONAL_CLOAK, 1);
    let cloak_row = |world: &World, available: bool| {
        let inv = world.bag(PLAYER);
        let change =
            data::model::inventory::ItemChange::Modified(*inv.by_object_id(cloak).unwrap());
        let owner = network::enter_world::OwnerRows {
            unavailable: if available { vec![] } else { vec![cloak] },
            hidden_visuals: vec![],
        };
        network::enter_world::inventory_update_changes(&world.data, Some(inv), &[change], &owner)
    };

    equip(&mut world, &mut rx, TWILIGHT_TUNIC);
    let usable = cloak_row(&world, true);
    let sent = drain(&mut rx);
    assert!(sent.iter().any(|p| p[..] == usable[..]), "usable at once");

    unequip(&mut world, &mut rx, TWILIGHT_TUNIC);
    let unusable = cloak_row(&world, false);
    let sent = drain(&mut rx);
    assert!(sent.iter().any(|p| p[..] == unusable[..]), "red again");

    equip(&mut world, &mut rx, HELMET);
    let sent = drain(&mut rx);
    assert!(!sent.iter().any(|p| p[..] == unusable[..]));

    unequip(&mut world, &mut rx, TWILIGHT_TUNIC);
    unequip(&mut world, &mut rx, DIMENSIONAL_CLOAK);
    let inv = world.bag(PLAYER);
    assert!(inv.paperdoll_slot_of(cloak).is_some());
}
