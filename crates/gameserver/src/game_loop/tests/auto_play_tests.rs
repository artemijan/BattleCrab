//! Essence auto play: the auto-play window (`ExAutoPlaySetting`), the
//! auto-use shortcuts (`ExRequestActivateAutoShortcut`), and the two loops.

use super::*;
use crate::game_loop::automation::{auto_shortcuts, play, use_items};
use crate::model::components::combat::{Casting, TargetRef};
use crate::model::components::player::{
    AUTO_USE_SETTINGS, AUTO_USE_SHORTCUTS, AutoPlaySettings, AutoUseSettings, PlayerVariables,
};
use crate::model::components::skills::{Buffs, SkillBook};
use crate::model::components::stats::Vitals;
use crate::model::inventory::Inventory;
use crate::model::shortcut::ShortcutType;
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 3001;
const SHOT: i32 = 1835;
const POTION: i32 = 1540;
const BUFF_SKILL: i32 = 1204;
const ATTACK_SKILL: i32 = 3;

fn play_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4D00_0000..0x4D00_0100;
    world.cfg.auto_play.enabled = true;
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    (world, rx)
}

fn add_mob(world: &mut World, oid: i32, npc_id: i32, x: i32, y: i32) {
    add_test_npc(world, oid, npc_id, "Monster", 10, x, y, 0);
}

fn settings_of(world: &World) -> AutoPlaySettings {
    play::settings(world, PLAYER)
}

fn set(world: &mut World, f: impl FnOnce(&mut AutoPlaySettings)) {
    let mut s = settings_of(world);
    f(&mut s);
    world.objects.add_components(&PLAYER, s);
}

fn auto_use(world: &World) -> AutoUseSettings {
    use_items::settings(world, PLAYER)
}

fn target_of(world: &World) -> Option<i32> {
    world
        .objects
        .get_component::<TargetRef>(&PLAYER)
        .and_then(|t| t.0)
}

fn var(world: &World, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<PlayerVariables>(&PLAYER)
        .and_then(|v| v.get_str(key).map(str::to_string))
}

/// An `ExAutoPlaySetting` body.
#[allow(clippy::too_many_arguments)]
fn setting_body(
    active: bool,
    pickup: bool,
    mode: i16,
    short: bool,
    potion: i32,
    respectful: bool,
) -> Vec<u8> {
    let mut w = commons::network::PacketWriter::new();
    w.write_i16(7); // options
    w.write_u8(u8::from(active));
    w.write_u8(u8::from(pickup));
    w.write_i16(mode);
    w.write_u8(u8::from(short));
    w.write_i32(potion);
    w.write_i32(40); // pet potion
    w.write_u8(u8::from(respectful));
    w.write_u8(2); // macro index
    w.into_bytes()
}

fn activate_body(position: i16, active: bool) -> Vec<u8> {
    let mut w = commons::network::PacketWriter::new();
    w.write_i16(position);
    w.write_u8(u8::from(active));
    w.into_bytes()
}

/// Turn on auto attack (action 2), which makes the loop a fighter.
fn auto_attack_on(world: &mut World) {
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            actions: vec![2],
            ..Default::default()
        },
    );
}

fn put_shortcut(world: &mut World, slot: i32, page: i32, kind: ShortcutType, id: i32) {
    world
        .objects
        .get_component_mut::<crate::model::components::player::Shortcuts>(&PLAYER)
        .unwrap()
        .put(Shortcut {
            slot,
            page,
            kind,
            id,
            level: 1,
            character_type: 1,
            shared_reuse_group: 0,
            auto_use: false,
        });
}

fn shortcut(world: &World, slot: i32, page: i32) -> Shortcut {
    *world
        .objects
        .get_component::<crate::model::components::player::Shortcuts>(&PLAYER)
        .unwrap()
        .get(slot, page)
        .unwrap()
}

// ---------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------

