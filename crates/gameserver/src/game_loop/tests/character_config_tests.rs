use super::*;
use data::config::character::CharacterConfig;

#[test]
fn the_keys_java_reshapes_are_reshaped_on_the_read() {
    use data::model::punishment::IllegalActionPunishment;

    let player = "MaximumPlayerLevel = 50\n\
        AltClanMembersTimeForBonus = 45mins\n\
        NpcTalkBlockingTime = 3\n\
        MentorPenaltyForMenteeComplete = 30\n\
        MaxSubclass = 9\n\
        AltPartyMaxMembers = 1\n\
        PartyInviteTimeout = 9000\n\
        TeleportWatchdogTimeout = 7\n\
        MaxAdena = -1\n\
        ForbiddenNames = Admin, ,gm \n\
        AutoLootItemIds = 57, 5575,x\n\
        EnchantBlackList = 30,10,20\n\
        FakeDeathUntarget = True \n\
        FakeDeathDamageStand = True\n\
        AltGameCancelByHit = bow\n\
        OverEnchantPunishment = KICK\n\
        EnableModifySkillDuration = False\n\
        SkillDurationList = 1078,7200\n";
    let c = data::dist::with_datapack_files(
        &[
            ("config/Player.ini", player),
            ("config/General.ini", "CharacterDataStoreInterval = 0\n"),
            ("config/PVP.ini", "VampiricAttackAffectsPvP = True\n"),
        ],
        CharacterConfig::load_from,
    );
    assert_eq!(c.maximum_player_level, 51, "`PLAYER_MAXIMUM_LEVEL++`");
    assert_eq!(c.alt_clan_members_time_for_bonus_ms, 45 * 60 * 1000);
    assert_eq!(c.player_movement_block_time_ms, 3000);
    assert_eq!(c.mentor_penalty_for_mentee_complete, 30 * 86_400_000);
    assert_eq!(c.max_subclass, 3, "at most three");
    assert_eq!(c.alt_party_max_members, 2, "at least two");
    assert_eq!(c.party_invite_timeout_secs, 600);
    assert_eq!(c.teleport_watchdog_timeout_ticks, 70, "seconds to ticks");
    assert_eq!(c.max_adena, i64::MAX, "negative: no limit");
    assert_eq!(c.forbidden_names, ["admin", "gm"]);
    assert_eq!(c.auto_loot_item_ids.len(), 2);
    assert!(c.auto_loot_item_ids.contains(&57) && c.auto_loot_item_ids.contains(&5575));
    assert_eq!(c.enchant_black_list, [10, 20, 30], "`Arrays.sort`");
    // The boolean value is not trimmed: a trailing space reads as false.
    assert!(!c.fake_death_untarget);
    assert!(c.fake_death_damage_stand);
    assert_eq!(
        (c.alt_game_cancel_cast, c.alt_game_cancel_bow),
        (false, true)
    );
    assert_eq!(c.over_enchant_punishment, IllegalActionPunishment::Kick);
    assert!(c.skill_duration_list.is_empty(), "the flag is off");
    // The store interval is at least one minute.
    assert_eq!(c.character_data_store_interval_ticks, 600);
    assert!(c.vampiric_attack_affects_pvp);
}

/// A negative `MaxSp` means unlimited, not zero.
#[test]
fn a_negative_max_sp_means_unlimited_not_zero() {
    let default = CharacterConfig::default();
    assert_eq!(default.sp_ceiling(), 50_000_000_000);
    for (max_sp, ceiling, why) in [
        (-1, i64::MAX, "negative MaxSp lifts the ceiling"),
        (0, 0, "…but zero really is zero"),
    ] {
        let c = CharacterConfig {
            max_sp,
            ..Default::default()
        };
        assert_eq!(c.sp_ceiling(), ceiling, "{why}");
    }
}

