//! Death item drops (G20): the karma penalty for dying as a PK, and the
//! gentler drop a monster kill can cause.

use super::*;

use crate::data::item_data::template::ItemTemplate;
use crate::game_loop::character::inventory::get_inventory_items_oids;
use crate::game_loop::items::penalty_items;
use crate::model::Player;
use crate::model::inventory::Inventory;
use crate::model::inventory::PenaltyItems;
use crate::network::client_packets::ex_opcodes as exop;

const VICTIM: i32 = 2001;
const KILLER: i32 = 2002;
const VICTIM_CID: u32 = 1;
const KILLER_CID: u32 = 2;
const LOOT_ITEM: i32 = 8400;

/// Certain drops: every rate at 100 so the rolls can't hide a wiring bug.
fn drop_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    {
        let r = &mut world.cfg.rates;
        r.karma_rate_drop = 100;
        r.karma_rate_drop_item = 100;
        r.karma_rate_drop_equip = 100;
        r.karma_rate_drop_equip_weapon = 100;
        r.karma_drop_limit = 10;
        r.karma_pk_limit = 4;
        r.player_rate_drop = 100;
        r.player_rate_drop_item = 100;
        r.player_rate_drop_equip = 100;
        r.player_rate_drop_equip_weapon = 100;
        r.player_drop_limit = 3;
    }
    (world, db, l)
}

fn give(world: &mut World, oid: i32, item_id: i32, count: i64, obj_id: i32) {
    let World { objects, data, .. } = world;
    objects
        .get_component_mut::<Inventory>(&oid)
        .unwrap()
        .add_item(&data.item_data, obj_id, item_id, count);
}

/// A PK with `pk_kills` past the limit, holding `n` distinct loot stacks.
fn pk_victim(world: &mut World, stacks: i32) {
    {
        let p = world.objects.get_component_mut::<Player>(&VICTIM).unwrap();
        p.reputation = -1000;
        p.pk_kills = 10;
    }
    for i in 0..stacks {
        give(world, VICTIM, LOOT_ITEM + i, 1, 0x6000_0000 + i);
    }
}

fn inventory_len(world: &World, oid: i32) -> usize {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map(|i| i.items().len())
        .unwrap_or(0)
}

/// What the death took: the victim's penalty bag.
fn penalty_count(world: &World) -> usize {
    world
        .objects
        .get_component::<crate::model::inventory::PenaltyItems>(&VICTIM)
        .map_or(0, |b| b.items.items().len())
}

fn register_loot(world: &mut World, stacks: i32) {
    for i in 0..stacks {
        let mut t = crate::data::item_data::template::ItemTemplate {
            item_id: LOOT_ITEM + i,
            name: format!("Loot {i}"),
            ..items_tests_template()
        };
        t.type2 = 5; // not a weapon, not a quest item
        world.data.item_data.insert_for_test(t);
    }
}

/// Minimal etc-item template shared by the fixtures.
fn items_tests_template() -> crate::data::item_data::template::ItemTemplate {
    crate::data::item_data::template::ItemTemplate {
        allow_self_resurrection: false,
        attributes: Default::default(),
        additional_name: String::new(),
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: crate::data::item_data::kinds::ActionType::Other,
        item_id: 0,
        name: String::new(),
        kind: crate::data::item_data::kinds::ItemKind::Etc,
        crystal_type: crate::data::item_data::kinds::CrystalType::None,
        blessed: false,
        immortality_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        body_part: 0,
        weight: 0,
        is_stackable: true,
        is_infinite: false,
        type1: 0,
        type2: 5,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: crate::data::item_data::kinds::ItemHandler::None,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        etc_item_type: crate::data::item_data::kinds::EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        gear_score: 0,
        is_magic_weapon: false,
        is_appearanceable: false,
    }
}

fn kill_by_player(world: &mut World) {
    crate::game_loop::death::player_do_die(world, VICTIM, KILLER);
}

// ---------------------------------------------------------------------------