/// The window's settings are echoed, stored in `AUTO_USE_SETTINGS`, and its
/// switch starts and stops auto play.
#[test]
fn the_window_stores_its_settings_and_starts_auto_play() {
    let (mut world, mut rx) = play_world();
    drain(&mut rx);
    play::handle_auto_play_setting(&mut world, 1, &setting_body(true, true, 1, true, 60, true));
    let s = settings_of(&world);
    assert!(s.active && s.pickup && s.short_range && s.respectful_hunting);
    assert_eq!(
        (
            s.options,
            s.next_target_mode,
            s.potion_percent,
            s.pet_potion_percent
        ),
        (7, 1, 60, 40)
    );
    assert_eq!(
        var(&world, AUTO_USE_SETTINGS).as_deref(),
        Some("7,1,1,1,1,60,1,40,2")
    );
    let echo: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| is_ex(p, opcodes::EX_AUTOPLAY_SETTING))
        .collect();
    assert_eq!(echo.len(), 1);
    assert_eq!(echo[0][5], 1, "active echoed");

    play::handle_auto_play_setting(&mut world, 1, &setting_body(false, true, 1, true, 60, true));
    assert!(!settings_of(&world).active, "and stopped");
}

/// The login restore sends the stored window, and the client's first
/// (disabled) `ExAutoPlaySetting` after it is ignored. Auto play restarts
/// only under `ResumeAutoPlay`.
#[test]
fn the_login_restore_survives_the_clients_first_setting() {
    let (mut world, mut rx) = play_world();
    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
        .set(AUTO_USE_SETTINGS, "3,1,1,2,0,50,1,30,0");
    drain(&mut rx);
    play::restore_auto_settings(&mut world, PLAYER);
    let s = settings_of(&world);
    assert!(!s.active, "ResumeAutoPlay is off");
    assert!(s.resumed && s.pickup && s.respectful_hunting);
    assert_eq!(
        (s.next_target_mode, s.potion_percent, s.pet_potion_percent),
        (2, 50, 30)
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_AUTOPLAY_SETTING))
    );

    play::handle_auto_play_setting(
        &mut world,
        1,
        &setting_body(false, false, 0, false, 0, false),
    );
    let s = settings_of(&world);
    assert!(
        !s.resumed && s.pickup && s.potion_percent == 50,
        "the default is skipped"
    );

    world.cfg.auto_play.resume = true;
    play::restore_auto_settings(&mut world, PLAYER);
    assert!(settings_of(&world).active, "resumed");
}

// ---------------------------------------------------------------------------
// The auto-play loop
// ---------------------------------------------------------------------------

/// The loop targets the **nearest** monster; a fighter hands it to the
/// client's attack macro, a caster (no auto attack action) only targets it.
#[test]
fn the_loop_targets_the_nearest_monster() {
    let (mut world, mut rx) = play_world();
    add_mob(&mut world, 4001, 20001, 500, 0);
    add_mob(&mut world, 4002, 20002, 200, 0);
    set(&mut world, |s| s.active = true);
    drain(&mut rx);

    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4002), "the closer of the two");
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_AUTOPLAY_DO_MACRO)),
        "a caster gets no macro"
    );

    world.objects.add_components(&PLAYER, TargetRef(None));
    auto_attack_on(&mut world);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4002));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_AUTOPLAY_DO_MACRO))
    );
}

/// A dead target is dropped and replaced on the next pass.
#[test]
fn a_dead_target_is_released() {
    let (mut world, _rx) = play_world();
    add_mob(&mut world, 4001, 20001, 200, 0);
    set(&mut world, |s| s.active = true);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4001));

    world
        .objects
        .get_component_mut::<Vitals>(&4001)
        .unwrap()
        .dead = true;
    add_mob(&mut world, 4002, 20002, 400, 0);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4002), "moved on to the live one");
}

/// `isRespectfulHunting`: a mob already fighting someone else is skipped.
#[test]
fn respectful_hunting_skips_a_busy_mob() {
    let (mut world, _rx) = play_world();
    add_mob(&mut world, 4001, 20001, 200, 0);
    add_mob(&mut world, 4002, 20002, 400, 0);
    world.objects.add_components(&4001, TargetRef(Some(9999)));
    set(&mut world, |s| {
        s.active = true;
        s.respectful_hunting = true;
    });
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4002), "the busy one is left alone");

    world.objects.add_components(&PLAYER, TargetRef(None));
    set(&mut world, |s| s.respectful_hunting = false);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4001));
}