#[test]
fn the_debuff_land_rate_clamp_follows_the_config_keys() {
    use data::model::formulas::land_rate::{LandRateBounds, calc_effect_land_rate};
    let rate = |b: LandRateBounds, target_level: i32| {
        calc_effect_land_rate(35, 80, 30, target_level, 1.0, 1.0, 1.0, 0.0, 1.0, b)
    };
    let shipped = LandRateBounds::default();
    assert_eq!(rate(shipped, 5), 90.0, "the dist ceiling");
    assert_eq!(rate(shipped, 80), 10.0, "the dist floor");

    let widened = LandRateBounds {
        min: 0.0,
        max: 100.0,
    };
    assert_eq!(rate(widened, 5), 100.0, "a raised ceiling is honoured");
    assert_eq!(rate(widened, 80), 0.0, "a lowered floor is honoured");

    let mut cfg = CharacterConfig::default();
    cfg.min_abnormal_state_success_rate = 25.0;
    cfg.max_abnormal_state_success_rate = 75.0;
    let from_cfg = LandRateBounds::of(&cfg);
    assert_eq!((from_cfg.min, from_cfg.max), (25.0, 75.0));
    assert_eq!(rate(from_cfg, 5), 75.0);
}

#[test]
fn player_max_hp_is_capped_by_the_config_key() {
    const DRAGON_WEAPON: i32 = 36500;
    let mut data = dist::game_data_owned();
    let t = data
        .player_templates
        .get(0)
        .expect("a human fighter template")
        .clone();
    let mods = model::components::stats::StatModifiers::default();

    data.combat_caps.max_hp = 10_000_000.0;
    let uncapped = model::max_vitals::calc_max_hp(
        &data,
        &t,
        &data::model::components::stats::BaseStats::from_template(&t),
        80,
        None,
        &mods,
    );
    assert!(uncapped > 0.0);

    data.combat_caps.max_hp = uncapped / 2.0;
    let capped = model::max_vitals::calc_max_hp(
        &data,
        &t,
        &data::model::components::stats::BaseStats::from_template(&t),
        80,
        None,
        &mods,
    );
    assert_eq!(
        capped,
        uncapped / 2.0,
        "MaxHP is the ceiling MaxHpFinalizer clamps to"
    );

    assert!(data.item_data.get(DRAGON_WEAPON).unwrap().is_dragon_weapon);
    let mut inventory = model::inventory::Inventory::default();
    inventory.add_item(&data.item_data, 0x5000_0001, DRAGON_WEAPON, 1);
    inventory.equip_item(
        &data.item_data,
        0x5000_0001,
        model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    let lifted = model::max_vitals::calc_max_hp(
        &data,
        &t,
        &data::model::components::stats::BaseStats::from_template(&t),
        80,
        Some(&inventory),
        &mods,
    );
    assert!(lifted > capped, "{lifted} is past the cap of {capped}");
}

#[test]
fn the_summon_speed_cap_is_separate_from_the_players() {
    use super::servitor_tests::{PANTHER, servitor_world};
    use crate::game_loop::servitor::summon_servitor;

    let run_speed = |boost: f64| {
        let (mut world, _db_rx, _link_rx) = servitor_world();
        let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        world.data.combat_caps.max_run_speed = 50.0;
        world.data.combat_caps.max_run_speed_summon = 130.0;
        world.data.combat_caps.run_spd_boost = boost;
        let summon = summon_servitor(&mut world, 3001, PANTHER, 1, 1200, 0, 0).expect("summoned");
        world.comp::<Speeds>(summon).run_spd
    };
    let plain = run_speed(0.0);
    assert!(
        plain > 50.0 && plain < 130.0,
        "{plain} is over the player's cap and under its own"
    );
    assert_eq!(run_speed(1000.0), 130.0, "MaxRunSpeedSummon holds it");
}

/// A teleport with offset uses `MaxOffsetOnTeleport` whatever
/// `OffsetOnTeleportEnabled` says; the flag only adds scatter to offset-0
/// calls.
#[test]
fn the_teleport_offset_is_the_radius_whatever_the_flag() {
    let mut c = CharacterConfig::default();
    assert_eq!(c.teleport_offset(), 50);
    c.offset_on_teleport_enabled = false;
    assert_eq!(c.teleport_offset(), 50, "the flag does not gate the radius");
    c.max_offset_on_teleport = -5;
    assert_eq!(c.teleport_offset(), 0, "a negative radius is not a radius");
}

/// 0 seconds never arms spawn protection; while it holds, aggressive monsters
/// do not notice the player.
#[test]
fn spawn_protection_hides_a_new_arrival_until_they_act() {
    use crate::game_loop::combat::spawn_protection;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 61;
    add_test_npc(&mut world, npc_oid, 40061, "Monster", 20, 60, 0, 0);
    let check = |world: &World, protected: bool, case: &str| {
        let armed = spawn_protection::is_protected(world, 3001);
        assert_eq!(armed, protected, "{case}");
        let noticed = ai::perception::notices_target(world, npc_oid, 3001);
        assert_eq!(noticed, !protected, "{case}: the monster");
    };
    check(&world, false, "not armed yet");

    world.cfg.character.player_spawn_protection = 0;
    spawn_protection::arm(&mut world, 3001);
    check(&world, false, "a zero key");

    world.cfg.character.player_spawn_protection = 3;
    spawn_protection::arm(&mut world, 3001);
    check(&world, true, "armed");
    spawn_protection::on_action_request(&mut world, 1, 3001);
    check(&world, false, "after an action");

    spawn_protection::arm(&mut world, 3001);
    let window = 3 * crate::game_loop::time::TICKS_PER_SECOND;
    world.tick += window - 1;
    check(&world, true, "just before the end");
    world.tick += 1;
    check(&world, false, "the window has run out");
}

#[test]
fn teleport_protection_is_invulnerability_until_the_first_action() {
    use crate::game_loop::combat::{damage_message, death as restart, spawn_protection};
    use crate::game_loop::skills::abnormal::is_hp_blocked;
    for (seconds, protected) in [(0, false), (5, true)] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        world.cfg.character.player_teleport_protection = seconds;

        restart::teleport_player(&mut world, 3001, 100, 100, 0);
        restart::handle_appearing(&mut world, 1);
        let state = |world: &World| {
            [
                spawn_protection::is_teleport_protected(world, 3001),
                damage_message::is_invul(world, 3001),
                is_hp_blocked(world, 3001),
            ]
        };
        assert_eq!(state(&world), [protected; 3], "{seconds} s, landed");

        spawn_protection::on_action_request(&mut world, 1, 3001);
        assert_eq!(state(&world), [false; 3], "{seconds} s, after an action");
    }
}