/// A repeat **PK** killed by another player scatters their inventory.
#[test]
fn pk_killed_by_player_drops_items() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    register_loot(&mut world, 2);
    pk_victim(&mut world, 2);
    assert_eq!(inventory_len(&world, VICTIM), 2);

    kill_by_player(&mut world);

    assert_eq!(inventory_len(&world, VICTIM), 0, "the PK lost their loot");
    assert_eq!(penalty_count(&world), 2, "and it is in the penalty bag");
}

/// A **clean** player killed by a player drops nothing — this is a karma
/// penalty, not general looting.
#[test]
fn clean_player_killed_by_player_drops_nothing() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    register_loot(&mut world, 2);
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6000_0000);

    kill_by_player(&mut world);

    assert_eq!(
        inventory_len(&world, VICTIM),
        1,
        "a clean victim keeps everything"
    );
    assert_eq!(penalty_count(&world), 0);
}

/// A PK below `MinimumPKRequiredToDrop` is still spared.
#[test]
fn pk_below_the_limit_drops_nothing() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    register_loot(&mut world, 1);
    pk_victim(&mut world, 1);
    world
        .objects
        .get_component_mut::<Player>(&VICTIM)
        .unwrap()
        .pk_kills = 1; // < 4

    kill_by_player(&mut world);

    assert_eq!(
        inventory_len(&world, VICTIM),
        1,
        "not enough PKs to be punished"
    );
}

/// Dying to a **monster** uses the player rates — a clean player can still
/// lose something.
#[test]
fn monster_kill_uses_the_player_rates() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    register_loot(&mut world, 2);
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6000_0000);

    crate::game_loop::death::player_do_die(&mut world, VICTIM, NPC_OID);

    assert_eq!(
        inventory_len(&world, VICTIM),
        0,
        "a monster kill can cost items"
    );
    assert_eq!(penalty_count(&world), 1);
}

/// The drop count is capped by the configured limit.
#[test]
fn drop_count_is_capped_by_the_limit() {
    let (mut world, _db, _l) = drop_world();
    world.cfg.rates.karma_drop_limit = 2;
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    register_loot(&mut world, 5);
    pk_victim(&mut world, 5);

    kill_by_player(&mut world);

    assert_eq!(penalty_count(&world), 2, "capped at the drop limit");
    assert_eq!(inventory_len(&world, VICTIM), 3, "the rest is kept");
}

/// Adena and quest items never drop, however deep the karma.
#[test]
fn adena_and_quest_items_never_drop() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);

    // Adena plus a quest item.
    let mut adena = items_tests_template();
    adena.item_id = crate::data::item_data::ADENA_ID;
    adena.name = "Adena".into();
    world.data.item_data.insert_for_test(adena);
    let mut quest = items_tests_template();
    quest.item_id = LOOT_ITEM;
    quest.name = "Quest Item".into();
    quest.is_quest_item = true;
    world.data.item_data.insert_for_test(quest);

    {
        let p = world.objects.get_component_mut::<Player>(&VICTIM).unwrap();
        p.reputation = -1000;
        p.pk_kills = 10;
    }
    give(
        &mut world,
        VICTIM,
        crate::data::item_data::ADENA_ID,
        5000,
        0x6100_0000,
    );
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6100_0001);

    kill_by_player(&mut world);

    assert_eq!(
        penalty_count(&world),
        0,
        "neither adena nor quest items fall"
    );
    assert_eq!(inventory_len(&world, VICTIM), 2);
}

