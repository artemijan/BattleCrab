use super::super::*;
use crate::game_loop::testutils::story::give_quest;
use commons::number::ToNumber;

#[test]
fn quest_q00420_little_wing() {
    const COOPER: i32 = 30829;
    const CRONOS: i32 = 30610;
    const MARIA: i32 = 30608;
    const BYRON: i32 = 30711;
    const MIMYU: i32 = 30747;
    const EXARION: i32 = 30748;
    const ACCESSORY_GEM: i32 = 36556;
    const ARMOR_FRAGMENT: i32 = 36551;
    const COKES: i32 = 36561;
    const GEMSTONE_D: i32 = 2130;
    const TOAD_SKIN: i32 = 3820;
    const FAIRY_STONE_LIST: i32 = 3818;
    const FAIRY_STONE: i32 = 3816;
    const MONKSHOOD_JUICE: i32 = 3821;
    const EXARION_SCALE: i32 = 3822;
    const EXARION_EGG: i32 = 3823;
    const DRAGONFLUTE_OF_WIND: i32 = 3500;
    const LETO_WARRIOR: i32 = 20580;

    let (mut world, _db, _l) = quest_test_world();
    let ids = [
        ACCESSORY_GEM,
        ARMOR_FRAGMENT,
        COKES,
        GEMSTONE_D,
        TOAD_SKIN,
        FAIRY_STONE_LIST,
        FAIRY_STONE,
        MONKSHOOD_JUICE,
        EXARION_SCALE,
        EXARION_EGG,
        3499,
    ];
    let mut items: Vec<(i32, &str, bool)> = ids.iter().map(|&i| (i, "q", true)).collect();
    items.push((DRAGONFLUTE_OF_WIND, "flute", false));
    add_quest_items(&mut world, &items);
    register_npc_hp(&mut world, LETO_WARRIOR, "Monster", 40, 100.0);
    let cooper = NPC_OID;
    let cronos = NPC_OID + 1;
    let maria = NPC_OID + 2;
    let byron = NPC_OID + 3;
    let mimyu = NPC_OID + 4;
    let exarion = NPC_OID + 5;
    for (oid, npc) in [
        (cooper, COOPER),
        (cronos, CRONOS),
        (maria, MARIA),
        (byron, BYRON),
        (mimyu, MIMYU),
        (exarion, EXARION),
    ] {
        add_test_npc(&mut world, oid, npc, "Folk", 40, 100, 200, 0);
    }
    let _rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    set_level(&mut world, 3001, 40);
    let q = "Q00420_LittleWing";
    let cond = |w: &World| quest_cond(w, 3001, q);

    accept_quest(&mut world, cooper, q, "30829-02.htm");
    walk_dialog(&mut world, q, &[(cronos, "30610-05.html", 2)]);
    assert_eq!(
        item_count(&world, 3001, FAIRY_STONE_LIST),
        1,
        "stone list given"
    );

    give_item(&mut world, 3001, 0x0420_1000, ACCESSORY_GEM, 4);
    give_item(&mut world, 3001, 0x0420_2000, ARMOR_FRAGMENT, 2);
    give_item(&mut world, 3001, 0x0420_3000, GEMSTONE_D, 1);
    give_item(&mut world, 3001, 0x0420_4000, COKES, 1);
    give_item(&mut world, 3001, 0x0420_5000, TOAD_SKIN, 10);
    event(&mut world, maria, q, "30608-03.html");
    assert_eq!(cond(&world), Some(3));
    assert_eq!(
        item_count(&world, 3001, FAIRY_STONE),
        1,
        "Fairy Stone forged"
    );
    assert_eq!(
        item_count(&world, 3001, ACCESSORY_GEM),
        0,
        "materials consumed"
    );

    event(&mut world, byron, q, "30711-03.html");
    assert_eq!(cond(&world), Some(4));
    event(&mut world, mimyu, q, "30747-02.html");
    assert_eq!(cond(&world), Some(5));
    assert_eq!(
        item_count(&world, 3001, FAIRY_STONE),
        0,
        "stone handed to Mimyu"
    );
    event(&mut world, mimyu, q, "30747-07.html");
    assert_eq!(
        item_count(&world, 3001, MONKSHOOD_JUICE),
        1,
        "Monkshood Juice"
    );

    event(&mut world, exarion, q, "30748-02.html");
    assert_eq!(cond(&world), Some(6));
    assert_eq!(item_count(&world, 3001, EXARION_SCALE), 1, "Exarion Scale");
    assert_eq!(
        item_count(&world, 3001, MONKSHOOD_JUICE),
        0,
        "juice consumed"
    );

    let mut mob = NPC_OID + 20;
    for _ in 0..20 {
        mob += 1;
        kill_mob_at(&mut world, mob, LETO_WARRIOR, 40, 110, 200, 0);
    }
    assert_eq!(item_count(&world, 3001, EXARION_EGG), 20, "20 eggs farmed");

    talk(&mut world, exarion, q);
    assert_eq!(cond(&world), Some(7), "egg hatched → cond 7");
    assert_eq!(item_count(&world, 3001, EXARION_EGG), 1, "one hatched egg");
    assert_eq!(item_count(&world, 3001, EXARION_SCALE), 0, "scale consumed");

    world.force_roll(0);
    event(&mut world, mimyu, q, "30747-12.html");
    assert_eq!(
        item_count(&world, 3001, DRAGONFLUTE_OF_WIND),
        1,
        "Dragonflute of Wind"
    );
    assert!(
        cond(&world).is_none(),
        "Little Wing is repeatable: the reward exit forgets the quest"
    );
}