#[test]
fn an_enchant_request_for_a_blacklisted_item_is_refused() {
    use data::model::components::commerce::EnchantRequest;
    const SCROLL: i32 = 955;
    const SWORD: i32 = 69;
    const SCROLL_OID: i32 = 9_000_001;
    const SWORD_OID: i32 = 9_000_002;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant = data::EnchantData::load_from(data::DIST_GAME).into();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    give_item(&mut world, 3001, SCROLL_OID, SCROLL, 1);
    give_item(&mut world, 3001, SWORD_OID, SWORD, 1);

    // The window must be old enough for the auto-enchant guard.
    let press_enchant = |world: &mut World| {
        let stamped_tick = Some(world.tick);
        world.objects.add_components(
            &3001,
            EnchantRequest {
                scroll_oid: SCROLL_OID,
                item_oid: SWORD_OID,
                support_oid: 0,
                processing: false,
                stamped_tick,
            },
        );
        world.tick += 20;
        let mut w = PacketWriter::new();
        w.write_u8(cop::REQUEST_ENCHANT_ITEM);
        w.write_i32(SWORD_OID);
        w.write_i32(0);
        on_packet(world, 1, &w.into_bytes());
    };

    world.cfg.character.enchant_black_list = vec![SWORD];
    drain(&mut rx);
    press_enchant(&mut world);
    assert!(has_system_message(
        &drain(&mut rx),
        server_packets::sm_ids::INAPPROPRIATE_ENCHANT_CONDITIONS
    ));
    assert_eq!(enchant_level(&world, 3001, SWORD_OID), Some(0));
    assert_eq!(count_of_item(&world, 3001, SCROLL), 1, "no scroll spent");
    assert!(!world.objects.has_component::<EnchantRequest>(&3001));

    world.cfg.character.enchant_black_list = vec![SWORD + 1];
    world.force_roll(0);
    press_enchant(&mut world);
    assert_eq!(enchant_level(&world, 3001, SWORD_OID), Some(1));
    assert_eq!(count_of_item(&world, 3001, SCROLL), 0);
}

