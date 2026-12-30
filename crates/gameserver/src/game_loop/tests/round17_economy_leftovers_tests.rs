//! Round 17, core-model batch 20 ("economy leftovers"): augment option traits,
//! drop protection, the merchant/warehouse auto-attack rule, the enchant item
//! checks, the buy-list row, the clan-mission reward lock and the town
//! gatekeeper's nearest-castle siege check.

use super::*;
use crate::game_loop::items::ground_items;
use crate::game_loop::stats::options;
use data::enchant_data::{EnchantData, EnchantScroll, TargetGates};
use data::item_data::kinds::{CrystalType, ItemKind};
use data::item_data::template::ItemTemplate;
use data::model::components::skills::Buffs;
use data::model::components::stats::{AttackTraits, DefenceTraits};
use data::model::skill::effects::StatModifierEffect;
use data::model::skill::traits::TraitType;
use data::model::stats::{Stat, StatModifierType};
use data::option_data::OptionEntry;

const PLAYER: i32 = 9170;

fn option_buffs(world: &World, oid: i32) -> usize {
    world.objects.get_component::<Buffs>(&oid).map_or(0, |b| {
        b.0.iter().filter(|x| x.skill_id < -1_000_000).count()
    })
}

fn attack_trait(world: &World, oid: i32, t: TraitType) -> Option<f64> {
    world
        .objects
        .get_component::<AttackTraits>(&oid)
        .and_then(|a| a.values.get(&t).copied())
}

fn defence_trait(world: &World, oid: i32, t: TraitType) -> Option<f64> {
    world
        .objects
        .get_component::<DefenceTraits>(&oid)
        .and_then(|d| d.resist.get(&t).copied())
}

/// An option carrying a stat, an attack trait and a defence trait.
fn trait_option(id: i32) -> OptionEntry {
    OptionEntry {
        id,
        effects: vec![StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount: 100.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        }],
        attack_traits: vec![(TraitType::Sleep, 0.2)],
        defence_traits: vec![(TraitType::Hold, 0.1)],
        ..Default::default()
    }
}

/// The dist's trait options load their traits: `helios_opt` 30800 is
/// "Sleep Attack Success Rate +20%".
#[test]
fn the_dist_trait_options_carry_their_traits() {
    let data = data::option_data::OptionData::load_from(data::DIST_GAME);
    let o = data.get(30800).expect("option 30800");
    assert_eq!(o.attack_traits, vec![(TraitType::Sleep, 0.2)]);
    assert!(o.has_effects());
}

/// `Options.apply` runs `AttackTrait.onStart`/`DefenceTrait.onStart` for an
/// option's trait effects, and `Options.remove` their `onExit`. Before round
/// 17 the trait options (340 + 672 on the dist) did nothing.
#[test]
fn an_option_merges_its_traits_while_on() {
    let (mut world, ..) = test_world();
    world.data.options.insert_for_test(trait_option(90001));
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);

    options::apply_option_id(&mut world, PLAYER, 90001);
    assert_eq!(attack_trait(&world, PLAYER, TraitType::Sleep), Some(1.2));
    assert_eq!(defence_trait(&world, PLAYER, TraitType::Hold), Some(0.1));
    assert_eq!(option_buffs(&world, PLAYER), 1);

    options::remove_option_ids(&mut world, PLAYER, &[90001]);
    assert_eq!(attack_trait(&world, PLAYER, TraitType::Sleep), None);
    assert_eq!(defence_trait(&world, PLAYER, TraitType::Hold), None);
    assert_eq!(option_buffs(&world, PLAYER), 0);
}