/// `isShortRange` scans 600 units; the characters and counterattack modes
/// ignore it.
#[test]
fn short_range_limits_the_scan() {
    let (mut world, _rx) = play_world();
    add_mob(&mut world, 4001, 20001, 900, 0);
    set(&mut world, |s| {
        s.active = true;
        s.short_range = true;
    });
    play::tick(&mut world);
    assert_eq!(target_of(&world), None, "900 > the 600-unit short range");

    set(&mut world, |s| s.next_target_mode = 4);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4001), "counterattack scans 1400");
}

/// Mode 3 wants NPCs, so a monster no longer qualifies.
#[test]
fn the_target_mode_filters_what_counts() {
    let (mut world, _rx) = play_world();
    add_mob(&mut world, 4001, 20001, 200, 0);
    add_test_npc(&mut world, 4002, 30001, "Folk", 10, 300, 0, 0);
    set(&mut world, |s| {
        s.active = true;
        s.next_target_mode = 3;
    });
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4002), "mode 3 takes the Folk");

    world.objects.add_components(&PLAYER, TargetRef(None));
    set(&mut world, |s| s.next_target_mode = 1);
    play::tick(&mut world);
    assert_eq!(target_of(&world), Some(4001), "mode 1 the monster");
}

/// With pickup on, loot in reach is taken; `IgnoredAutoPickItems` is not.
#[test]
fn loot_in_reach_is_picked_up_unless_ignored() {
    use crate::game_loop::items::ground_items::DropSource;

    for ignored in [false, true] {
        let (mut world, _rx) = play_world();
        insert_adena_template(&mut world);
        if ignored {
            world.cfg.auto_play.ignored_pickup_items.insert(57);
        }
        crate::game_loop::items::ground_items::spawn_ground_item(
            &mut world,
            57,
            100,
            0,
            30,
            0,
            0,
            0,
            DropSource::Npc,
        );
        set(&mut world, |s| {
            s.active = true;
            s.pickup = true;
        });
        play::tick(&mut world);
        let looted = world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .map_or(0, |i| i.count_of(57));
        assert_eq!(looted, if ignored { 0 } else { 100 });
    }
}

/// A teleport ends both loops and switches the client's window off.
#[test]
fn a_teleport_stops_auto_play() {
    let (mut world, mut rx) = play_world();
    set(&mut world, |s| s.active = true);
    world.objects.add_components(
        &PLAYER,
        AutoUseSettings {
            actions: vec![2],
            ..Default::default()
        },
    );
    world.auto_use_players.insert(PLAYER);
    drain(&mut rx);
    play::stop_and_send(&mut world, PLAYER);
    assert!(!settings_of(&world).active);
    assert!(
        world.auto_use_players.contains(&PLAYER),
        "auto use stays while something is switched on"
    );
    let sent = drain(&mut rx);
    let setting = sent
        .iter()
        .find(|p| is_ex(p, opcodes::EX_AUTOPLAY_SETTING))
        .unwrap();
    assert_eq!(setting[5], 0, "sent switched off");
}

// ---------------------------------------------------------------------------
// The auto-use shortcuts
// ---------------------------------------------------------------------------

fn use_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = play_world();
    for (item_id, skill_id, potion) in [(SHOT, 9201, false), (POTION, 9202, true)] {
        let mut t = crate::data::item_data::template::ItemTemplate::default();
        t.item_id = item_id;
        t.name = format!("Item {item_id}");
        t.is_stackable = true;
        t.handler = crate::data::item_data::kinds::ItemHandler::ItemSkills;
        t.item_skills = vec![(skill_id, 1)];
        t.default_action = crate::data::item_data::kinds::ActionType::SkillReduce;
        t.immediate_effect = true;
        if potion {
            t.etc_item_type = crate::data::item_data::kinds::EtcItemType::Potion;
        }
        world.data.item_data.insert_for_test(t);
        world.data.skill_data.insert_for_test(Skill {
            id: skill_id,
            level: 1,
            name: format!("Effect {skill_id}"),
            ..Default::default()
        });
    }
    for (id, effect_point) in [(BUFF_SKILL, 0), (ATTACK_SKILL, -100)] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            name: format!("Skill {id}"),
            effect_point,
            ..Default::default()
        });
    }
    {
        let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
        v.max_hp = 1000;
        v.cur_hp = 1000.0;
    }
    (world, rx)
}

