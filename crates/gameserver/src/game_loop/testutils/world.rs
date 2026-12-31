//! Worlds to test in, and the ground they stand on.

use super::*;
use commons::config::IniSection;
use commons::config::PropertiesParser;
use data::config::flood_protector::FloodProtectorsConfig;

/// `World::new` with the scripts put in (`scripts::install`), as the boot
/// builds it. Every fixture world starts here.
pub(crate) fn new_world(
    link: network::loginlink::CommandTx,
    max_characters_per_account: i32,
    delete_days: i32,
    starting_adena: i64,
    data: GameData,
    db: db::CmdTx,
) -> World {
    let mut world = World::new(
        link,
        max_characters_per_account,
        delete_days,
        starting_adena,
        data,
        db,
    );
    crate::scripts::install(&mut world);
    world
}

pub(crate) fn test_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();
    let mut world = new_world(link_tx, 7, 3, 0, GameData::for_test(), db_tx.clone());
    apply_dist_general_config(&mut world);
    // See `FloodProtectorsConfig::disabled`: fixtures drive a whole interaction
    // from a single game tick, which the shipped 1 s `Transaction` window would
    // refuse. `flood_tests` turns the protector back on to exercise it.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();
    (world, db_tx, db_rx, link_rx)
}

/// The `General.ini` values a test world must carry.
///
/// `GeneralConfig` derives `Default`, so every bool starts **false** — and for
/// a key whose shipped value is `True`, that silently exercises the disabled
/// path. Every entry below is a key where the derived default differs from what
/// this dist runs, so leaving it out changes what the fixture measures rather
/// than failing it.
///
/// It is a function because there are three `new_world` sites in these
/// fixtures and only one used to set any of this. `MultipleItemDrop` is the key
/// that proved the point: wiring it broke two tests through the one path that
/// had the block, and a third through a path that did not.
pub(crate) fn apply_dist_general_config(world: &mut World) {
    // `GeneralConfig` derives `Default`, so every bool starts false; these two
    // are `True` on the dist *and* default true in Java, so a test world that
    // left them off would silently exercise the disabled path (G30).
    world.cfg.general.allow_mail = true;
    world.cfg.general.multisell_amount_limit = 10000;
    // Same trap for world chat, which additionally has *numbers*: the derived
    // `Default` gives a disabled channel whose quota is 0, so turning only the
    // flag on would refuse every line for a spent quota that was never granted.
    // These are the dist's shipped values.
    world.cfg.general.world_chat_enabled = true;
    world.cfg.general.world_chat_min_level = 40;
    world.cfg.general.world_chat_points_per_day = 10;
    world.cfg.general.world_chat_interval_secs = 20;
    world.cfg.general.jail_disable_chat = true;
    world.cfg.general.allow_attachments = true;
    // Same trap again: `EnableFallingDamage` is `True` on the dist and defaults
    // true in Java, so leaving the derived `false` would make every fall-damage
    // fixture measure the disabled path.
    world.cfg.general.enable_falling_damage = true;
    // `MultipleItemDrop` is `True` on the dist **and** Java's own default, and
    // its off branch is the lossy one (one unit created, the rest discarded),
    // so a test world on the derived `false` quietly exercises item loss.
    world.cfg.general.multiple_item_drop = true;
    // `UpdateItemsOnCharStore` is `True` here though Java defaults it `false`;
    // the port stored items on every save before the key was wired, so this is
    // both the dist value and the behaviour the fixtures were written against.
    world.cfg.general.update_items_on_char_store = true;
    // The feature gates. Every one is `True`/`ON` on the dist, and every one
    // switches a whole subsystem off when false — dropping, the warehouse, the
    // refund tab, fishing, boats, cursed weapons, and where Shout/Trade go. A
    // fixture on the derived `false` does not fail; it measures a server with
    // the feature turned off, which is why these are here and not in each test.
    world.cfg.general.allow_discard_item = true;
    world.cfg.general.allow_warehouse = true;
    world.cfg.general.allow_refund = true;
    world.cfg.general.allow_fishing = true;
    world.cfg.general.allow_boat = true;
    world.cfg.general.allow_cursed_weapons = true;
    world.cfg.general.boat_broadcast_radius = 20_000;
    world.cfg.general.trade_chat = data::config::general::ChatScope::Region;
    world.cfg.general.global_chat = data::config::general::ChatScope::Region;
    // Instances: both differ from the derived default. `EjectDeadPlayerTime`
    // at 0 disables the eject entirely, and `RestorePlayerInstance` at false
    // takes the *other* logout branch — either would make a fixture measure a
    // server configured unlike this one.
    world.cfg.general.eject_dead_player_time_min = 1;
    world.cfg.general.restore_player_instance = true;
}

