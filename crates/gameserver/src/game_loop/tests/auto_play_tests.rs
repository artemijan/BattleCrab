use super::*;
use crate::game_loop::automation::{play, use_items};

use data::model::components::player::AutoPlaySettings;

const PLAYER: i32 = 3001;

fn add_mob(world: &mut World, oid: i32, npc_id: i32, x: i32, y: i32) {
    add_test_npc(world, oid, npc_id, "Monster", 10, x, y, 0);
}

fn settings_of(world: &World) -> AutoPlaySettings {
    play::settings(world, PLAYER).unwrap()
}

fn set(world: &mut World, f: impl FnOnce(&mut AutoPlaySettings)) {
    let mut s = settings_of(world);
    f(&mut s);
    world.objects.add_components(&PLAYER, s);
}

#[test]
fn the_panel_toggles_each_setting() {
    let (mut world, mut rx) = auto_play_player(PLAYER);

    assert!(settings_of(&world).pickup, "loot starts on");
    assert_eq!(settings_of(&world).next_target_mode, 1, "monsters");
    assert_eq!(settings_of(&world).potion_percent, 50);
    say(&mut world, ".play loot");
    assert!(!settings_of(&world).pickup, "and toggles off");
    say(&mut world, ".play loot");
    assert!(settings_of(&world).pickup, "and back on");

    assert!(!settings_of(&world).auto_attack, "attack starts off");
    say(&mut world, ".play attack");
    assert!(settings_of(&world).auto_attack);

    say(&mut world, ".play mode2");
    assert_eq!(settings_of(&world).next_target_mode, 2);
    assert!(settings_of(&world).respectful_hunting, "respect starts on");
    say(&mut world, ".play respect");
    assert!(!settings_of(&world).respectful_hunting);
    say(&mut world, ".play range");
    assert!(settings_of(&world).short_range);

    say(&mut world, ".play percent 250");
    assert_eq!(settings_of(&world).potion_percent, 100, "clamped high");
    say(&mut world, ".play percent -5");
    assert_eq!(settings_of(&world).potion_percent, 100, "not numeric: kept");
    say(&mut world, ".play percent 0");
    assert_eq!(settings_of(&world).potion_percent, 0);

    say(&mut world, ".play start");
    assert!(settings_of(&world).active);
    say(&mut world, ".play stop");
    assert!(!settings_of(&world).active);
    drain(&mut rx);
}

#[test]
fn the_loop_targets_the_nearest_monster() {
    let (mut world, _rx) = auto_play_player(PLAYER);
    add_mob(&mut world, 4001, 20001, 500, 0);
    add_mob(&mut world, 4002, 20002, 200, 0);
    set(&mut world, |s| s.active = true);

    play::tick(&mut world);

    assert_eq!(
        combat::target::current(&world, PLAYER),
        Some(4002),
        "the closer of the two"
    );
}

#[test]
fn a_dead_target_is_released() {
    let (mut world, _rx) = auto_play_player(PLAYER);
    add_mob(&mut world, 4001, 20001, 200, 0);
    set(&mut world, |s| s.active = true);
    play::tick(&mut world);
    assert_eq!(combat::target::current(&world, PLAYER), Some(4001));

    world.vitals_mut(4001).dead = true;
    add_mob(&mut world, 4002, 20002, 400, 0);
    play::tick(&mut world);
    assert_eq!(
        combat::target::current(&world, PLAYER),
        Some(4002),
        "moved on to the live one"
    );
}

#[test]
fn respectful_hunting_skips_a_busy_mob() {
    let (mut world, _rx) = auto_play_player(PLAYER);
    add_mob(&mut world, 4001, 20001, 200, 0);
    add_mob(&mut world, 4002, 20002, 400, 0);
    world.objects.add_components(&4001, TargetRef(Some(9999)));
    set(&mut world, |s| {
        s.active = true;
        s.respectful_hunting = true;
    });

    play::tick(&mut world);
    assert_eq!(
        combat::target::current(&world, PLAYER),
        Some(4002),
        "the busy one is left alone"
    );

    // A valid target ends the pass before any re-scan, so the held one has to
    // be cleared first.
    world.objects.add_components(&PLAYER, TargetRef(None));
    set(&mut world, |s| {
        s.active = true;
        s.respectful_hunting = false;
    });
    play::tick(&mut world);
    assert_eq!(combat::target::current(&world, PLAYER), Some(4001));
}