/// Items the datapack marks `is_dropable="false"` — the bound reward boxes such
/// as *Mage Class Equipment Set (10-day)* (15195) — survive a PK death, and so
/// do time-limited items. Java filters both in `Player.onDieDropItem`.
#[test]
fn bound_and_time_limited_items_never_drop() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);

    // A bound reward box: untradable / undroppable / unsellable, a time-limited
    // item, and a plain droppable item as the control.
    let mut bound = items_tests_template();
    bound.item_id = LOOT_ITEM;
    bound.name = "Mage Class Equipment Set".into();
    bound.trade_flags.dropable = false;
    bound.trade_flags.tradable = false;
    bound.is_sellable = false;
    world.data.item_data.insert_for_test(bound);
    let mut limited = items_tests_template();
    limited.item_id = LOOT_ITEM + 1;
    limited.name = "Time Limited".into();
    limited.time = 14400;
    world.data.item_data.insert_for_test(limited);
    let mut plain = items_tests_template();
    plain.item_id = LOOT_ITEM + 2;
    plain.name = "Plain Loot".into();
    world.data.item_data.insert_for_test(plain);

    pk_victim(&mut world, 0);
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6200_0000);
    give(&mut world, VICTIM, LOOT_ITEM + 1, 1, 0x6200_0001);
    give(&mut world, VICTIM, LOOT_ITEM + 2, 1, 0x6200_0002);

    kill_by_player(&mut world);

    assert_eq!(penalty_count(&world), 1, "only the ordinary item is taken");
    let kept: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&VICTIM)
        .unwrap()
        .items()
        .iter()
        .map(|it| it.item_id)
        .collect();
    assert_eq!(kept.len(), 2, "the bound box and the timed item are kept");
    assert!(kept.contains(&LOOT_ITEM), "the bound box stayed");
    assert!(kept.contains(&(LOOT_ITEM + 1)), "the timed item stayed");
}

/// Arena deaths cost nothing when another player did the killing.
#[test]
fn pvp_zone_death_drops_nothing() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    register_loot(&mut world, 1);
    pk_victim(&mut world, 1);
    world
        .objects
        .get_component_mut::<model::components::space::ZoneFlags>(&VICTIM)
        .unwrap()
        .mask = crate::data::zone_data::ZoneKind::Pvp.bit();

    kill_by_player(&mut world);

    assert_eq!(inventory_len(&world, VICTIM), 1, "arena deaths are free");
}

/// **A shadow item never drops on death.** Java's filter is `isShadowItem() ||
/// isTimeLimitedItem() || !isDropable() || ADENA || TYPE2_QUEST`, and this port
/// implemented every leg *except* the first — so a Shadow weapon scattered on a
/// karma death where retail keeps it. 295 shadow items are reachable on this
/// chronicle.
///
/// The half that makes this more than a one-line filter: `isShadowItem()` is
/// `_mana >= 0` on the **item instance**, not a template property. Two copies
/// of the same item id can differ, which is why the test gives the victim two
/// stacks of one id and expects exactly the un-manaed one to fall.
#[test]
fn a_shadow_item_is_never_dropped_on_death() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    pk_victim(&mut world, 0);
    // A **non-stackable** template, like every real shadow item (they are
    // weapons and armour): two `give`s must yield two instances, not one
    // stack of two, or the instance-vs-template distinction this test exists
    // to prove cannot be set up at all.
    {
        let mut t = crate::data::item_data::template::ItemTemplate {
            item_id: LOOT_ITEM,
            name: "Shadow Weapon".into(),
            ..items_tests_template()
        };
        t.type2 = 5;
        t.is_stackable = false;
        world.data.item_data.insert_for_test(t);
    }

    // Two instances of the *same* template: one ordinary, one shadow.
    let plain_oid = 0x6100_0000;
    let shadow_oid = 0x6100_0001;
    give(&mut world, VICTIM, LOOT_ITEM, 1, plain_oid);
    give(&mut world, VICTIM, LOOT_ITEM, 1, shadow_oid);
    // `Item._mana >= 0` is what makes an instance shadow.
    world
        .objects
        .get_component_mut::<Inventory>(&VICTIM)
        .unwrap()
        .set_mana_left(shadow_oid, 20);
    // Drop everything that is eligible.
    world.cfg.rates.karma_drop_limit = 10;
    world.clear_forced_rolls();
    world.force_rolls([0; 32]);

    kill_by_player(&mut world);

    let still_held: Vec<i32> = get_inventory_items_oids(&world, VICTIM);
    assert!(
        still_held.contains(&shadow_oid),
        "the shadow instance is kept, like retail: {still_held:x?}"
    );
    assert!(
        !still_held.contains(&plain_oid),
        "while the ordinary copy of the same item id drops: {still_held:x?}"
    );
}