/// Each enchant ceiling is the highest range that can succeed, plus 1; with no
/// accessory group accessories take the armor ceiling.
#[test]
fn the_enchant_ceilings_derive_as_salvation_does() {
    use data::item_data::{TYPE2_ACCESSORY, TYPE2_SHIELD_ARMOR, TYPE2_WEAPON};
    let ceilings = |groups: &str| {
        let xml = format!("<list>{groups}</list>");
        let e = data::dist::with_datapack_files(
            &[(data::enchant_data::GROUPS_FILE, xml.as_str())],
            data::EnchantData::load_from,
        );
        [TYPE2_WEAPON, TYPE2_SHIELD_ARMOR, TYPE2_ACCESSORY]
            .map(|type2| e.max_enchant_for_type2(type2).unwrap())
    };
    let gear = r#"
        <enchantRateGroup name="FIGHTER_WEAPON_GROUP">
            <current enchant="0-3" chance="100" />
            <current enchant="4-20" chance="40" />
            <current enchant="21-50" chance="0" />
        </enchantRateGroup>
        <enchantRateGroup name="ARMOR_GROUP">
            <current enchant="0-12" chance="60" />
        </enchantRateGroup>"#;
    assert_eq!(ceilings(gear), [21, 13, 13], "no accessory group: armour's");

    let rings = r#"
        <enchantRateGroup name="RING_GROUP">
            <current enchant="0-7" chance="60" />
        </enchantRateGroup>"#;
    assert_eq!(ceilings(&format!("{gear}{rings}")), [21, 13, 8]);
}

#[test]
fn each_clan_delay_reads_its_own_day_key() {
    use crate::game_loop::clans::alliance::ally_penalty_ms;
    use crate::game_loop::clans::{
        clan_create_cooldown_ms, clan_dissolve_delay_ms, clan_join_penalty_ms,
    };
    use data::model::clan::{
        ALLY_PENALTY_TYPE_CLAN_DISMISSED, ALLY_PENALTY_TYPE_CLAN_LEAVED,
        ALLY_PENALTY_TYPE_DISMISS_CLAN, ALLY_PENALTY_TYPE_DISSOLVE_ALLY,
    };
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let cfg = &mut world.cfg.character;
    cfg.alt_ally_join_days_when_leaved = 2;
    cfg.alt_ally_join_days_when_dismissed = 3;
    cfg.alt_accept_clan_days_when_dismissed = 4;
    cfg.alt_create_ally_days_when_dissolved = 5;
    cfg.alt_clan_dissolve_days = 6;
    cfg.alt_clan_join_days = 8;
    cfg.alt_clan_create_days = 9;

    let ally = |penalty| ally_penalty_ms(&world, penalty);
    for (key, delay, days) in [
        (
            "DaysBeforeJoinAllyWhenLeaved",
            ally(ALLY_PENALTY_TYPE_CLAN_LEAVED),
            2,
        ),
        (
            "DaysBeforeJoinAllyWhenDismissed",
            ally(ALLY_PENALTY_TYPE_CLAN_DISMISSED),
            3,
        ),
        (
            "DaysBeforeAcceptNewClanWhenDismissed",
            ally(ALLY_PENALTY_TYPE_DISMISS_CLAN),
            4,
        ),
        (
            "DaysBeforeCreateNewAllyWhenDissolved",
            ally(ALLY_PENALTY_TYPE_DISSOLVE_ALLY),
            5,
        ),
        (
            "DaysToPassToDissolveAClan",
            clan_dissolve_delay_ms(&world),
            6,
        ),
        ("DaysBeforeJoinAClan", clan_join_penalty_ms(&world), 8),
        ("DaysBeforeCreateAClan", clan_create_cooldown_ms(&world), 9),
    ] {
        assert_eq!(
            delay,
            days * crate::game_loop::time::MILLIS_PER_DAY,
            "{key}"
        );
    }
}

/// The sweep destroys the offending instance, not every item of that id: a
/// plain duplicate must survive.
#[test]
fn the_over_enchant_sweep_destroys_only_the_offending_instance() {
    use data::model::inventory::Inventory;
    const SWORD: i32 = 2;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    let ceiling = 29;
    world.data.enchant.max_weapon_enchant = ceiling;

    {
        let World { data, objects, .. } = &mut world;
        let inv = objects
            .get_component_mut::<Inventory>(&3001)
            .expect("inventory");
        inv.add_item(&data.item_data, 9_000_001, SWORD, 1);
        inv.add_item(&data.item_data, 9_000_002, SWORD, 1);
    }
    world
        .objects
        .get_component_mut::<Inventory>(&3001)
        .expect("inventory")
        .set_item_enchant(9_000_001, ceiling + 1);

    crate::game_loop::items::enchant::over_enchant_sweep(&mut world, 3001);

    let inv = world.bag(3001);
    assert!(
        inv.by_object_id(9_000_001).is_none(),
        "the over-enchanted sword is destroyed"
    );
    assert!(
        inv.by_object_id(9_000_002).is_some(),
        "its plain duplicate — same item id — must survive"
    );
}