fn learn(world: &mut World, skill_id: i32) {
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(skill_id, 1);
}

/// An item on a supply page joins the supply items; its slot is flagged,
/// echoed and remembered, and switching it off undoes all three.
#[test]
fn a_supply_shortcut_switches_its_item_on_and_off() {
    let (mut world, mut rx) = use_world();
    give_to_player(&mut world, SHOT, 5, 0x4D00_0010, PLAYER);
    put_shortcut(&mut world, 3, 22, ShortcutType::Item, 0x4D00_0010);
    drain(&mut rx);

    auto_shortcuts::handle_activate_auto_shortcut(&mut world, 1, &activate_body(3 + 22 * 12, true));
    assert_eq!(auto_use(&world).supply_items, vec![SHOT]);
    assert!(shortcut(&world, 3, 22).auto_use);
    assert_eq!(var(&world, AUTO_USE_SHORTCUTS).as_deref(), Some("267"));
    assert!(world.auto_use_players.contains(&PLAYER));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_ACTIVATE_AUTO_SHORTCUT))
    );

    auto_shortcuts::handle_activate_auto_shortcut(
        &mut world,
        1,
        &activate_body(3 + 22 * 12, false),
    );
    assert!(auto_use(&world).supply_items.is_empty());
    assert!(!shortcut(&world, 3, 22).auto_use);
    assert_eq!(
        var(&world, AUTO_USE_SHORTCUTS),
        None,
        "an empty list is removed"
    );
    assert!(
        !world.auto_use_players.contains(&PLAYER),
        "nothing left: out of the pool"
    );
}

/// Page 23 slot 1 is the potion slot; a skill goes to the attack skills when
/// it has a negative effect and to the buffs otherwise; anything else on the
/// bar is an action.
#[test]
fn shortcuts_sort_into_potion_skills_buffs_and_actions() {
    let (mut world, _rx) = use_world();
    give_to_player(&mut world, POTION, 1, 0x4D00_0020, PLAYER);
    learn(&mut world, BUFF_SKILL);
    learn(&mut world, ATTACK_SKILL);
    put_shortcut(&mut world, 1, 23, ShortcutType::Item, 0x4D00_0020);
    put_shortcut(&mut world, 0, 0, ShortcutType::Skill, BUFF_SKILL);
    put_shortcut(&mut world, 1, 0, ShortcutType::Skill, ATTACK_SKILL);
    put_shortcut(&mut world, 2, 0, ShortcutType::Action, 2);
    for position in [1 + 23 * 12, 0, 1, 2] {
        auto_shortcuts::handle_activate_auto_shortcut(
            &mut world,
            1,
            &activate_body(position, true),
        );
    }
    let s = auto_use(&world);
    assert_eq!(s.potion_item, POTION);
    assert_eq!(s.buffs, vec![BUFF_SKILL]);
    assert_eq!(s.skills, vec![ATTACK_SKILL]);
    assert_eq!(s.actions, vec![2]);
}

/// The supply pages' own switch (position -1) turns every item on both
/// supply pages on.
#[test]
fn the_supply_switch_covers_both_pages() {
    let (mut world, _rx) = use_world();
    give_to_player(&mut world, SHOT, 5, 0x4D00_0030, PLAYER);
    give_to_player(&mut world, POTION, 5, 0x4D00_0031, PLAYER);
    put_shortcut(&mut world, 0, 22, ShortcutType::Item, 0x4D00_0030);
    put_shortcut(&mut world, 5, 24, ShortcutType::Item, 0x4D00_0031);
    auto_shortcuts::handle_activate_auto_shortcut(&mut world, 1, &activate_body(-1, true));
    let mut items = auto_use(&world).supply_items;
    items.sort();
    assert_eq!(items, vec![POTION, SHOT]);
    assert!(shortcut(&world, 0, 22).auto_use && shortcut(&world, 5, 24).auto_use);
}