/// `EffectList.addOption` keeps one info per option id. The port used to push
/// a second stat buff; Java leaked the first info's traits (J, fixed). Two
/// applies and one removal leave nothing behind.
#[test]
fn the_same_option_twice_is_held_once() {
    let (mut world, ..) = test_world();
    world.data.options.insert_for_test(trait_option(90002));
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);

    options::apply_option_id(&mut world, PLAYER, 90002);
    options::apply_option_id(&mut world, PLAYER, 90002);
    assert_eq!(option_buffs(&world, PLAYER), 1, "one stat buff");
    assert_eq!(attack_trait(&world, PLAYER, TraitType::Sleep), Some(1.2));

    options::remove_option_ids(&mut world, PLAYER, &[90002]);
    assert_eq!(option_buffs(&world, PLAYER), 0);
    assert_eq!(attack_trait(&world, PLAYER, TraitType::Sleep), None);
    assert_eq!(defence_trait(&world, PLAYER, TraitType::Hold), None);
}

/// A drop item template for the protection tests.
fn loot_template(world: &mut World, item_id: i32) {
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id,
        name: "Loot".into(),
        kind: ItemKind::Etc,
        is_stackable: true,
        price: 10,
        ..Default::default()
    });
}

fn ground_item_of(world: &World, item_id: i32) -> Option<i32> {
    world
        .ground_item_regions
        .values()
        .flat_map(|v| v.iter().copied())
        .find(|oid| {
            world
                .objects
                .get_component::<model::components::commerce::GroundItem>(oid)
                .is_some_and(|g| g.item_id == item_id)
        })
}

/// `Npc.dropItem(creature, …)` → `DropProtection.protect(creature)`: for 15 s
/// only the killer and the killer's party may pick the drop up — even with
/// `AutoLoot` on, where `createItem` sets no owner at all.
#[test]
fn an_npc_drop_is_protected_for_the_killers_party() {
    const LOOT: i32 = 91701;
    const NPC: i32 = 91702;
    let (mut world, ..) = test_world();
    world.cfg.character.auto_loot = true;
    world.id_pool = 0x2170_0000..0x2170_1000;
    loot_template(&mut world, LOOT);
    add_test_npc(&mut world, NPC, 20001, "Monster", 10, 0, 0, 0);
    let mut stranger_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    let _killer_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _mate_rx = ingame_player(&mut world, 3, 3003, 0, 0, 0);
    make_party(
        &mut world,
        &[3001, 3003],
        data::model::party::LootRule::FindersKeepers,
    );
    drain(&mut stranger_rx);

    world.force_rolls([70, 70]);
    ground_items::drop_item_from_npc(&mut world, NPC, LOOT, 1, 3001);
    let ground = ground_item_of(&world, LOOT).expect("the drop");
    let g = world
        .objects
        .get_component::<model::components::commerce::GroundItem>(&ground)
        .unwrap()
        .clone();
    assert_eq!(g.owner_id, 0, "AutoLoot on: createItem names no owner");
    assert_eq!(
        (g.protect_owner, g.protect_until_tick),
        (3001, world.tick + 150)
    );

    // A stranger is refused with "You have failed to pick up $s1".
    ground_items::pickup_ground_item(&mut world, 2, 3002, ground);
    assert!(
        ids_after_opcode(
            &drain(&mut stranger_rx),
            server_packets::opcodes::SYSTEM_MESSAGE
        )
        .contains(&server_packets::sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1)
    );
    assert_eq!(count_of_item(&world, 3002, LOOT), 0);

    // The killer's party mate may take it.
    ground_items::pickup_ground_item(&mut world, 3, 3003, ground);
    assert_eq!(count_of_item(&world, 3003, LOOT), 1);
}

/// The protection lapses after 15 s.
#[test]
fn drop_protection_lapses_after_15_seconds() {
    const LOOT: i32 = 91703;
    const NPC: i32 = 91704;
    let (mut world, ..) = test_world();
    world.cfg.character.auto_loot = true;
    world.id_pool = 0x2171_0000..0x2171_1000;
    loot_template(&mut world, LOOT);
    add_test_npc(&mut world, NPC, 20001, "Monster", 10, 0, 0, 0);
    let _killer_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _stranger_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);

    world.force_rolls([70, 70]);
    ground_items::drop_item_from_npc(&mut world, NPC, LOOT, 1, 3001);
    let ground = ground_item_of(&world, LOOT).expect("the drop");
    world.tick += 150;
    ground_items::pickup_ground_item(&mut world, 2, 3002, ground);
    assert_eq!(count_of_item(&world, 3002, LOOT), 1);
}