fn over_enchanted_owner(access_level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    const SWORD: i32 = 2;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_player_access(&mut world, 1, 3001, access_level);
    world.cfg.character.over_enchant_protection = true;
    world.data.enchant.max_weapon_enchant = 30;
    for (sword, enchant) in [(9_000_001, 31), (9_000_002, 30)] {
        give_item(&mut world, 3001, sword, SWORD, 1);
        world.bag_mut(3001).set_item_enchant(sword, enchant);
    }
    drain(&mut rx);
    (world, rx)
}

#[test]
fn using_an_over_enchanted_item_destroys_it_and_warns() {
    use data::model::punishment::IllegalActionPunishment;

    let (mut world, mut rx) = over_enchanted_owner(0);
    world.cfg.character.over_enchant_punishment = IllegalActionPunishment::Broadcast;
    on_packet(&mut world, 1, &use_item_packet(9_000_001));
    let inv = world.bag(3001);
    assert!(inv.by_object_id(9_000_001).is_none(), "+31 is past 30");
    let pkts = drain(&mut rx);
    assert!(
        pkts.iter()
            .filter_map(|p| system_message_text(p))
            .any(|t| t.contains("You have over-enchanted items!")),
        "the warning"
    );
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_SHOW_SCREEN_MESSAGE))
    );

    on_packet(&mut world, 1, &use_item_packet(9_000_002));
    let inv = world.bag(3001);
    assert!(inv.by_object_id(9_000_002).is_some(), "+30 is not past 30");
}

#[test]
fn a_gm_may_use_an_over_enchanted_item() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, mut rx) = over_enchanted_owner(100);
    on_packet(&mut world, 1, &use_item_packet(9_000_001));
    let inv = world.bag(3001);
    assert!(inv.by_object_id(9_000_001).is_some(), "the +31 sword stays");
    assert!(
        !texts(&drain(&mut rx))
            .iter()
            .any(|t| t.contains("over-enchanted")),
        "no warning"
    );
    assert!(
        !world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::IllegalActionPunish { .. })),
        "no punishment"
    );
}

#[test]
fn an_over_enchanted_item_brings_the_configured_punishment() {
    use data::model::punishment::IllegalActionPunishment;

    let jailed = |world: &World| world.player(3001).jailed;

    let (mut world, _rx) = over_enchanted_owner(0);
    world.cfg.general.default_punish = IllegalActionPunishment::Kick;
    world.cfg.general.default_punish_param = 60;
    world.cfg.character.over_enchant_punishment = IllegalActionPunishment::Jail;
    on_packet(&mut world, 1, &use_item_packet(9_000_001));
    assert!(!jailed(&world), "five seconds later, not at once");
    advance_ticks(&mut world, 51);
    assert!(jailed(&world));

    let (mut world, mut rx) = over_enchanted_owner(0);
    world.cfg.character.over_enchant_punishment = IllegalActionPunishment::None;
    on_packet(&mut world, 1, &use_item_packet(9_000_001));
    let inv = world.bag(3001);
    assert!(
        inv.by_object_id(9_000_001).is_none(),
        "destroyed all the same"
    );
    advance_ticks(&mut world, 51);
    assert!(!jailed(&world));
    assert!(
        !texts(&drain(&mut rx))
            .iter()
            .any(|t| t.contains("over-enchanted")),
        "no warning without a punishment"
    );
}

#[test]
fn a_cast_is_only_interruptible_while_the_cast_branch_is_on() {
    use data::model::formulas::progression::calc_atk_break;
    assert!(
        calc_atk_break(100.0, 1.0, 0, 0.0, 1.0, true),
        "with the branch on, a low roll interrupts"
    );
    assert!(
        !calc_atk_break(100.0, 1.0, 0, 0.0, 1.0, false),
        "with it off, `init <= 0` refuses outright — even on a roll of 0"
    );
}