/// At login the remembered positions switch their contents back on.
#[test]
fn the_login_restore_switches_shortcuts_back_on() {
    let (mut world, _rx) = use_world();
    give_to_player(&mut world, SHOT, 5, 0x4D00_0040, PLAYER);
    learn(&mut world, ATTACK_SKILL);
    put_shortcut(&mut world, 0, 22, ShortcutType::Item, 0x4D00_0040);
    put_shortcut(&mut world, 1, 0, ShortcutType::Skill, ATTACK_SKILL);
    put_shortcut(&mut world, 2, 0, ShortcutType::Skill, BUFF_SKILL);
    world
        .objects
        .get_component_mut::<PlayerVariables>(&PLAYER)
        .unwrap()
        .set(AUTO_USE_SHORTCUTS, "264,1,2");
    auto_shortcuts::restore_auto_shortcuts(&mut world, PLAYER);
    let s = auto_use(&world);
    assert_eq!((s.supply_items, s.skills), (vec![SHOT], vec![ATTACK_SKILL]));
    assert!(s.buffs.is_empty(), "an unknown skill stays off");
    assert!(!shortcut(&world, 2, 0).auto_use);
    assert!(world.auto_use_players.contains(&PLAYER));
}

/// Deleting the last shortcut of an auto-used skill takes it off auto use;
/// with a second slot holding it, the second slot keeps it on.
#[test]
fn deleting_a_shortcut_hands_its_auto_use_on() {
    let (mut world, _rx) = use_world();
    learn(&mut world, ATTACK_SKILL);
    put_shortcut(&mut world, 1, 0, ShortcutType::Skill, ATTACK_SKILL);
    put_shortcut(&mut world, 4, 1, ShortcutType::Skill, ATTACK_SKILL);
    auto_shortcuts::handle_activate_auto_shortcut(&mut world, 1, &activate_body(1, true));
    assert!(shortcut(&world, 4, 1).auto_use, "every slot of the skill");

    let del = |slot: i32| {
        let mut w = commons::network::PacketWriter::new();
        w.write_i32(slot);
        w.into_bytes()
    };
    crate::game_loop::client::shortcuts::handle_request_short_cut_del(&mut world, 1, &del(1));
    assert_eq!(
        auto_use(&world).skills,
        vec![ATTACK_SKILL],
        "the other slot keeps it"
    );
    assert_eq!(var(&world, AUTO_USE_SHORTCUTS).as_deref(), Some("16"));

    crate::game_loop::client::shortcuts::handle_request_short_cut_del(&mut world, 1, &del(16));
    assert!(
        auto_use(&world).skills.is_empty(),
        "the last one takes it off"
    );
}

// ---------------------------------------------------------------------------
// The auto-use loop
// ---------------------------------------------------------------------------

/// A supply item is used; one the player no longer carries is **dropped from
/// the list**, and with nothing left the player leaves the pool.
#[test]
fn supply_items_are_used_and_missing_ones_forgotten() {
    let (mut world, _rx) = use_world();
    give_to_player(&mut world, SHOT, 2, 0x4D00_0050, PLAYER);
    use_items::add_auto_supply_item(&mut world, PLAYER, SHOT);

    use_items::tick(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .map_or(0, |i| i.count_of(SHOT)),
        1,
        "one was used"
    );

    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .remove_item(SHOT, 1);
    use_items::tick(&mut world);
    assert!(auto_use(&world).supply_items.is_empty(), "forgotten");
    use_items::tick(&mut world);
    assert!(
        !world.auto_use_players.contains(&PLAYER),
        "and out of the pool"
    );
}

/// A supply item with a reuse is stamped on use and skipped while the stamp
/// runs, with no message; the use counts for `useitem`.
#[test]
fn a_supply_item_waits_out_its_own_reuse() {
    use crate::data::daily_mission_data::{DailyMission, DailyMissionData, MissionHandler};
    let (mut world, mut rx) = use_world();
    let mut t = world.data.item_data.get(SHOT).unwrap().clone();
    t.reuse_delay = 10_000;
    world.data.item_data.insert_for_test(t);
    world.data.daily_missions = DailyMissionData::from_missions(vec![DailyMission {
        id: 1,
        rewards: Vec::new(),
        class_restriction: Vec::new(),
        required_completions: 5,
        daily_reset: true,
        is_one_time: false,
        main_class_only: false,
        dual_class_only: false,
        displayed_when_not_available: true,
        level_param: -1,
        handler: Some(MissionHandler::UseItem {
            min_level: 0,
            max_level: 99,
            item_ids: vec![SHOT],
        }),
    }]);
    give_to_player(&mut world, SHOT, 3, 0x4D00_0050, PLAYER);
    use_items::add_auto_supply_item(&mut world, PLAYER, SHOT);
    let count = |w: &World| {
        w.objects
            .get_component::<Inventory>(&PLAYER)
            .map_or(0, |i| i.count_of(SHOT))
    };

    use_items::tick(&mut world);
    assert_eq!(count(&world), 2);
    drain(&mut rx);
    use_items::tick(&mut world);
    assert_eq!(count(&world), 2, "inside the reuse");
    assert!(
        drain(&mut rx).iter().all(|p| sysmsg_id(p).is_none()),
        "silently"
    );
    world.tick += 100;
    use_items::tick(&mut world);
    assert_eq!(count(&world), 1);
    let progress = world
        .objects
        .get_component::<crate::model::components::player::DailyMissions>(&PLAYER)
        .and_then(|d| d.0.get(&1))
        .map(|e| e.progress);
    assert_eq!(progress, Some(2));
}