/// `PVP.ini`'s two lists: 30 item ids a dying PK never scatters (adena, the
/// hero weapons and circlet, the newbie gear), and 12 pet ids. Without them a
/// PK's corpse handed a hero weapon to whoever killed them.
#[test]
fn the_non_droppable_lists_survive_a_pk_death() {
    /// One PK death with the two lists either populated or empty; returns
    /// `(items kept, items taken)`.
    fn kill_with_lists(listed: bool) -> (usize, usize) {
        // Two listed ids — one from each list — and one ordinary item beside
        // them.
        const HERO_WEAPON: i32 = 6611; // `ListOfNonDroppableItems`
        const WOLF_COLLAR: i32 = 2375; // `ListOfPetItems`

        let (mut world, _db, _l) = drop_world();
        let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
        let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
        for id in [HERO_WEAPON, WOLF_COLLAR] {
            world.data.item_data.insert_for_test(ItemTemplate {
                item_id: id,
                name: format!("Listed {id}"),
                ..items_tests_template()
            });
        }
        if listed {
            world.cfg.rates.karma_nondroppable_items = vec![HERO_WEAPON];
            world.cfg.rates.karma_nondroppable_pet_items = vec![WOLF_COLLAR];
        }
        register_loot(&mut world, 1);
        pk_victim(&mut world, 1);
        give(&mut world, VICTIM, HERO_WEAPON, 1, 0x6100_0000);
        give(&mut world, VICTIM, WOLF_COLLAR, 1, 0x6100_0001);
        assert_eq!(inventory_len(&world, VICTIM), 3);

        kill_by_player(&mut world);
        (inventory_len(&world, VICTIM), penalty_count(&world))
    }

    assert_eq!(
        kill_with_lists(true),
        (2, 1),
        "the two listed items stay; only the ordinary loot falls"
    );
    // Emptying the lists is what an operator editing `PVP.ini` does, and it
    // has to reach the filter.
    assert_eq!(kill_with_lists(false), (0, 3), "unlisted, everything drops");
}

/// `Item.isDropable` on a karma death: a "Sealed" item drops though its
/// template does not, and an item an appearance stone changed stays.
#[test]
fn a_sealed_item_drops_and_a_changed_look_stays_on_a_pk_death() {
    let (mut world, _db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    let mut sealed = items_tests_template();
    sealed.item_id = LOOT_ITEM;
    sealed.additional_name = "Sealed".into();
    sealed.trade_flags.dropable = false;
    world.data.item_data.insert_for_test(sealed);
    let mut looked = items_tests_template();
    looked.item_id = LOOT_ITEM + 1;
    world.data.item_data.insert_for_test(looked);

    pk_victim(&mut world, 0);
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6300_0000);
    give(&mut world, VICTIM, LOOT_ITEM + 1, 1, 0x6300_0001);
    world
        .objects
        .get_component_mut::<Inventory>(&VICTIM)
        .unwrap()
        .set_visual(0x6300_0001, 94026, 0);

    kill_by_player(&mut world);

    let kept: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&VICTIM)
        .unwrap()
        .items()
        .iter()
        .map(|it| it.item_id)
        .collect();
    assert_eq!(kept, [LOOT_ITEM + 1], "the sealed item dropped");
    assert_eq!(penalty_count(&world), 1);
}

// ---------------------------------------------------------------------------
// The penalty bag (`addPenaltyItem`, `ExRequestPenaltyItemList`/`Restore`)
// ---------------------------------------------------------------------------

const NOW: i64 = 1_700_000_123_456;

fn bag(world: &World) -> &PenaltyItems {
    world
        .objects
        .get_component::<PenaltyItems>(&VICTIM)
        .unwrap()
}

fn register_currency(world: &mut World, item_id: i32) {
    let mut t = items_tests_template();
    t.item_id = item_id;
    t.name = format!("Currency {item_id}");
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
}

fn i32_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