#[test]
fn the_effect_tick_ratio_drives_both_cadence_and_amount() {
    use crate::game_loop::skills::effects::{dot_interval_ticks, dot_tick_damage};
    // Power 11, 5 ticks: one hit every 5 * 666 ms for about 36.6.
    assert_eq!(
        dot_interval_ticks(5, 666),
        33,
        "3330 ms in 100 ms game ticks"
    );
    assert!((dot_tick_damage(11.0, 5, 666) - 36.63).abs() < 0.01);
    assert_eq!(dot_interval_ticks(5, 333), 16);
    assert!((dot_tick_damage(11.0, 5, 333) - 18.315).abs() < 0.01);
    assert_eq!(dot_interval_ticks(0, 666), 0, "no ticks, no schedule");
    assert_eq!(dot_interval_ticks(5, 0), 0, "a zero ratio suppresses it");
}

/// Completing an armor set stamps a reuse on its actives, so re-equipping
/// cannot refire them; the skill's own reuse wins and 0 means none.
#[test]
fn armour_set_actives_are_granted_on_cooldown() {
    use data::model::components::skills::Reuses;
    const OWN_REUSE: i32 = 9_401;
    const NO_REUSE: i32 = 9_402;

    for (config_ms, own, fallback) in [(60_000, Some(5_000), Some(60_000)), (0, None, None)] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        for (id, reuse) in [(OWN_REUSE, 5_000), (NO_REUSE, 0)] {
            world.data.skill_data.insert_for_test(Skill {
                id,
                level: 1,
                reuse_delay: reuse,
                ..Default::default()
            });
        }
        let key = &mut world.cfg.character.armor_set_equip_active_skill_reuse_ms;
        if config_ms == 0 {
            *key = 0;
        }
        assert_eq!(*key, config_ms, "shipped, or off");

        crate::game_loop::items::armor_sets::stamp_equip_reuse_for_test(
            &mut world,
            3001,
            &[(OWN_REUSE, 1), (NO_REUSE, 1)],
        );

        let total = |skill: i32| {
            let reuses = world.objects.get_component::<Reuses>(&3001)?;
            reuses.0.get(&skill).map(|r| r.total_ms)
        };
        assert_eq!(total(OWN_REUSE), own, "key {config_ms}: its own");
        assert_eq!(total(NO_REUSE), fallback, "key {config_ms}: the key's");
    }
}

#[test]
fn what_is_auto_looted_follows_the_flags() {
    use crate::game_loop::combat::death::auto_loots_for_test as auto_loots;
    const HERB: i32 = 8_600;
    const PLAIN: i32 = 8_601;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    for (id, herb) in [(HERB, true), (PLAIN, false)] {
        let mut t = data::item_data::template::ItemTemplate::default();
        t.item_id = id;
        t.ex_immediate_effect = herb;
        world.data.item_data.insert_for_test(t);
    }
    world.cfg.character.auto_loot_raids = false;

    // (AutoLoot, AutoLootHerbs, a listed id) -> (plain, herb)
    for (auto_loot, herbs, listed, expected) in [
        (true, false, None, (true, false)),
        (true, true, None, (true, true)),
        (false, true, None, (false, true)),
        (false, false, None, (false, false)),
        (false, false, Some(HERB), (false, true)),
    ] {
        let cfg = &mut world.cfg.character;
        cfg.auto_loot = auto_loot;
        cfg.auto_loot_herbs = herbs;
        cfg.auto_loot_item_ids = listed.into_iter().collect();
        let looted = (
            auto_loots(&world, PLAIN, false),
            auto_loots(&world, HERB, false),
        );
        let case = format!("loot {auto_loot}, herbs {herbs}, listed {listed:?}");
        assert_eq!(looted, expected, "{case}");
        // With `AutoLootRaids` off a raid's plain item drops, while its herb
        // follows the same keys as any other.
        let from_raid = (
            auto_loots(&world, PLAIN, true),
            auto_loots(&world, HERB, true),
        );
        assert_eq!(from_raid, (false, expected.1), "{case}, a raid");
    }
}