#[test]
fn q00420_a_deluxe_stone_shatters_on_the_fae() {
    const DELUXE_FAIRY_STONE: i32 = 3817;
    const NYMPH_ROSE: i32 = 23566;
    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(&mut world, &[(DELUXE_FAIRY_STONE, "q", true)]);
    add_test_npc(&mut world, NPC_OID, NYMPH_ROSE, "Monster", 40, 110, 200, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    set_level(&mut world, 3001, 40);
    give_quest(&mut world, 3001, "Q00420_LittleWing", "6");
    give_item(&mut world, 3001, 0x0420_9000, DELUXE_FAIRY_STONE, 1);
    // The struck fae would think within the blow and draw rolls ahead of the
    // script; with its core AI off only the two rolls below are taken.
    world
        .objects
        .add_components(&NPC_OID, model::components::combat::CoreAiDisabled);
    // `calcRealTargetBreak` (50, no break), then onAttack roll(100) = 0 < 30:
    // shatter.
    world.force_rolls([50, 0]);
    combat::npc_receive_damage(&mut world, NPC_OID, 3001, 1.0, combat::DamageHit::SKILL);
    assert_eq!(
        item_count(&world, 3001, DELUXE_FAIRY_STONE),
        0,
        "the Deluxe Fairy Stone shatters on the fae"
    );
    assert!(
        says(&drain(&mut rx), 42_048),
        "the fae says THE_STONE_THE_ELVEN_STONE_BROKE (42048), not 1000308 (ADENA)"
    );
}

fn little_wing_at(cond: i32, vars: &[(&str, &str)]) -> World {
    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (3499, "Fairy Dust", true),
            (3830, "Shamhai Scale", true),
            (3831, "Shamhai Egg", true),
            (3500, "flute", false),
            (3501, "flute", false),
            (3502, "flute", false),
        ],
    );
    add_test_npc(&mut world, NPC_OID, 30747, "Folk", 40, 100, 200, 0);
    let _rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    let q = "Q00420_LittleWing";
    give_quest(&mut world, 3001, q, &cond.to_string());
    let quests = world.comp_mut::<model::components::social::Quests>(3001);
    let qs = quests.0.get_mut(q).unwrap();
    for (k, v) in vars {
        qs.vars.insert(k.to_string(), v.to_string());
    }
    world
}

#[test]
fn q00420_fairy_dust_reward_is_one_flute() {
    let mut world = little_wing_at(8, &[("fairy_stone", "2")]);
    give_item(&mut world, 3001, 0x0420_a000, 3499, 1);
    give_item(&mut world, 3001, 0x0420_a001, 3831, 1);
    world.force_roll(0);
    event(&mut world, NPC_OID, "Q00420_LittleWing", "30747-13.html");
    let flutes: i64 = [3500, 3501, 3502]
        .iter()
        .map(|&f| item_count(&world, 3001, f))
        .sum();
    assert_eq!(flutes, 1);
}

#[test]
fn q00420_shamhai_eggs_drop_from_both_basilisks() {
    let mut world = little_wing_at(6, &[("fairy_stone", "1"), ("drake_hunt", "20070")]);
    for (n, id) in [20070, 20072].into_iter().enumerate() {
        register_npc_hp(&mut world, id, "Monster", 40, 100.0);
        kill_mob_at(&mut world, NPC_OID + 10 + n.to_i32(), id, 40, 110, 200, 0);
    }
    assert_eq!(item_count(&world, 3001, 3831), 2);
}