/// `Merchant.isAutoAttackable` / `Warehouse.isAutoAttackable` (and the
/// merchant subclasses): open to a monster, not to a player.
#[test]
fn a_monster_may_attack_merchants_and_warehouse_keepers() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, 91710, 20001, "Monster", 10, 0, 0, 0);
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let attackable = crate::game_loop::combat::target::attackable::is_auto_attackable;
    for (oid, npc_id, kind) in [
        (91711, 30002, "Merchant"),
        (91712, 30003, "Warehouse"),
        (91713, 30004, "Teleporter"),
        (91714, 30005, "Fisherman"),
        (91715, 30006, "PetManager"),
    ] {
        add_test_npc(&mut world, oid, npc_id, kind, 10, 50, 0, 0);
        assert!(attackable(&world, 91710, oid), "{kind}");
        assert!(!attackable(&world, PLAYER, oid), "{kind} by a player");
    }
}

fn weapon(enchant_limit: i32) -> ItemTemplate {
    ItemTemplate {
        item_id: 91720,
        kind: ItemKind::Weapon,
        type2: data::item_data::TYPE2_WEAPON,
        crystal_type: CrystalType::A,
        enchant_enabled: true,
        enchant_limit,
        ..Default::default()
    }
}

fn scroll() -> EnchantScroll {
    EnchantScroll {
        id: 729,
        target_grade: CrystalType::A,
        min_enchant: 0,
        max_enchant: 127,
        safe_enchant: 0,
        bonus_rate: 0.0,
        scroll_group_id: 0,
        random_min: 1,
        random_max: 1,
        item_ids: Default::default(),
    }
}

/// `AbstractEnchantItem.isValid` refuses an item at its template enchant
/// limit whatever `DisableOverEnchanting` says; the port had gated it on the
/// config.
#[test]
fn an_item_at_its_enchant_limit_is_never_valid() {
    let data = EnchantData::empty();
    let gates = TargetGates::default();
    assert!(data.is_target_valid(&scroll(), true, &weapon(10), 9, gates));
    assert!(!data.is_target_valid(&scroll(), true, &weapon(10), 10, gates));
    assert!(data.is_target_valid(&scroll(), true, &weapon(0), 10, gates));
}

/// `EnchantScroll.addItem(id, altScrollGroupId)`: a whitelisted item reads its
/// own scroll group when the row names one.
#[test]
fn a_whitelisted_item_reads_its_alternative_scroll_group() {
    let mut s = scroll();
    s.scroll_group_id = 3;
    s.item_ids.insert(1, 7);
    s.item_ids.insert(2, 3);
    assert_eq!(s.scroll_group_for(1), 7);
    assert_eq!(s.scroll_group_for(2), 3);
    assert_eq!(s.scroll_group_for(99), 3);
}

/// `ItemInfo(Product)`: the custom types are the template's type1/type2, the
/// mana -1 and the time -9999.
#[test]
fn a_buy_list_row_writes_the_product_item_info() {
    let (mut world, ..) = test_world();
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: 91730,
        kind: ItemKind::Etc,
        type1: 4,
        type2: 5,
        ..Default::default()
    });
    let list = data::buy_list_data::BuyList {
        list_id: 1,
        npcs: vec![],
        products: vec![data::buy_list_data::Product::unlimited(91730, 100, 0)],
    };
    let inv = data::model::inventory::Inventory::new();
    let p = network::trade::buy_list(&list, &inv, &world.data, 0.0, 1.0, |_| 0);
    // ex opcode (1 + 2), type 4, adena 8, list id 4, slots 4, count 2.
    let row = 3 + 4 + 8 + 4 + 4 + 2;
    // mask 1, oid 4, item id 4, T1 1, count 8 → type2 at +18.
    assert_eq!(p[row + 18], 5, "type2");
    assert_eq!(p[row + 19], 4, "custom type 1 = template type1");
    // equipped 2, body part 8, enchant 1 → custom type 2 at +31.
    assert_eq!(p[row + 31], 5, "custom type 2 = template type2");
    let i32_at = |o: usize| i32::from_le_bytes(p[o..o + 4].try_into().unwrap());
    assert_eq!(i32_at(row + 32), -1, "mana");
    assert_eq!(i32_at(row + 36), -9999, "time");
}