#[test]
fn short_range_limits_the_scan() {
    let (mut world, _rx) = auto_play_player(PLAYER);
    world.cfg.auto_play.short_range = 300;
    world.cfg.auto_play.long_range = 500;
    add_mob(&mut world, 4001, 20001, 400, 0);
    set(&mut world, |s| {
        s.active = true;
        s.short_range = true;
    });

    play::tick(&mut world);
    assert!(
        combat::target::current(&world, PLAYER).is_none(),
        "out of the short range"
    );

    set(&mut world, |s| s.short_range = false);
    world.cfg.auto_play.long_range = 399;
    play::tick(&mut world);
    assert!(
        combat::target::current(&world, PLAYER).is_none(),
        "out of the long range too"
    );
    world.cfg.auto_play.long_range = 500;
    play::tick(&mut world);
    assert_eq!(
        combat::target::current(&world, PLAYER),
        Some(4001),
        "inside the long range"
    );
}

#[test]
fn the_target_mode_filters_what_counts() {
    let (mut world, _rx) = auto_play_player(PLAYER);
    add_mob(&mut world, 4001, 20001, 200, 0);
    add_test_npc(&mut world, 4002, 30001, "Folk", 10, 300, 0, 0);
    set(&mut world, |s| {
        s.active = true;
        s.next_target_mode = 3;
    });

    play::tick(&mut world);
    assert_eq!(
        combat::target::current(&world, PLAYER),
        Some(4002),
        "mode 3 takes the Folk, not the nearer monster"
    );
}

#[test]
fn loot_in_reach_is_picked_up_unless_ignored() {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};

    let (mut world, _rx) = auto_play_player(PLAYER);
    insert_adena_template(&mut world);
    world.cfg.auto_play.ignored_pickup_items.insert(57);
    spawn_ground_item(&mut world, 57, 100, 0, 30, 0, 0, 0, DropSource::Npc);
    set(&mut world, |s| {
        s.active = true;
        s.pickup = true;
    });

    play::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, 57), 0, "ignored: not looted");

    world.cfg.auto_play.ignored_pickup_items.clear();
    play::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, 57), 100, "the loop looted it");
}

use data::model::components::player::AutoUseSettings;

const SHOT: i32 = 1835;
const POTION: i32 = 1540;
const BUFF_SKILL: i32 = 1204;
const ATTACK_SKILL: i32 = 3;

fn use_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = auto_play_player(PLAYER);
    insert_skill_item(&mut world, SHOT, 9201);
    insert_skill_item(&mut world, POTION, 9202);
    let v = world.vitals_mut(PLAYER);
    v.max_hp = 1000;
    v.cur_hp = 1000.0;
    (world, rx)
}

fn auto_use(world: &World) -> AutoUseSettings {
    use_items::settings(world, PLAYER)
}

#[test]
fn supply_items_are_used_and_missing_ones_forgotten() {
    let (mut world, _rx) = use_world();
    give_item(&mut world, PLAYER, 0x4D00_0010, SHOT, 2);
    set(&mut world, |s| s.active = true);
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            supply_items: vec![SHOT],
            ..Default::default()
        },
    );

    use_items::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, SHOT), 1, "one was used");

    world.bag_mut(PLAYER).remove_item(SHOT, 1);
    use_items::tick(&mut world);
    assert!(
        auto_use(&world).supply_items.is_empty(),
        "a vanished item is forgotten, not retried"
    );
}

#[test]
fn the_potion_drinks_below_the_threshold() {
    let (mut world, _rx) = use_world();
    give_item(&mut world, PLAYER, 0x4D00_0020, POTION, 1);
    set(&mut world, |s| {
        s.active = true;
        s.potion_percent = 70;
    });
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            potion_item: POTION,
            ..Default::default()
        },
    );

    use_items::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, POTION), 1);

    world.vitals_mut(PLAYER).cur_hp = 500.0;
    use_items::tick(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, POTION),
        0,
        "drunk at 50 % of 1000"
    );

    use_items::tick(&mut world);
    assert_eq!(auto_use(&world).potion_item, 0);
}

#[test]
fn a_peace_zone_stops_items_and_buffs() {
    let (mut world, _rx) = use_world();
    give_item(&mut world, PLAYER, 0x4D00_0030, SHOT, 2);
    world.data.skill_data.insert_for_test(Skill {
        id: BUFF_SKILL,
        name: "Wind Walk".into(),
        abnormal_time: 600,
        effects: vec![model::skill::effects::SkillEffect::StatModifier(
            test_stat_modifier_effect(),
        )],
        ..Default::default()
    });
    world.comp_mut::<SkillBook>(PLAYER).0.insert(BUFF_SKILL, 1);
    set(&mut world, |s| s.active = true);
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            buffs: vec![BUFF_SKILL],
            supply_items: vec![SHOT],
            ..Default::default()
        },
    );
    world
        .comp_mut::<model::components::space::ZoneFlags>(PLAYER)
        .mask |= data::zone_data::ZoneKind::Peace.bit();

    let buffing = |world: &World| {
        world.objects.has_component::<Casting>(&PLAYER)
            || all_buff_ids(world, PLAYER).contains(&BUFF_SKILL)
    };

    use_items::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, SHOT), 2, "no shots in town");
    assert!(!buffing(&world), "nor buffs");

    world
        .comp_mut::<model::components::space::ZoneFlags>(PLAYER)
        .mask &= !data::zone_data::ZoneKind::Peace.bit();
    use_items::tick(&mut world);
    assert_eq!(item_count(&world, PLAYER, SHOT), 1, "a shot outside");
    for _ in 0..20 {
        advance_ticks(&mut world, 5);
        use_items::tick(&mut world);
    }
    assert!(
        all_buff_ids(&world, PLAYER).contains(&BUFF_SKILL),
        "and the buff"
    );
}