#[test]
fn quest_q00421_little_wings_big_adventure() {
    use data::model::components::social::Quests;
    use data::model::components::summons::{PetOf, SummonRef};

    const CRONOS: i32 = 30610;
    const MIMYU: i32 = 30747;
    const FLUTE: i32 = 3500;
    const BUGLE: i32 = 4422;
    const LEAF: i32 = 4325;
    const HATCHLING: i32 = 12311;
    // (tree npc id, min_hits, memo bit value)
    const TREES: [(i32, i32, i32); 4] = [
        (27185, 270, 1),
        (27186, 400, 2),
        (27187, 150, 4),
        (27188, 270, 8),
    ];
    const FLUTE_OID: i32 = 0x0042_1000;
    let q = "Q00421_LittleWingsBigAdventure";

    let (mut world, _db, _l) = quest_test_world();
    add_quest_items(
        &mut world,
        &[
            (FLUTE, "Dragonflute of Wind", false),
            (BUGLE, "Dragon Bugle of Wind", false),
            (LEAF, "Fairy Leaf", true),
        ],
    );

    let cronos = NPC_OID;
    let mimyu = NPC_OID + 1;
    add_test_npc(&mut world, cronos, CRONOS, "Folk", 55, 100, 200, 0);
    add_test_npc(&mut world, mimyu, MIMYU, "Folk", 55, 120, 200, 0);
    let tree_oids: Vec<i32> = TREES
        .iter()
        .enumerate()
        .map(|(i, (id, _, _))| {
            let oid = NPC_OID + 2 + i.to_i32();
            add_test_npc(
                &mut world,
                oid,
                *id,
                "Monster",
                60,
                300,
                300 + i.to_i32(),
                0,
            );
            oid
        })
        .collect();

    let _rx = ingame_player(&mut world, 1, 3001, 100, 200, 0);
    set_level(&mut world, 3001, 45);
    give_item(&mut world, 3001, FLUTE_OID, FLUTE, 1);

    let set_enchant = |w: &mut World, level: i32| {
        w.bag_mut(3001).set_item_enchant_level(FLUTE, level);
    };
    let memo = |w: &World| quest_var_int(w, 3001, q, "memoState");
    let started = |w: &World| quest_started(w, 3001, q);
    let set_hits = |w: &mut World, n: i32| {
        w.comp_mut::<Quests>(3001)
            .0
            .get_mut(q)
            .unwrap()
            .vars
            .insert("hits".into(), n.to_string());
    };
    let bind_pet = |w: &mut World, oid: i32, collar: i32| {
        add_test_npc(w, oid, HATCHLING, "Pet", 55, 130, 200, 0);
        w.objects.add_components(
            &oid,
            PetOf {
                collar_object_id: collar,
                fed: 100,
                max_fed: 100,
                level: 55,
                exp: 0,
                sp: 0,
                exp_before_death: 0,
            },
        );
        match w.objects.get_component_mut::<SummonRef>(&3001) {
            Some(s) => s.pet = Some(oid),
            None => w.objects.add_components(
                &3001,
                SummonRef {
                    servitors: Vec::new(),
                    pet: Some(oid),
                },
            ),
        }
    };

    set_enchant(&mut world, 40);
    talk(&mut world, cronos, q);
    event(&mut world, cronos, q, "30610-05.htm");
    assert!(
        !started(&world),
        "under-enchanted flute cannot start the rite"
    );
    set_enchant(&mut world, 60);

    event(&mut world, cronos, q, "30610-05.htm");
    assert!(
        started(&world),
        "the rite started with a level-60 hatchling"
    );
    assert_eq!(memo(&world), 100, "memoState 100 on start");
    assert_eq!(
        world.comp::<Quests>(3001).0[q]
            .vars
            .get("fluteObjectId")
            .map(std::string::String::as_str),
        Some(FLUTE_OID.to_string().as_str()),
        "rite bound to the flute's object id"
    );

    talk(&mut world, mimyu, q);
    assert_eq!(memo(&world), 200, "Mimyu's intro advances memoState to 200");

    event(&mut world, mimyu, q, "30747-05.html");
    assert_eq!(
        item_count(&world, 3001, LEAF),
        0,
        "no leaves without the pet"
    );
    assert_ne!(
        quest_cond(&world, 3001, q),
        Some(2),
        "no cond 2 without the pet"
    );

    bind_pet(&mut world, NPC_OID + 20, FLUTE_OID);
    event(&mut world, mimyu, q, "30747-05.html");
    assert_eq!(
        item_count(&world, 3001, LEAF),
        4,
        "four Fairy Leaves granted"
    );
    assert_eq!(quest_cond(&world, 3001, q), Some(2), "cond 2 to drink");
    assert_eq!(memo(&world), 0, "memoState reset to the 4-bit drink field");

    quests::notify_attack(&mut world, 3001, tree_oids[0], TREES[0].0, None, false, 1.0);
    assert_eq!(memo(&world), 0, "a player blow drinks nothing");
    assert_eq!(
        item_count(&world, 3001, LEAF),
        4,
        "no leaf spent by the player"
    );

    quests::notify_attack(&mut world, 3001, tree_oids[0], TREES[0].0, None, true, 1.0);
    assert_eq!(memo(&world), 0, "below the threshold, no essence taken");
    assert_eq!(
        item_count(&world, 3001, LEAF),
        4,
        "no leaf spent below threshold"
    );

    for (i, (id, min_hits, value)) in TREES.iter().enumerate() {
        set_hits(&mut world, min_hits - 1);
        world.force_roll(0);
        let before = memo(&world);
        quests::notify_attack(&mut world, 3001, tree_oids[i], *id, None, true, 1.0);
        assert_eq!(memo(&world), before + value, "tree {id} sets its memo bit");
    }
    assert_eq!(memo(&world), 15, "all four essences drunk");
    assert_eq!(
        quest_cond(&world, 3001, q),
        Some(3),
        "cond 3 once all drunk"
    );
    assert_eq!(
        item_count(&world, 3001, LEAF),
        0,
        "all four leaves consumed"
    );

    talk(&mut world, mimyu, q);
    assert_eq!(memo(&world), 16, "Mimyu readies the transformation");
    world.comp_mut::<SummonRef>(3001).pet = None;
    talk(&mut world, mimyu, q);
    assert_eq!(item_count(&world, 3001, BUGLE), 1, "Dragon Bugle awarded");
    assert_eq!(item_count(&world, 3001, FLUTE), 0, "the flute is consumed");
    assert!(
        world
            .objects
            .get_component::<Quests>(&3001)
            .is_none_or(|qc| !qc.0.contains_key(q)),
        "the repeatable quest is forgotten on completion"
    );
}