pub(crate) fn register_cube(world: &mut World, cube: i32) {
    let mut t = data::npc_data::default_template(cube);
    t.type_name = "Folk".into();
    world.data.npc_data.insert_for_test(t);
}

/// A zone inserted mid-test postdates every spawned player's `ZoneFlags`
/// mask, and the sweeps gate on that mask (as Java gates on the
/// revalidate-fed `_characterList`). Production order is zones-at-boot,
/// players-revalidate-on-enter; re-run that revalidate here.
pub(crate) fn refresh_zone_masks(world: &mut World) {
    zones::for_each_player(world, |world, id| zones::revalidate_zone(world, id, true));
}

/// Load the real item catalog + multisell lists (the empty test data has no
/// lists, and the loader validates ingredients/products against item templates).
pub(crate) fn load_real_multisell_data(world: &mut World, dist_loc: &str) {
    world.data.item_data = dist::items_owned();
    world.data.multisells =
        MultisellData::load_from(dist_loc, &world.data.item_data, true, true).into();
}

pub(crate) fn human_fighter_template() -> data::player_template::PlayerTemplate {
    let mut hp_table = vec![0.0; 90];
    let mut mp_table = vec![0.0; 90];
    hp_table[1] = 80.0;
    mp_table[1] = 30.0;
    data::player_template::PlayerTemplate {
        class_id: 0,
        base_str: 40,
        base_dex: 30,
        base_con: 43,
        base_int: 21,
        base_wit: 11,
        base_men: 25,
        hp_table,
        mp_table,
        creation_points: vec![(-71338, 258_271, -3104)],
        // Every one of the 89 dist class templates declares 4; the blow
        // formula reads it bare-handed when the fist template is not loaded.
        base_crit_rate: 4,
        ..Default::default()
    }
}

/// A world with a mage-ish class-0 template (m.atk/m.def/cast speed set,
/// level-5 HP/MP/CP tables) and three castable skills: a Wind-Strike-like
/// nuke (1177, `EnemyOnly`, `MagicalAttack` power 12, 10 s reuse), a
/// Battle-Heal-like heal (1015, `Target`, power 83), and a Might-like
/// buff-on-other (1068, `Target`, P.Atk +8%).
pub(crate) fn cast_test_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();

    let template = cast_test_template();
    let mut data = GameData::for_test();
    data.player_templates = data::PlayerTemplateData::from_vec(vec![template]).into();
    insert_cast_test_skills(&mut data, cast_test_base_skill());

    let mut world = new_world(link_tx, 7, 3, 0, data, db_tx.clone());
    apply_dist_general_config(&mut world);
    // As in `test_world`: fixtures drive a whole interaction from one tick.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();
    (world, db_rx, link_rx)
}

