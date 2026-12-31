use super::*;

use crate::game_loop::automation::potions;

const PLAYER: i32 = 3001;
const HP_GOOD: i32 = 1540;
const HP_CHEAP: i32 = 1061;
const MP_POTION: i32 = 728;

fn potion_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4B00_0000..0x4B00_0100;
    let cfg = &mut world.cfg.auto_potions;
    cfg.enabled = true;
    cfg.minimum_level = 1;
    cfg.hp.enabled = true;
    cfg.hp.percentage = 70;
    cfg.hp.item_ids = vec![HP_GOOD, HP_CHEAP];
    cfg.mp.enabled = true;
    cfg.mp.percentage = 30;
    cfg.mp.item_ids = vec![MP_POTION];
    cfg.cp.enabled = false;

    for (item_id, skill_id) in [(HP_GOOD, 9101), (HP_CHEAP, 9102), (MP_POTION, 9103)] {
        insert_skill_item(&mut world, item_id, skill_id);
    }

    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    {
        let v = world.vitals_mut(PLAYER);
        v.max_hp = 1000;
        v.cur_hp = 1000.0;
        v.max_mp = 500;
        v.cur_mp = 500.0;
    }
    (world, rx)
}

#[test]
fn the_voiced_commands_toggle_membership() {
    let (mut world, mut rx) = potion_world();
    drain(&mut rx);

    say(&mut world, ".apon");
    assert!(world.auto_potion_players.contains(&PLAYER), "joined");
    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t.contains("Auto potions is enabled")),
    );

    say(&mut world, ".apoff");
    assert!(!world.auto_potion_players.contains(&PLAYER), "left");

    world.cfg.auto_potions.minimum_level = 50;
    drain(&mut rx);
    say(&mut world, ".apon");
    assert!(!world.auto_potion_players.contains(&PLAYER), "too low");
    assert!(
        drain(&mut rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t.contains("need to be at least 50")),
    );
}

#[test]
fn the_tick_drinks_the_preferred_potion_when_low() {
    let (mut world, mut rx) = potion_world();
    give_item(&mut world, PLAYER, 0x4B00_0010, HP_GOOD, 5);
    give_item(&mut world, PLAYER, 0x4B00_0011, HP_CHEAP, 5);
    give_item(&mut world, PLAYER, 0x4B00_0012, MP_POTION, 5);
    world.auto_potion_players.insert(PLAYER);
    drain(&mut rx);

    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, HP_GOOD),
        5,
        "no drink at full HP"
    );
    assert!(
        !drain(&mut rx)
            .iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t.contains("out of potions")),
        "carrying potions keeps it quiet"
    );

    world.vitals_mut(PLAYER).cur_hp = 500.0;
    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, HP_GOOD),
        4,
        "the preferred potion"
    );
    assert_eq!(
        item_count(&world, PLAYER, HP_CHEAP),
        5,
        "the fallback is untouched"
    );

    world.bag_mut(PLAYER).remove_item(HP_GOOD, 4);
    world.vitals_mut(PLAYER).cur_hp = 500.0;
    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, HP_CHEAP),
        4,
        "falls through the list"
    );

    world.vitals_mut(PLAYER).cur_mp = 250.0;
    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, MP_POTION),
        5,
        "50 % is above the 30 % mark"
    );
    world.vitals_mut(PLAYER).cur_mp = 100.0;
    potions::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, MP_POTION), 4, "20 % is below it");
}

#[test]
fn an_empty_bag_is_reported_every_tick() {
    let (mut world, mut rx) = potion_world();
    world.auto_potion_players.insert(PLAYER);
    drain(&mut rx);

    for _ in 0..2 {
        potions::tick(&mut world);
        assert!(
            told(&mut rx, "out of potions"),
            "told again, at full health, once per tick"
        );
    }
}

#[test]
fn death_removes_the_player_from_the_loop() {
    let (mut world, _rx) = potion_world();
    give_item(&mut world, PLAYER, 0x4B00_0013, HP_GOOD, 5);
    world.auto_potion_players.insert(PLAYER);

    world.vitals_mut(PLAYER).dead = true;
    potions::tick(&mut world);
    assert!(
        !world.auto_potion_players.contains(&PLAYER),
        "dropped, not skipped"
    );

    world.vitals_mut(PLAYER).dead = false;
    potions::tick(&mut world);
    assert!(!world.auto_potion_players.contains(&PLAYER));
}

#[test]
fn an_olympiad_competitor_is_dropped() {
    let (mut world, _rx) = potion_world();
    give_item(&mut world, PLAYER, 0x4B00_0014, HP_GOOD, 5);
    world.cfg.auto_potions.in_olympiad = false;
    world.auto_potion_players.insert(PLAYER);
    world.olympiad.in_mode.insert(PLAYER);

    potions::tick(&mut world);
    assert!(!world.auto_potion_players.contains(&PLAYER));

    // With the flag on the player stays in the loop, but the potion's own
    // handler still lets nobody drink in the arena.
    world.cfg.auto_potions.in_olympiad = true;
    world.auto_potion_players.insert(PLAYER);
    world.vitals_mut(PLAYER).cur_hp = 100.0;
    potions::tick(&mut world);
    assert!(world.auto_potion_players.contains(&PLAYER), "kept");
    assert_eq!(
        item_count(&world, PLAYER, HP_GOOD),
        5,
        "`ItemSkills` refuses there"
    );
}

#[test]
fn cp_has_its_own_pool() {
    const CP_POTION: i32 = 5592;
    let (mut world, _rx) = potion_world();
    insert_skill_item(&mut world, CP_POTION, 9104);
    world.cfg.auto_potions.cp.enabled = true;
    world.cfg.auto_potions.cp.percentage = 70;
    world.cfg.auto_potions.cp.item_ids = vec![CP_POTION];
    give_item(&mut world, PLAYER, 0x4B00_0015, CP_POTION, 5);
    world.auto_potion_players.insert(PLAYER);
    {
        let pv = world.comp_mut::<PlayerVitals>(PLAYER);
        pv.max_cp = 200;
        pv.cur_cp = 200.0;
    }

    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, CP_POTION),
        5,
        "full CP, no drink"
    );

    world.comp_mut::<PlayerVitals>(PLAYER).cur_cp = 50.0;
    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, CP_POTION),
        4,
        "25 % is below the 70 % mark"
    );
}
