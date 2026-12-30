//! Auto potions (`Custom/AutoPotions.ini`) — the `.apon` loop: who joins it,
//! when it drinks, which potion it picks, and who it drops.

use super::*;

use crate::game_loop::automation::potions;

const PLAYER: i32 = 3001;
/// Two HP potions, in preference order, plus one MP potion.
const HP_GOOD: i32 = 1540;
const HP_CHEAP: i32 = 1061;
const MP_POTION: i32 = 728;

/// A world with the loop configured and the player holding potions.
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

    // Potions that restore through an item skill, like the real ones.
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

/// `.apon` joins the loop, `.apoff` leaves it, and the level gate refuses.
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

    // Below the minimum level, the command is refused.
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

/// The tick drinks only when the pool is actually low, and takes the **first**
/// carried item from the preference list.
#[test]
fn the_tick_drinks_the_preferred_potion_when_low() {
    let (mut world, mut rx) = potion_world();
    give_to_player(&mut world, HP_GOOD, 5, 0x4B00_0010, PLAYER);
    give_to_player(&mut world, HP_CHEAP, 5, 0x4B00_0011, PLAYER);
    give_to_player(&mut world, MP_POTION, 5, 0x4B00_0012, PLAYER);
    world.auto_potion_players.insert(PLAYER);
    drain(&mut rx);

    // Full pools: nothing is drunk, and the "out of potions" line stays quiet
    // because the player *carries* some.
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

    // Drop below 70 % HP: the preferred potion goes first.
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

    // With the preferred one gone, the fallback is used.
    world.bag_mut(PLAYER).remove_item(HP_GOOD, 4);
    world.vitals_mut(PLAYER).cur_hp = 500.0;
    potions::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, HP_CHEAP),
        4,
        "falls through the list"
    );

    // MP has its own, lower threshold: 50 % is fine, 20 % is not.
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

/// **Java's noisy message, kept verbatim:** carrying no configured potion at
/// all is reported every tick, whether or not anything needed restoring.
#[test]
fn an_empty_bag_is_reported_every_tick() {
    let (mut world, mut rx) = potion_world();
    world.auto_potion_players.insert(PLAYER);
    drain(&mut rx);

    for _ in 0..2 {
        potions::tick(&mut world);
        assert!(
            drain(&mut rx)
                .iter()
                .filter_map(|p| sysmsg_text(p))
                .any(|t| t.contains("out of potions")),
            "told again, at full health, once per tick"
        );
    }
}

/// The sweep **drops** a dead player rather than skipping them, so reviving
/// does not silently resume the loop.
#[test]
fn death_removes_the_player_from_the_loop() {
    let (mut world, _rx) = potion_world();
    give_to_player(&mut world, HP_GOOD, 5, 0x4B00_0013, PLAYER);
    world.auto_potion_players.insert(PLAYER);

    world.vitals_mut(PLAYER).dead = true;
    potions::tick(&mut world);
    assert!(
        !world.auto_potion_players.contains(&PLAYER),
        "dropped, not skipped"
    );

    // Reviving does not put them back.
    world.vitals_mut(PLAYER).dead = false;
    potions::tick(&mut world);
    assert!(!world.auto_potion_players.contains(&PLAYER));
}

/// `AutoPotionsInOlympiad = false` here: a player entering a match is dropped.
#[test]
fn an_olympiad_competitor_is_dropped() {
    let (mut world, _rx) = potion_world();
    give_to_player(&mut world, HP_GOOD, 5, 0x4B00_0014, PLAYER);
    world.cfg.auto_potions.in_olympiad = false;
    world.auto_potion_players.insert(PLAYER);
    world.olympiad.in_mode.insert(PLAYER);

    potions::tick(&mut world);
    assert!(!world.auto_potion_players.contains(&PLAYER));

    // With the flag on, the same player stays, but the potion's own
    // handler lets nobody drink in the arena.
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

/// CP is watched too, through its own component and its own threshold.
#[test]
fn cp_has_its_own_pool() {
    const CP_POTION: i32 = 5592;
    let (mut world, _rx) = potion_world();
    insert_skill_item(&mut world, CP_POTION, 9104);
    world.cfg.auto_potions.cp.enabled = true;
    world.cfg.auto_potions.cp.percentage = 70;
    world.cfg.auto_potions.cp.item_ids = vec![CP_POTION];
    give_to_player(&mut world, CP_POTION, 5, 0x4B00_0015, PLAYER);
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