#[test]
fn unknown_skills_are_forgotten() {
    const KNOWN_BUFF: i32 = 1068;
    const KNOWN_ATTACK: i32 = 16;
    let (mut world, _rx) = use_world();
    let book = world.comp_mut::<SkillBook>(PLAYER);
    book.0.insert(KNOWN_BUFF, 1);
    book.0.insert(KNOWN_ATTACK, 1);
    set(&mut world, |s| s.active = true);
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            buffs: vec![BUFF_SKILL, KNOWN_BUFF],
            skills: vec![ATTACK_SKILL, KNOWN_ATTACK],
            ..Default::default()
        },
    );

    use_items::tick(&mut world);
    assert_eq!(auto_use(&world).buffs, [KNOWN_BUFF]);
    assert_eq!(auto_use(&world).skills, [KNOWN_ATTACK]);
}

#[test]
fn the_skill_page_sorts_buffs_from_attack_skills() {
    let (mut world, _rx) = use_world();
    for (id, target, effect_point) in [
        (BUFF_SKILL, TargetType::Self_, 100),
        (ATTACK_SKILL, TargetType::Enemy, -100),
    ] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            name: format!("Skill {id}"),
            target_type: target,
            effect_point,
            ..Default::default()
        });
        world.comp_mut::<SkillBook>(PLAYER).0.insert(id, 1);
    }

    say(&mut world, &format!(".playskills 1 {BUFF_SKILL}"));
    assert_eq!(
        auto_use(&world).buffs,
        vec![BUFF_SKILL],
        "no negative effect → buff"
    );
    commons::assert_empty!(auto_use(&world).skills);

    say(&mut world, &format!(".playskills 1 {ATTACK_SKILL}"));
    assert_eq!(
        auto_use(&world).skills,
        vec![ATTACK_SKILL],
        "→ attack skill"
    );

    say(&mut world, &format!(".playskills 1 {BUFF_SKILL}"));
    assert!(auto_use(&world).buffs.is_empty(), "toggled back off");
}

#[test]
fn the_potion_page_is_one_slot() {
    const POTION_2: i32 = 1539;
    let (mut world, _rx) = use_world();
    let mut t = world.data.item_data.get(POTION).unwrap().clone();
    t.item_id = POTION_2;
    world.data.item_data.insert_for_test(t);
    let mut healing = skill_by_id(&world, 9202, 1).expect("the potion's skill");
    healing.abnormal_type = "HP_RECOVER".into();
    world.data.skill_data.insert_for_test(healing);
    give_item(&mut world, PLAYER, 0x4D00_0040, POTION, 1);
    give_item(&mut world, PLAYER, 0x4D00_0041, SHOT, 1);
    give_item(&mut world, PLAYER, 0x4D00_0042, POTION_2, 1);
    say(&mut world, &format!(".playpotion 1 {POTION}"));
    assert_eq!(auto_use(&world).potion_item, POTION);
    say(&mut world, &format!(".playpotion 1 {SHOT}"));
    assert_eq!(auto_use(&world).potion_item, POTION, "a shot is no potion");
    say(&mut world, &format!(".playpotion 1 {POTION_2}"));
    assert_eq!(
        auto_use(&world).potion_item,
        POTION_2,
        "replaced, not added"
    );
    say(&mut world, &format!(".playpotion 1 {POTION_2}"));
    assert_eq!(auto_use(&world).potion_item, 0, "same row clears it");
}

#[test]
fn starting_ends_spawn_protection_and_a_teleport_stops_the_loop() {
    use crate::game_loop::automation::play::is_auto_playing;
    use crate::game_loop::combat::spawn_protection;

    let (mut world, mut rx) = auto_play_player(PLAYER);
    world.cfg.character.player_spawn_protection = 600;
    spawn_protection::arm(&mut world, PLAYER);
    assert!(spawn_protection::is_protected(&world, PLAYER));

    say(&mut world, ".play start");
    assert!(is_auto_playing(&world, PLAYER));
    assert!(!spawn_protection::is_protected(&world, PLAYER));

    world.player_mut(PLAYER).teleporting = true;
    game_loop::death::handle_appearing(&mut world, 1);
    assert!(!is_auto_playing(&world, PLAYER), "stopped on arrival");
    drain(&mut rx);
}