/// The potion is drunk under the window's percentage, and the slot clears
/// when the potion runs out.
#[test]
fn the_potion_drinks_below_the_threshold() {
    let (mut world, _rx) = use_world();
    give_to_player(&mut world, POTION, 1, 0x4D00_0060, PLAYER);
    set(&mut world, |s| s.potion_percent = 70);
    use_items::set_auto_potion_item(&mut world, PLAYER, POTION);

    use_items::tick(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .map_or(0, |i| i.count_of(POTION)),
        1,
        "full HP: nothing"
    );

    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = 500.0;
    use_items::tick(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .map_or(0, |i| i.count_of(POTION)),
        0,
        "drunk at 50 % of 1000"
    );
    use_items::tick(&mut world);
    assert_eq!(auto_use(&world).potion_item, 0);
}

/// Essence casts no buffs and uses no supply items in a peace zone.
#[test]
fn a_peace_zone_stops_items_and_buffs() {
    let (mut world, _rx) = use_world();
    give_to_player(&mut world, SHOT, 2, 0x4D00_0070, PLAYER);
    learn(&mut world, BUFF_SKILL);
    use_items::add_auto_buff(&mut world, PLAYER, BUFF_SKILL);
    use_items::add_auto_supply_item(&mut world, PLAYER, SHOT);
    world
        .objects
        .get_component_mut::<model::components::space::ZoneFlags>(&PLAYER)
        .unwrap()
        .mask |= crate::data::zone_data::ZoneKind::Peace.bit();

    use_items::tick(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .map_or(0, |i| i.count_of(SHOT)),
        2,
        "no shots in town"
    );
    let buffed = world.objects.has_component::<Casting>(&PLAYER)
        || world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == BUFF_SKILL));
    assert!(!buffed, "and no buffs either");
}

/// Outside town the buff goes up; a buff nobody knows leaves the list.
#[test]
fn buffs_are_cast_and_unknown_ones_forgotten() {
    let (mut world, _rx) = use_world();
    learn(&mut world, BUFF_SKILL);
    use_items::add_auto_buff(&mut world, PLAYER, 4321);
    use_items::add_auto_buff(&mut world, PLAYER, BUFF_SKILL);
    use_items::tick(&mut world);
    let buffed = world.objects.has_component::<Casting>(&PLAYER)
        || world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == BUFF_SKILL));
    assert!(buffed);
    assert_eq!(auto_use(&world).buffs, vec![BUFF_SKILL], "4321 forgotten");
}

/// Attack skills wait for auto play, and take turns through the list.
#[test]
fn attack_skills_only_fire_during_auto_play() {
    let (mut world, _rx) = use_world();
    learn(&mut world, ATTACK_SKILL);
    add_mob(&mut world, 4001, 20001, 100, 0);
    world.objects.add_components(&PLAYER, TargetRef(Some(4001)));
    use_items::add_auto_skill(&mut world, PLAYER, ATTACK_SKILL);

    use_items::tick(&mut world);
    assert_eq!(
        auto_use(&world).skill_index,
        0,
        "not while auto play is off"
    );

    set(&mut world, |s| s.active = true);
    use_items::tick(&mut world);
    assert_eq!(auto_use(&world).skill_index, 1, "the turn moved on");
}