/// `RequestExPledgeMissionReward` holds a `RewardRequest` for 300 ms; a
/// claim arriving inside it is dropped, and one after it is paid.
#[test]
fn a_mission_claim_holds_the_reward_lock_for_300_ms() {
    use data::daily_mission_data::{DailyMission, MissionHandler};

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    world.clans.insert(77, test_clan(77, PLAYER));
    world
        .objects
        .get_component_mut::<data::model::Player>(&PLAYER)
        .unwrap()
        .clan_id = 77;
    // Two open missions, paying 10 and 20 clan reputation (item -200).
    for (id, reputation) in [(1, 10), (2, 20)] {
        world.data.daily_missions.insert_for_test(DailyMission {
            id,
            required_completions: 1,
            rewards: vec![(-200, reputation)],
            class_restriction: vec![],
            handler: MissionHandler::JoinClan,
            min_level: 0,
            max_level: 127,
            win_only: false,
            daily_reset: false,
            is_one_time: true,
            is_main_class_only: false,
            is_dual_class_only: false,
            is_displayed_when_not_available: true,
        });
    }
    crate::game_loop::clans::mission::on_clan_join(&mut world, PLAYER);
    let reputation_after_claim = |world: &mut World, id: i32| {
        on_packet(
            world,
            1,
            ex_packet(cp::ex_opcodes::EX_PLEDGE_MISSION_REWARD, &id.to_le_bytes()),
        );
        world.clans[&77].reputation_score
    };

    assert_eq!(reputation_after_claim(&mut world, 1), 10, "paid");
    assert_eq!(reputation_after_claim(&mut world, 2), 10, "locked");
    advance_ticks(&mut world, 2);
    assert_eq!(reputation_after_claim(&mut world, 2), 10, "200 ms: locked");
    advance_ticks(&mut world, 1);
    assert_eq!(reputation_after_claim(&mut world, 2), 30, "300 ms: paid");
}

/// `TeleportHolder.doTeleport` reads `npc.getCastle()` — `findNearestCastle`,
/// at any distance — so a town gatekeeper is busy while its castle is
/// besieged.
#[test]
fn a_town_gatekeeper_is_busy_while_its_nearest_castle_is_besieged() {
    let (mut world, mut rx) = teleporter_world(20_000);
    world.data.root = data::DIST_GAME.to_string();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    world.cfg.character.teleport_while_siege_in_progress = false;
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 80;
    let castle = world
        .data
        .zone_data
        .nearest_castle_at(100, 0, 0)
        .expect("a nearest castle");
    assert_eq!(
        world.data.zone_data.siege_castle_at(100, 0, 0),
        None,
        "the gatekeeper stands on no castle ground"
    );
    let mut siege = model::siege::Siege::new(castle);
    siege.in_progress = true;
    world.sieges.insert(castle, siege);

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_teleport NORMAL 0")),
    );
    let page = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("the busy page");
    assert!(page.contains("Our castle is being attacked"), "{page}");
    let pos = world.objects.get_component::<Position>(&3001).unwrap();
    assert_eq!((pos.x, pos.y), (0, 0), "nobody moved");
    assert_eq!(adena_of(&world, 3001), 20_000, "nothing was charged");
}