/// [`cast_test_world`]'s class-0 template: m.atk/m.def/cast speed set and
/// level-5 HP/MP/CP tables.
pub(crate) fn cast_test_template() -> data::player_template::PlayerTemplate {
    let mut hp_table = vec![0.0; 90];
    let mut mp_table = vec![0.0; 90];
    let mut cp_table = vec![0.0; 90];
    hp_table[5] = 100.0;
    mp_table[5] = 50.0;
    cp_table[5] = 100.0;
    data::player_template::PlayerTemplate {
        class_id: 0,
        base_str: 40,
        base_dex: 30,
        base_con: 43,
        base_int: 21,
        base_wit: 11,
        base_men: 25,
        base_p_atk: 100,
        base_m_atk: 100,
        base_m_def: 60,
        base_p_atk_spd: 300,
        base_m_atk_spd: 333,
        // base_m_crit_rate stays 0 → magic crits can never roll, keeping
        // damage/heal numbers deterministic.
        hp_table,
        mp_table,
        cp_table,
        // The dist-universal 4 — the blow formula's bare-hand `weaponCritical`
        // when the fist template is not loaded.
        base_crit_rate: 4,
        // Java's `baseSafeFall` / `baseBreath` defaults, which the loader
        // applies to an absent attribute.
        base_safe_fall: 333,
        base_breath: 100,
        ..Default::default()
    }
}

/// Region `20_18` covers world x,y ∈ [0, 32768): flat ground at z = 0 with
/// a north-south wall at local cell x == 10 (world x 160..176) — 200
/// units tall, not enterable, and the approach cells block their east
/// exit (how real geodata encodes walls).
pub(crate) fn install_wall_region(world: &mut World) {
    use geo::synthetic_region;
    // `world.geo` is shared with the path worker via `Arc` — in tests nothing
    // has cloned it yet, so it can be mutated in place.
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(20, 18, synthetic_region(geo::wall_column));
}

/// A world tuned for melee combat: the fighter-ish class-0 template from
/// `cast_test_world` plus a synthetic exp table (level N needs (N−1)·1000)
/// and a Monster template 40001 (level 5, pDef 40, exp 2000/sp 100, a 70%
/// 5-adena drop line, 2 s corpse time).
pub(crate) fn combat_test_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db_rx, link_rx) = cast_test_world();
    // Levels 1-8 keep the cheap thresholds the exp/level tests are written
    // against ((N−1)·1000, then two big steps); 9-81 continue past them so the
    // fixture has the same *shape* as the dist — a table whose top row is one
    // above the highest attainable level, which is what `set_level`'s clamp
    // (Java `PlayerStat.setLevel`) reads. Without the tail, any test that puts
    // a character at level 40 would be clamped to 7.
    world.data.experience = data::ExperienceData::from_table(
        {
            let mut table = vec![0, 0, 1000, 2000, 3000, 4000, 5000, 50000, 100_000];
            for level in 9..=81i64 {
                table.push(100_000 + (level - 8) * 100_000);
            }
            table
        },
        81,
    )
    .into();
    // The caster template lacks the melee-side fields — give it reach, run
    // speed, defence, and level tables past 5 so level-ups stay sane.
    {
        let mut t = world.data.player_templates.get(0).unwrap().clone();
        t.base_atk_range = 20;
        t.base_run_spd = 115;
        t.base_p_def = 80;
        t.collision_radius = 9.0;
        for lvl in 1..=8usize {
            t.hp_table[lvl] = 100.0;
            t.mp_table[lvl] = 50.0;
            t.cp_table[lvl] = 100.0;
        }
        world.data.player_templates = data::PlayerTemplateData::from_vec(vec![t]).into();
    }
    // Adena template so auto-loot stacks it.
    insert_adena_template(&mut world);
    let mut t = data::npc_data::default_template(40001);
    t.type_name = "Monster".into();
    t.name = "Test Gremlin".into();
    t.level = 5;
    t.base_hp_max = 100.0;
    t.base_mp_max = 30.0;
    t.base_p_atk = 50.0;
    t.base_p_def = 40.0;
    t.base_m_def = 40.0;
    t.base_atk_range = 60;
    t.base_rnd_dam = 10;
    t.collision_radius = 10.0;
    t.exp = 2000.0;
    t.sp = 100.0;
    t.corpse_time = Some(2);
    t.drop_list_death.push(data::npc_data::DropHolder {
        item_id: 57,
        min: 5,
        max: 5,
        chance: 70.0,
        lucky: false,
    });
    world.data.npc_data.insert_for_test(t);
    // Loot needs a runtime id block (normally pushed by the DB thread at boot).
    world.id_pool = 0x2000_0000..0x2000_1000;
    // AutoLoot=True is the dist configuration this slice targets.
    world.cfg.character.auto_loot = true;
    // A restart lands scattered (`MaxOffsetOnTeleport`); pinned off so the
    // tests can read the spot.
    world.cfg.character.offset_on_teleport_enabled = false;
    world.cfg.character.max_offset_on_teleport = 0;
    (world, db_rx, link_rx)
}