/// `ForbiddenNames` refuses any name containing a listed word, in any case.
#[test]
fn character_create_refuses_a_forbidden_name() {
    use crate::game_loop::client::lobby::create::handle_character_create;
    use network::server_packets::opcodes;

    for (name, refused) in [
        ("annou", true),
        ("xxAnnouncexx", true),
        ("Legolas", false),
        ("anno", false),
    ] {
        let (mut world, mut db_rx, _link_rx) = combat_test_world();
        let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
        let s = lobby_session(9, out_tx, "acct", vec![]);
        world.clients.insert(9, ClientSession::InLobby(s));
        world.cfg.character.forbidden_names = vec!["annou".to_string()];

        handle_character_create(&mut world, 9, &character_create_body(name, 0));
        let fails: Vec<u8> = drain(&mut out_rx)
            .iter()
            .filter(|p| p[0] == opcodes::CHAR_CREATE_FAIL)
            .map(|p| p[1])
            .collect();
        assert_eq!(fails, if refused { vec![4] } else { vec![] }, "{name}");
        let created = drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::CreateCharacter { .. }));
        assert_eq!(created, !refused, "{name}");
    }
}

/// A subclass has a lower level ceiling; capping at `exp_for_level(N + 1) - 1`
/// stops it at level N.
#[test]
fn a_subclass_stops_at_its_own_ceiling_and_the_base_class_does_not() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let table_max = i32::from(world.data.experience.max_level);
    assert!(table_max >= 5, "the fixture table needs room for both caps");

    let sub_cap = table_max - 3;
    world.cfg.character.max_subclass_level = sub_cap;

    let level_after_flood = |world: &mut World, class_index: i32| {
        {
            let p = world.player_mut(3001);
            p.class_index = class_index;
            p.level = 1;
            p.exp = 0;
        }
        crate::game_loop::death::add_exp_and_sp(world, 3001, 1e18, 0.0, false);
        world.player(3001).level
    };

    assert_eq!(
        level_after_flood(&mut world, 1),
        sub_cap,
        "a subclass stops on MaxSubclassLevel — not one short of it"
    );
    assert_eq!(
        level_after_flood(&mut world, 0),
        table_max - 1,
        "the base class is unaffected and still reaches the table's own cap"
    );
}

/// Every fame write is clamped to `[0, MaxPersonalFamePoints]`, including the
/// DB restore; 0 disables fame.
#[test]
fn fame_is_clamped_to_max_personal_fame_points() {
    use crate::game_loop::siege::set_fame_clamped;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let fame = |w: &World| w.player(3001).fame;

    world.cfg.character.max_personal_fame_points = 0;
    set_fame_clamped(&mut world, 3001, |cur| cur + 125);
    assert_eq!(fame(&world), 0, "a 0 ceiling disables fame entirely");

    world.cfg.character.max_personal_fame_points = 200;
    set_fame_clamped(&mut world, 3001, |cur| cur + 125);
    assert_eq!(fame(&world), 125);
    set_fame_clamped(&mut world, 3001, |cur| cur + 125);
    assert_eq!(fame(&world), 200, "and stops on the ceiling, not past it");

    set_fame_clamped(&mut world, 3001, |_| -50);
    assert_eq!(fame(&world), 0, "never negative");
}

/// The experience table ends at level 21 (`MaximumPlayerLevel` + 1), so nobody
/// goes past 20.
fn capped_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    let table = (0..=21)
        .map(|level: i64| level.max(1) * 1000 - 1000)
        .collect();
    world.data.experience = data::ExperienceData::from_table(table, 21).into();
    (world, db, l)
}

/// Setting a level outright skips the exp cap, so it has to clamp one below the
/// table's end itself.
#[test]
fn a_character_stops_one_level_below_the_table() {
    let (mut world, _db, _l) = capped_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 1e18, 0.0, false);
    let p = world.player(3001);
    assert_eq!((p.level, p.exp), (20, 19_999), "by experience");

    for (asked, level) in [(-5, 1), (120, 20)] {
        crate::game_loop::death::set_level(&mut world, 3001, asked);
        assert_eq!(world.player(3001).level, level, "set to {asked}");
    }
}

#[test]
fn listed_ids_are_auto_looted_with_auto_loot_off() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.cfg.character.auto_loot = false;
    world.cfg.character.auto_loot_item_ids.insert(57);
    add_test_npc(&mut world, NPC_OID + 40, 40001, "Monster", 5, 30, 0, 0);
    add_hate(&mut world, NPC_OID + 40, 3001, 100.0, 100.0);
    world.force_rolls([0; 12]);
    game_loop::npc::death::npc_do_die(&mut world, NPC_OID + 40, 3001);
    assert_eq!(adena_of(&world, 3001), 5);
}