#[test]
fn quest_q00421_guardian_ambush_despawns() {
    const TREE: i32 = 27185;
    const GUARDIAN: i32 = 27189;

    let (mut world, _db, _l) = quest_test_world();
    register_npc(&mut world, GUARDIAN, "Monster", 40);
    let tree = NPC_OID;
    add_test_npc(&mut world, tree, TREE, "Monster", 60, 300, 300, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 300, 300, 0);
    give_quest(&mut world, 3001, "Q00421_LittleWingsBigAdventure", "2");

    // Two scripts react to this kill, so 40 guardians appear: the `FairyTrees`
    // 20 last 30 s, this quest's 20 last 5 minutes.
    drain(&mut rx);
    combat::npc_receive_damage(&mut world, tree, 3001, 10_000.0, combat::DamageHit::SKILL);
    assert_eq!(
        npcs_of(&mut world, GUARDIAN).len(),
        40,
        "20 Guardian Ghosts from the quest + 20 from ai/others/FairyTrees"
    );

    // Assert the packet, not the call: `npc_cast` silently does nothing when
    // the skill is absent or its use conditions refuse.
    let cast_skills: Vec<i32> = drain(&mut rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::MAGIC_SKILL_USE)
        .map(|p| {
            let mut r = commons::network::PacketReader::new(&p[1..]);
            for _ in 0..3 {
                let _ = r.read_i32();
            }
            r.read_i32().unwrap()
        })
        .collect();
    assert!(
        cast_skills.contains(&4243),
        "the tree casts Venomous Poison on its killer: {cast_skills:?}"
    );

    advance_ticks(&mut world, 301);
    assert_eq!(
        npcs_of(&mut world, GUARDIAN).len(),
        20,
        "the FairyTrees guardians (30 s) expire first"
    );

    advance_ticks(&mut world, 2700);
    assert!(
        npcs_of(&mut world, GUARDIAN).is_empty(),
        "the ambush despawns after 5 minutes"
    );
}