/// One map region covering the origin tile, so the TOWN respawn fallback has
/// somewhere to land. `loc_id` is the id `/loc` and the restart flow report
/// back; `respawn` is where a to-village death lands.
pub(crate) fn with_town_at(world: &mut World, loc_id: i32, respawn: (i32, i32, i32)) {
    world.data.map_region = data::MapRegionData::from_regions(vec![data::map_region::MapRegion {
        name: "test_town".into(),
        loc_id,
        bbs: 0,
        respawn_points: vec![respawn],
        tiles: vec![(20, 18)], // the tile containing (0,0)
    }])
    .into();
}

/// [`with_town_at`] with the fixture town most tests want.
pub(crate) fn with_town(world: &mut World) {
    with_town_at(world, 924, (5000, 6000, -30));
}

/// Player 100 next to one of a castle's staff: `npc_id`, as object 701.
pub(crate) fn castle_staff_world(
    npc_id: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, db, _link) = quest_test_world();
    add_test_npc(&mut world, 701, npc_id, "Merchant", 75, 0, 0, 0);
    let rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    (world, rx, db)
}

/// `combat_test_world` + the real dist html root, for the quest tests.
pub(crate) fn quest_test_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db_rx, link_rx) = combat_test_world();
    world.data.root = data::DIST_GAME.to_string();
    // Class-transfer scripts route through the G17 mechanic, which refuses a
    // class id with no template, and `combat_test_world` registers only class
    // 0. Register the whole Interlude class range rather than an enumerated
    // list — chasing individual ids cost a failing test in four separate
    // slices before this.
    {
        let base = world
            .data
            .player_templates
            .get(0)
            .cloned()
            .unwrap_or_default();
        // 0..=57 covers 1st/2nd class; 88..=135 are the Interlude 3rd classes
        // (the Saga quests transfer into these, e.g. Phoenix Knight 90).
        let all: Vec<_> = (0..=135)
            .map(|class_id| {
                let mut t = base.clone();
                t.class_id = class_id;
                t
            })
            .collect();
        world.data.player_templates = data::PlayerTemplateData::from_vec(all).into();
    }
    for (item_id, name, is_quest_item, is_stackable) in [
        (702, "Wolf Pelt", true, true),
        (809, "Bone Fragment", true, true),
        (41, "Cloth Cap", false, false),
        (42, "Leather Cap", false, false),
        (462, "Stockings", false, false),
    ] {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                name: name.into(),
                kind: data::item_data::kinds::ItemKind::Etc,
                body_part: 0,
                is_stackable,
                type1: 4,
                type2: if is_quest_item { 3 } else { 5 },
                is_quest_item,
                ..data::item_data::template::ItemTemplate::for_test()
            });
    }
    for npc_id in [20120i32, 20517] {
        let mut t = data::npc_data::default_template(npc_id);
        t.type_name = "Monster".into();
        t.level = 5;
        t.base_hp_max = 100.0;
        t.base_mp_max = 30.0;
        world.data.npc_data.insert_for_test(t);
    }
    (world, db_rx, link_rx)
}