/// The death broadcasts where each item fell, tells the victim the list
/// size, and writes an `item_restore` row for the day with the killer.
#[test]
fn a_death_puts_the_items_in_the_penalty_bag() {
    let (mut world, mut db, _l) = drop_world();
    world.forced_now_millis = Some(NOW);
    let mut v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    let _k = ingame_caster(&mut world, KILLER_CID, KILLER, 50, 0);
    register_loot(&mut world, 1);
    pk_victim(&mut world, 1);
    drain(&mut v);
    drain_db(&mut db);

    kill_by_player(&mut world);

    let out = drain(&mut v);
    let drop = out
        .iter()
        .find(|p| is_ex(p, 0x2A1))
        .expect("ExPenaltyItemDrop");
    assert_eq!(i32_at(drop, 15), LOOT_ITEM);
    let info = out
        .iter()
        .find(|p| is_ex(p, 0x2A9))
        .expect("ExPenaltyItemInfo");
    assert_eq!((i32_at(info, 3), i32_at(info, 7)), (1, 1));
    assert_eq!(bag(&world).list.len(), 1);
    assert_eq!(bag(&world).list[0].killer_object_id, KILLER);
    let row = drain_db(&mut db).into_iter().find_map(|c| match c {
        db::DbCommand::InsertItemRestore {
            owner_id,
            object_id,
            date_lost,
            killer_obj,
        } => Some((owner_id, object_id, date_lost, killer_obj)),
        _ => None,
    });
    assert_eq!(
        row,
        Some((
            VICTIM,
            0x6000_0000,
            format!("{} 00:00:00", commons::util::format_date(NOW)),
            KILLER
        ))
    );
}

/// A monster's kill is stored as killer -1, and a limit of 0 still takes
/// one item.
#[test]
fn a_monster_kill_has_no_killer_and_a_zero_limit_takes_one() {
    let (mut world, _db, _l) = drop_world();
    world.cfg.rates.player_drop_limit = 0;
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    register_loot(&mut world, 3);
    for i in 0..3 {
        give(&mut world, VICTIM, LOOT_ITEM + i, 1, 0x6000_0000 + i);
    }

    crate::game_loop::death::player_do_die(&mut world, VICTIM, NPC_OID);

    assert_eq!(penalty_count(&world), 1);
    assert_eq!(bag(&world).list[0].killer_object_id, -1);
}

/// The 31st item pushes out the oldest, leaving its row ownerless.
#[test]
fn a_full_penalty_list_pushes_out_the_oldest() {
    let (mut world, mut db, _l) = drop_world();
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    register_loot(&mut world, 31);
    for i in 0..31 {
        give(&mut world, VICTIM, LOOT_ITEM + i, 1, 0x6000_0000 + i);
        penalty_items::add_penalty_item(&mut world, VICTIM, 0x6000_0000 + i, KILLER);
    }
    assert_eq!(bag(&world).list.len(), 30);
    assert_eq!(bag(&world).list[0].item_object_id, 0x6000_0001);
    assert!(bag(&world).items.by_object_id(0x6000_0000).is_none());
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::OrphanItem {
            object_id: 0x6000_0000
        }
    )));
}

/// The list window: newest first, with the prices and Java's constants.
/// An entry whose item is gone stops the window being sent.
#[test]
fn the_penalty_list_is_newest_first() {
    let (mut world, _db, _l) = drop_world();
    world.forced_now_millis = Some(NOW);
    let mut v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    register_loot(&mut world, 2);
    for i in 0..2 {
        give(&mut world, VICTIM, LOOT_ITEM + i, 1, 0x6000_0000 + i);
        penalty_items::add_penalty_item(&mut world, VICTIM, 0x6000_0000 + i, KILLER);
    }
    drain(&mut v);
    on_packet(
        &mut world,
        VICTIM_CID,
        ex_packet(exop::EX_PENALTY_ITEM_LIST, &[]),
    );
    let pkt = find_ex_opcode(&mut v, 0x2A2).unwrap();
    assert_eq!(i32_at(&pkt, 3), 2);
    // Row: oid, time, adena (8), lcoin, 49, 0, short, item id …
    assert_eq!(i32_at(&pkt, 7), 0x6000_0001);
    assert_eq!(i32_at(&pkt, 11), (NOW / 1000) as i32);
    assert_eq!(i32_at(&pkt, 23), 100);
    assert_eq!(i32_at(&pkt, 27), 49);
    assert_eq!(i32_at(&pkt, 37), LOOT_ITEM + 1);

    world
        .objects
        .get_component_mut::<PenaltyItems>(&VICTIM)
        .unwrap()
        .items
        .remove_by_object_id(0x6000_0000, 1);
    on_packet(
        &mut world,
        VICTIM_CID,
        ex_packet(exop::EX_PENALTY_ITEM_LIST, &[]),
    );
    assert!(find_ex_opcode(&mut v, 0x2A2).is_none());
}

fn restore_body(object_id: i32, adena: bool) -> Vec<u8> {
    let mut b = object_id.to_le_bytes().to_vec();
    b.push(u8::from(adena));
    b
}

/// Buying back with adena: the item returns, the killer is mailed the
/// price from the victim, and the row goes.
#[test]
fn restoring_with_adena_returns_the_item_and_pays_the_killer() {
    let (mut world, mut db, _l) = drop_world();
    world.id_pool = 0x5000_0000..0x5000_0100;
    let mut v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    register_loot(&mut world, 1);
    register_currency(&mut world, crate::data::item_data::ADENA_ID);
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6000_0000);
    give(
        &mut world,
        VICTIM,
        crate::data::item_data::ADENA_ID,
        150,
        0x6100_0000,
    );
    penalty_items::add_penalty_item(&mut world, VICTIM, 0x6000_0000, KILLER);
    drain(&mut v);
    drain_db(&mut db);

    on_packet(
        &mut world,
        VICTIM_CID,
        ex_packet(
            exop::EX_PENALTY_ITEM_RESTORE,
            &restore_body(0x6000_0000, true),
        ),
    );

    let inv = world.objects.get_component::<Inventory>(&VICTIM).unwrap();
    assert!(inv.by_object_id(0x6000_0000).is_some());
    assert_eq!(inv.adena(), 50);
    assert!(bag(&world).list.is_empty());
    assert!(bag(&world).items.items().is_empty());
    let mail = world.mail.inbox(KILLER);
    assert_eq!(mail.len(), 1);
    assert_eq!(mail[0].sender_id, VICTIM);
    assert_eq!(mail[0].subject, "Penalty Item Reward!");
    let att = world.mail.attachments.get(&mail[0].id).unwrap();
    assert_eq!(att.count_of(crate::data::item_data::ADENA_ID), 100);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteItemRestore {
            object_id: 0x6000_0000
        }
    )));
    let out = drain(&mut v);
    assert!(out.iter().any(|p| is_ex(p, 0x2A3)));
    assert!(out.iter().any(|p| is_ex(p, 0x2A2)));
    assert!(out.iter().any(|p| is_ex(p, 0x2A9)));
}

/// Short of L-Coin: `NOT_ENOUGH`, and the item stays in the bag.
#[test]
fn restoring_without_lcoin_says_not_enough() {
    let (mut world, _db, _l) = drop_world();
    let mut v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 0, 0);
    register_loot(&mut world, 1);
    give(&mut world, VICTIM, LOOT_ITEM, 1, 0x6000_0000);
    penalty_items::add_penalty_item(&mut world, VICTIM, 0x6000_0000, -1);
    drain(&mut v);

    on_packet(
        &mut world,
        VICTIM_CID,
        ex_packet(
            exop::EX_PENALTY_ITEM_RESTORE,
            &restore_body(0x6000_0000, false),
        ),
    );

    assert!(has_sm(
        &drain(&mut v),
        crate::network::server_packets::sm_ids::NOT_ENOUGH
    ));
    assert_eq!(bag(&world).list.len(), 1);
}

/// A stored `dateLost` reads back as its day at midnight.
#[test]
fn a_stored_date_lost_reads_back_at_midnight() {
    let day = NOW - NOW.rem_euclid(86_400_000);
    assert_eq!(
        penalty_items::parse_date_lost(&format!("{} 00:00:00", commons::util::format_date(NOW))),
        day
    );
    assert_eq!(
        penalty_items::parse_date_lost("2024-03-05 17:30:00"),
        commons::util::days_from_civil(2024, 3, 5) * 86_400_000
    );
}