/// A zone of `kind` over `x` and `y`, from -1000 to 1000 high.
pub(crate) fn cuboid_zone(
    kind: data::zone_data::ZoneKind,
    (x1, x2): (i32, i32),
    (y1, y2): (i32, i32),
) -> data::zone_data::Zone {
    let territory = Territory {
        form: data::spawn_data::ZoneForm::Cuboid { x1, x2, y1, y2 },
        min_z: -1000,
        max_z: 1000,
    };
    data::zone_data::Zone {
        id: 0,
        name: format!("test_{kind:?}"),
        sayune_map_id: -1,
        ..test_zone(kind, territory)
    }
}

/// A synthetic zone cuboid registered into `world.data.zone_data`.
pub(crate) fn insert_zone(
    world: &mut World,
    kind: data::zone_data::ZoneKind,
    x1: i32,
    x2: i32,
    y1: i32,
    y2: i32,
) {
    let zone = cuboid_zone(kind, (x1, x2), (y1, y2));
    world.data.zone_data.insert(zone);
}

pub(crate) fn insert_siege_zone(
    world: &mut World,
    castle_id: i32,
    x1: i32,
    x2: i32,
    y1: i32,
    y2: i32,
) {
    world.data.zone_data.insert(data::zone_data::Zone {
        castle_id,
        ..cuboid_zone(data::zone_data::ZoneKind::Siege, (x1, x2), (y1, y2))
    });
}

pub(crate) fn test_door(
    door_id: i32,
    method: data::door_data::DoorOpenMethod,
) -> data::door_data::DoorTemplate {
    data::door_data::DoorTemplate {
        id: door_id,
        name: "test_door".into(),
        // A thin wall crossing the x axis at x≈100, like the geo unit tests.
        node_x: [98, 102, 102, 98],
        node_y: [-50, -50, 50, 50],
        node_z: -100,
        height: 200,
        collision_radius: 20,
        check_collision: true,
        x: 100,
        y: 0,
        z: -100,
        hp_max: 1000,
        p_def: 100,
        m_def: 100,
        targetable: false,
        // `DoorTemplate`'s default: a door that shows its HP, which
        // `Door.isAutoAttackable` wants of a siege gate.
        show_hp: true,
        open_by_default: false,
        open_method: method,
        open_time: 3,
        close_time: 2,
        random_time: 0,
        is_wall: false,
    }
}

/// A merchant + a two-product buylist on top of `quest_test_world`; the
/// player holds 1000 adena and targets the merchant.
pub(crate) fn shop_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, db_rx, _link_rx) = quest_test_world();
    // A stackable potion the shop sells in bulk.
    insert_etc_item(&mut world, 1061, "Greater Healing Potion");
    world
        .data
        .buy_lists
        .insert_for_test(data::buy_list_data::BuyList {
            list_id: 3,
            npcs: vec![30001],
            products: vec![
                data::buy_list_data::Product::unlimited(41, 100, 0),
                data::buy_list_data::Product::unlimited(1061, 10, 0),
            ],
        });
    add_test_npc(&mut world, NPC_OID, 30001, "Merchant", 5, 100, 0, 0);
    let rx = customer_with(&mut world, 1000);
    (world, db_rx, rx)
}

/// The player 3001 holding `adena`, who has clicked the merchant `NPC_OID`.
pub(crate) fn customer_with(world: &mut World, adena: i64) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = ingame_player(world, 1, 3001, 0, 0, 0);
    inventory::add_inventory_item(world, 3001, 57, adena);
    handle_action(world, 1, &action_body(NPC_OID, 0));
    drain(&mut rx);
    rx
}

/// A datapack-backed world (real `AdminData`) so `is_gm`/access gating and the
/// name colors resolve; the synthetic `test_world` otherwise loads empty admin.
pub(crate) fn admin_world() -> (
    World,
    db::CmdTx,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
) {
    let (mut world, db_tx, db_rx, link_rx) = test_world();
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    (world, db_tx, db_rx, link_rx)
}

/// [`admin_world`] on the datapack's pages, and `oid` with that access level
/// (100 for a GM) on client 1.
pub(crate) fn player_with_pages(
    oid: i32,
    access_level: i32,
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.root = data::DIST_GAME.to_string();
    let rx = ingame_player_access(&mut world, 1, oid, access_level);
    (world, rx)
}

/// `player` at `spot` in a [`quest_test_world`] on the whole datapack.
pub(crate) fn dist_player(
    player: i32,
    (x, y, z): (i32, i32, i32),
) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, player, x, y, z);
    (world, rx)
}

/// `player` where auto play is on for everybody: the dist gates it on premium.
pub(crate) fn auto_play_player(player: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4D00_0000..0x4D00_0100;
    world.cfg.auto_play.enabled = true;
    world.cfg.auto_play.premium_only = false;
    with_player(world, player)
}

/// A Teleporter NPC (template 30001) with one NORMAL destination charging
/// 9400 adena, `MaxFreeTeleportLevel = 40` (this dist), and a player holding
/// `adena` at (0,0) who already clicked the gatekeeper.
pub(crate) fn teleporter_world(adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.character.max_free_teleport_level = 40;
    // Pin the clock. `TeleportHolder.calculateFee` halves the price from 20:00
    // on Mondays and Tuesdays, so a test asserting a fee against the *real*
    // clock passes for ~160 hours a week and fails for the other 8. That is a
    // flake on a schedule, which is worse than a random one: it reproduces for
    // everyone at once and so reads as a genuinely broken build. These three
    // were failing on `main` for exactly that reason when this was written.
    world.forced_now_millis = Some(FULL_PRICE_CLOCK);
    world.id_pool = 0x5000_0000..0x5000_0100; // item oids for the seeded adena
    // Adena template so `add_inventory_item`/`take_items` can stack it.
    insert_adena_template(&mut world);
    world.data.teleporters.insert_for_test(
        30001,
        data::teleporter_data::TeleportHolder {
            name: "NORMAL".into(),
            teleport_type: data::teleporter_data::TeleportType::Normal,
            locations: vec![data::teleporter_data::TeleportLocation {
                x: 1000,
                y: 2000,
                z: -30,
                name: None,
                npc_string_id: 1_010_004,
                fee_id: 57,
                fee_count: 9400,
                castle_ids: Vec::new(),
            }],
        },
    );
    add_test_npc(&mut world, NPC_OID, 30001, "Teleporter", 70, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    if adena > 0 {
        inventory::add_inventory_item(&mut world, 3001, 57, adena);
    }
    drain(&mut rx);
    (world, rx)
}

/// Whether a door of the instance stands open. It must have the door.
pub(crate) fn door_open(world: &World, instance: i32, door: i32) -> bool {
    use data::model::components::space::InstanceDoorOpen;
    let oid = game_loop::space::instances::find_door(world, instance, door);
    let oid = oid.expect("a copy of the door");
    world.comp::<InstanceDoorOpen>(oid).0
}

/// Overwrite the world's flood config from an ini body, so a test sets exactly
/// the keys it cares about and inherits Java's code defaults for the rest.
pub(crate) fn set_flood_config(world: &mut World, ini: &str) {
    world.cfg.flood_protector = FloodProtectorsConfig::from_parser(
        &PropertiesParser::from_content("FloodProtector.ini", ini),
    );
}

/// [`combat_test_world`] with these `(npc id, type, level, HP)` made up, each
/// `radius` wide.
pub(crate) fn combat_world_of<const N: usize>(
    radius: f64,
    npcs: [(i32, &str, i32, f64); N],
) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    for (id, type_name, level, hp) in npcs {
        register_npc_with(&mut world, id, type_name, level, hp, |t| {
            t.collision_radius = radius;
        });
    }
    (world, db, l)
}

/// Each `(object id, access level)` on clients 1 and up, where the datapack's
/// items can be made; nothing waits in their queues.
pub(crate) fn players_with_items<const N: usize>(
    players: [(i32, i32); N],
) -> (World, [UnboundedReceiver<bytes::Bytes>; N]) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let queues = enter_with_access(&mut world, players);
    (world, queues)
}
