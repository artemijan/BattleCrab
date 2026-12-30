//! `Player.ini`'s caps and clamps (row 14).
//!
//! Ten keys that were hardcoded to this dist's value — several inside a
//! comment quoting the key, which is exactly the shape the audit's "Effect in
//! game" column describes: an operator edits the ini and nothing happens.
//!
//! Every test here moves the config *away* from the shipped value, because a
//! test at the shipped value cannot tell a wired key from a constant.

use super::*;
use data::config::character::CharacterConfig;

/// The parse, against the shipped file.
#[test]
fn the_cap_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.max_run_speed_summon, 350.0, "MaxRunSpeedSummon");
    assert_eq!(c.max_hp, 150_000.0, "MaxHP");
    assert_eq!(c.max_sp, 50_000_000_000, "MaxSp");
    assert_eq!(c.min_abnormal_state_success_rate, 10.0);
    assert_eq!(c.max_abnormal_state_success_rate, 90.0);
    assert_eq!(c.warehouse_slots_dwarf, 120);
    assert_eq!(c.warehouse_slots_no_dwarf, 100);
    assert_eq!(c.max_num_of_clans_in_ally, 3);
    assert_eq!(c.clan_members_for_war, 15);
}

/// Java: `getLong("MaxSp", …) >= 0 ? value : Long.MAX_VALUE`. A negative value
/// is "unlimited", not "no SP" — reading it literally would freeze every
/// character's SP at zero.
#[test]
fn a_negative_max_sp_means_unlimited_not_zero() {
    let mut c = CharacterConfig::default();
    assert_eq!(c.sp_ceiling(), 50_000_000_000);
    c.max_sp = -1;
    assert_eq!(c.sp_ceiling(), i64::MAX, "negative MaxSp lifts the ceiling");
    c.max_sp = 0;
    assert_eq!(c.sp_ceiling(), 0, "…but zero really is zero");
}

/// `Formulas.calcEffectLandRate`'s `constrain(rate, minChance, maxChance)`.
/// The 10/90 pair is what stops any debuff on this dist being a certainty or
/// an impossibility.
#[test]
fn the_debuff_land_rate_clamp_follows_the_config_keys() {
    use data::model::formulas::land_rate::{LandRateBounds, calc_effect_land_rate};
    // A wildly favourable matchup clamps down to the ceiling, a hopeless one
    // up to the floor.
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

    // And the config feeds it.
    let mut cfg = CharacterConfig::default();
    cfg.min_abnormal_state_success_rate = 25.0;
    cfg.max_abnormal_state_success_rate = 75.0;
    let from_cfg = LandRateBounds::of(&cfg);
    assert_eq!((from_cfg.min, from_cfg.max), (25.0, 75.0));
    assert_eq!(rate(from_cfg, 5), 75.0);
}

/// `MaxHpFinalizer`'s HP_LIMIT arm: the finalized total is capped at `MaxHP`.
#[test]
fn player_max_hp_is_capped_by_the_config_key() {
    let mut data = dist::game_data_owned();
    let t = data
        .player_templates
        .get(0)
        .expect("a human fighter template")
        .clone();
    let mods = model::components::stats::StatModifiers::default();

    // Uncapped: raise the ceiling far above anything a level-80 can reach.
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

    // Now drop the ceiling under it and the total lands exactly on the cap.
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

    // An equipped dragon weapon lifts the ceiling (`shouldLiftLimit`).
    const DRAGON_WEAPON: i32 = 36500;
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

/// `SummonStat`'s ceiling is its own key, not the player's: with the player's
/// cap under the summon's, a summon passes the first and stops at the second.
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
        world
            .objects
            .get_component::<Speeds>(&summon)
            .expect("speeds")
            .run_spd
    };
    let plain = run_speed(0.0);
    assert!(
        plain > 50.0 && plain < 130.0,
        "{plain} is over the player's cap and under its own"
    );
    assert_eq!(run_speed(1000.0), 130.0, "MaxRunSpeedSummon holds it");
}

// ---------------------------------------------------------------------------
// Cluster 2 — the karma gates and the arrival/teleport protection window
// ---------------------------------------------------------------------------

/// The parse, against the shipped file. Four of these eight are inert *at*
/// these values, which is the point of pinning them: the reason each does
/// nothing is the value, not the port.
#[test]
fn the_protection_and_karma_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.player_spawn_protection, 600, "PlayerSpawnProtection");
    assert_eq!(c.player_teleport_protection, 0, "never arms here");
    assert!(c.offset_on_teleport_enabled);
    assert_eq!(c.max_offset_on_teleport, 50);
    assert!(!c.alt_karma_player_can_be_killed_in_peace_zone);
    assert!(c.alt_karma_player_can_teleport, "criminals teleport freely");
    assert!(c.alt_karma_player_can_trade, "criminals trade freely");
    assert!(!c.disconnect_after_death);
    assert_eq!(c.teleport_offset(), 50, "the radius");
}

/// Java's boolean `teleToLocation(…, true)` passes `MAX_OFFSET_ON_TELEPORT`
/// whatever `OffsetOnTeleportEnabled` says; the flag only adds the scatter
/// block to an offset-0 call (round 23).
#[test]
fn the_teleport_offset_is_the_radius_whatever_the_flag() {
    let mut c = CharacterConfig::default();
    assert_eq!(c.teleport_offset(), 50);
    c.offset_on_teleport_enabled = false;
    assert_eq!(c.teleport_offset(), 50, "the flag does not gate the radius");
    c.max_offset_on_teleport = -5;
    assert_eq!(c.teleport_offset(), 0, "a negative radius is not a radius");
}

/// Entering the world arms the window; the first deliberate action ends it.
/// While it holds, an aggressive monster does not notice the player at all
/// (`Attackable.getHating`'s `isSpawnProtected` arm).
#[test]
fn spawn_protection_hides_a_new_arrival_until_they_act() {
    use crate::game_loop::combat::spawn_protection;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 61;
    add_test_npc(&mut world, npc_oid, 40061, "Monster", 20, 60, 0, 0);

    // Not protected until armed — the monster notices normally.
    assert!(
        ai::perception::notices_target(&world, npc_oid, 3001),
        "an unprotected player is visible to a monster"
    );

    spawn_protection::arm(&mut world, 3001);
    assert!(spawn_protection::is_protected(&world, 3001));
    assert!(
        !ai::perception::notices_target(&world, npc_oid, 3001),
        "a spawn-protected player is ignored by aggressive monsters"
    );

    // `onActionRequest` ends it, and the monster sees them again.
    spawn_protection::on_action_request(&mut world, 1, 3001);
    assert!(!spawn_protection::is_protected(&world, 3001));
    assert!(ai::perception::notices_target(&world, npc_oid, 3001));
}

/// The window is a *ceiling*, not a duration: it also lapses on its own.
#[test]
fn spawn_protection_expires_on_its_own_clock() {
    use crate::game_loop::combat::spawn_protection;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    world.cfg.character.player_spawn_protection = 3;
    spawn_protection::arm(&mut world, 3001);
    assert!(spawn_protection::is_protected(&world, 3001));
    world.tick += 3 * crate::game_loop::time::TICKS_PER_SECOND;
    assert!(
        !spawn_protection::is_protected(&world, 3001),
        "the window closes after PlayerSpawnProtection seconds"
    );
}

/// `PlayerSpawnProtection = 0` disables the feature outright — Java guards the
/// arming with `if (Config.PLAYER_SPAWN_PROTECTION > 0)`.
#[test]
fn a_zero_spawn_protection_never_arms() {
    use crate::game_loop::combat::spawn_protection;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.cfg.character.player_spawn_protection = 0;
    spawn_protection::arm(&mut world, 3001);
    assert!(!spawn_protection::is_protected(&world, 3001));
}

/// `PlayerTeleportProtection`: a finished teleport makes the player
/// invulnerable (`Player.isInvul` → `isHpBlocked`), until the first
/// deliberate action.
#[test]
fn teleport_protection_is_invulnerability_until_the_first_action() {
    use crate::game_loop::combat::{damage_message, death as restart, spawn_protection};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.cfg.character.player_teleport_protection = 5;

    restart::teleport_player(&mut world, 3001, 100, 100, 0);
    restart::handle_appearing(&mut world, 1);
    assert!(spawn_protection::is_teleport_protected(&world, 3001));
    assert!(damage_message::is_invul(&world, 3001));
    assert!(crate::game_loop::skills::abnormal::is_hp_blocked(
        &world, 3001
    ));

    spawn_protection::on_action_request(&mut world, 1, 3001);
    assert!(!spawn_protection::is_teleport_protected(&world, 3001));
    assert!(!crate::game_loop::skills::abnormal::is_hp_blocked(
        &world, 3001
    ));
}

/// Shipped at 0: a teleport arms nothing.
#[test]
fn a_zero_teleport_protection_never_arms() {
    use crate::game_loop::combat::{death as restart, spawn_protection};
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    restart::teleport_player(&mut world, 3001, 100, 100, 0);
    restart::handle_appearing(&mut world, 1);
    assert!(!spawn_protection::is_teleport_protected(&world, 3001));
}

// ---------------------------------------------------------------------------
// Cluster 3 — what may be enchanted, and what may be augmented
// ---------------------------------------------------------------------------

/// The parse, against the shipped file. The two blacklists are real lists here,
/// not the empty default.
#[test]
fn the_enchant_and_augment_keys_parse_to_the_shipped_values() {
    use data::model::punishment::IllegalActionPunishment;
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert!(c.disable_over_enchanting);
    assert!(c.over_enchant_protection);
    assert_eq!(c.over_enchant_punishment, IllegalActionPunishment::Jail);
    assert!(!c.alt_allow_augment_pvp_items);
    assert!(!c.alt_allow_augment_trade);
    assert!(c.alt_allow_augment_destroy);
    assert!(
        c.enchant_black_list.len() >= 19,
        "EnchantBlackList ships a real list, got {}",
        c.enchant_black_list.len()
    );
    assert!(c.enchant_black_list.contains(&7816), "a listed id");
    assert!(
        c.augmentation_black_list.len() >= 60,
        "AugmentationBlackList ships a real list, got {}",
        c.augmentation_black_list.len()
    );
    assert!(c.augmentation_black_list.contains(&6656));
    // Java sorts both so it can `binarySearch`; the port relies on that too.
    assert!(c.enchant_black_list.windows(2).all(|w| w[0] < w[1]));
    assert!(c.augmentation_black_list.windows(2).all(|w| w[0] < w[1]));
}

/// `AltAllowAugmentPvPItems` is not merely inert — it is *unreachable*: the
/// gate is `item.isPvp() && !config`, and nothing on this dist can be a PvP
/// item. Asserted against the datapack rather than the port's template,
/// because the port does not parse the attribute at all — which is only
/// correct for as long as this holds.
#[test]
fn no_item_on_this_dist_is_pvp_flagged() {
    let dir = format!("{}data/stats/items", data::DIST_GAME);
    let mut scanned = 0usize;
    let mut flagged = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("the dist item directory") {
        let path = entry.expect("a readable entry").path();
        if path.extension().is_none_or(|e| e != "xml") {
            continue;
        }
        scanned += 1;
        let body = std::fs::read_to_string(&path).expect("a readable item file");
        if body.contains("is_pvp") {
            flagged.push(path);
        }
    }
    assert!(scanned > 0, "found no item XML to scan in {dir}");
    assert!(
        flagged.is_empty(),
        "AltAllowAugmentPvPItems is documented as unreachable, but these files \
         declare is_pvp: {flagged:?}"
    );
}

/// The blacklist is a veto *on top of* the template flag, not a substitute for
/// it (`binarySearch(...) < 0 && _enchantable`): the same sword, scroll and
/// roll are refused with the sword listed, and work with it off the list.
#[test]
fn an_enchant_request_for_a_blacklisted_item_is_refused() {
    use data::model::components::commerce::EnchantRequest;
    const SCROLL: i32 = 955; // Enchant Weapon (D-grade)
    const SWORD: i32 = 69; // Bastard Sword, a D weapon
    const SCROLL_OID: i32 = 9_000_001;
    const SWORD_OID: i32 = 9_000_002;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant = data::EnchantData::load_from(data::DIST_GAME).into();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    give_item(&mut world, 3001, SCROLL_OID, SCROLL, 1);
    give_item(&mut world, 3001, SWORD_OID, SWORD, 1);

    // The window with both items in, old enough for the auto-enchant guard,
    // and the button.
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
        w.write_i32(0); // no support item
        on_packet(world, 1, w.into_bytes());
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
    world.force_roll(0); // success
    press_enchant(&mut world);
    assert_eq!(enchant_level(&world, 3001, SWORD_OID), Some(1));
    assert_eq!(count_of_item(&world, 3001, SCROLL), 0);
}

/// Java infers the three ceilings from enchant-group names. This dist names
/// no accessory group, so Salvation's post-pass gives accessories the armour
/// ceiling; all three are then the highest range + 1.
#[test]
fn the_enchant_ceilings_derive_as_salvation_does() {
    use data::item_data::{TYPE2_ACCESSORY, TYPE2_SHIELD_ARMOR, TYPE2_WEAPON};
    let e = &dist::game_data().enchant;
    assert_eq!(e.max_weapon_enchant, 30, "WEAPON groups' 29, + 1");
    assert_eq!(e.max_armor_enchant, 30, "ARMOR groups' 29, + 1");
    assert_eq!(e.max_accessory_enchant, 30, "no accessory group: armour's");
    assert_eq!(e.max_enchant_for_type2(TYPE2_WEAPON), Some(30));
    assert_eq!(e.max_enchant_for_type2(TYPE2_SHIELD_ARMOR), Some(30));
    assert_eq!(e.max_enchant_for_type2(TYPE2_ACCESSORY), Some(30));
}

// ---------------------------------------------------------------------------
// Cluster 4 — clan and alliance timers
// ---------------------------------------------------------------------------

/// The parse, against the shipped file. `DaysBeforeCreateAClan` is the only
/// day-key that is not 1, and `AltClanMembersTimeForBonus` is a *duration*
/// string (`30mins`) rather than a number.
#[test]
fn the_clan_and_ally_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.alt_clan_join_days, 1, "DaysBeforeJoinAClan");
    assert_eq!(c.alt_clan_create_days, 10, "DaysBeforeCreateAClan");
    assert_eq!(c.alt_clan_dissolve_days, 7, "DaysToPassToDissolveAClan");
    assert_eq!(c.alt_ally_join_days_when_leaved, 1);
    assert_eq!(c.alt_ally_join_days_when_dismissed, 1);
    assert_eq!(c.alt_accept_clan_days_when_dismissed, 1);
    assert_eq!(c.alt_create_ally_days_when_dissolved, 1);
    assert!(
        !c.alt_members_can_withdraw_from_clan_wh,
        "leader-only withdrawal"
    );
    assert!(!c.alt_clan_leader_instant_activation);
    assert_eq!(
        c.alt_clan_members_time_for_bonus_ms,
        30 * 60 * 1000,
        "`30mins` parsed as a duration"
    );
    assert!(!c.alt_command_channel_friends);
    assert!(c.life_crystal_needed);
}

/// The port once hardcoded `CLAN_DISSOLVE_DELAY_MS`; the delay must follow
/// `DaysToPassToDissolveAClan` (7 on this dist).
#[test]
fn the_clan_dissolve_delay_follows_the_config() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let day = crate::game_loop::time::MILLIS_PER_DAY;
    assert_eq!(
        crate::game_loop::clans::clan_dissolve_delay_ms(&world),
        7 * day,
        "the shipped DaysToPassToDissolveAClan is 7"
    );
    world.cfg.character.alt_clan_dissolve_days = 3;
    assert_eq!(
        crate::game_loop::clans::clan_dissolve_delay_ms(&world),
        3 * day
    );
}

/// The other two clan day-keys, which were also constants.
#[test]
fn the_clan_join_and_create_penalties_follow_their_keys() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let day = crate::game_loop::time::MILLIS_PER_DAY;
    assert_eq!(crate::game_loop::clans::clan_join_penalty_ms(&world), day);
    assert_eq!(
        crate::game_loop::clans::clan_create_cooldown_ms(&world),
        10 * day,
        "DaysBeforeCreateAClan is the one that is not 1"
    );
    world.cfg.character.alt_clan_join_days = 4;
    world.cfg.character.alt_clan_create_days = 2;
    assert_eq!(
        crate::game_loop::clans::clan_join_penalty_ms(&world),
        4 * day
    );
    assert_eq!(
        crate::game_loop::clans::clan_create_cooldown_ms(&world),
        2 * day
    );
}

/// The four alliance penalties are four *different* keys, distinguished by the
/// `ally_penalty_type` Java stamps alongside each. They all ship as 1 day,
/// which is exactly why one shared constant went unnoticed — so the test moves
/// each key independently.
#[test]
fn each_ally_penalty_type_reads_its_own_key() {
    use crate::game_loop::clans::alliance::ally_penalty_ms;
    use data::model::clan::{
        ALLY_PENALTY_TYPE_CLAN_DISMISSED, ALLY_PENALTY_TYPE_CLAN_LEAVED,
        ALLY_PENALTY_TYPE_DISMISS_CLAN, ALLY_PENALTY_TYPE_DISSOLVE_ALLY,
    };
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let day = crate::game_loop::time::MILLIS_PER_DAY;

    // Shipped: all four are one day.
    for t in [
        ALLY_PENALTY_TYPE_CLAN_LEAVED,
        ALLY_PENALTY_TYPE_CLAN_DISMISSED,
        ALLY_PENALTY_TYPE_DISMISS_CLAN,
        ALLY_PENALTY_TYPE_DISSOLVE_ALLY,
    ] {
        assert_eq!(ally_penalty_ms(&world, t), day, "penalty type {t}");
    }

    // Move each key to a distinct value and check the fan-out is one-to-one.
    world.cfg.character.alt_ally_join_days_when_leaved = 2;
    world.cfg.character.alt_ally_join_days_when_dismissed = 3;
    world.cfg.character.alt_accept_clan_days_when_dismissed = 4;
    world.cfg.character.alt_create_ally_days_when_dissolved = 5;
    assert_eq!(
        ally_penalty_ms(&world, ALLY_PENALTY_TYPE_CLAN_LEAVED),
        2 * day,
        "DaysBeforeJoinAllyWhenLeaved"
    );
    assert_eq!(
        ally_penalty_ms(&world, ALLY_PENALTY_TYPE_CLAN_DISMISSED),
        3 * day,
        "DaysBeforeJoinAllyWhenDismissed"
    );
    assert_eq!(
        ally_penalty_ms(&world, ALLY_PENALTY_TYPE_DISMISS_CLAN),
        4 * day,
        "DaysBeforeAcceptNewClanWhenDismissed"
    );
    assert_eq!(
        ally_penalty_ms(&world, ALLY_PENALTY_TYPE_DISSOLVE_ALLY),
        5 * day,
        "DaysBeforeCreateNewAllyWhenDissolved"
    );
}

/// The over-enchant sweep destroys the offending **instance**, not every item
/// sharing its id. A first cut of this used `destroy_item_by_id`, which would
/// have taken the player's plain duplicate along with the `+99` one — Java
/// passes the `Item` for exactly this reason.
#[test]
fn the_over_enchant_sweep_destroys_only_the_offending_instance() {
    use data::model::inventory::Inventory;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // A real equipable weapon (type2 = WEAPON). `combat_test_world` carries no
    // enchant groups, so set the ceiling directly — the *derivation* from
    // `EnchantItemGroups.xml` is pinned by
    // `the_enchant_ceilings_derive_as_salvation_does`.
    const SWORD: i32 = 2; // Long Sword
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
    // Push exactly one of the two past the ceiling.
    world
        .objects
        .get_component_mut::<Inventory>(&3001)
        .expect("inventory")
        .set_item_enchant(9_000_001, ceiling + 1);

    crate::game_loop::items::enchant::over_enchant_sweep(&mut world, 3001);

    let inv = world
        .objects
        .get_component::<Inventory>(&3001)
        .expect("inventory");
    assert!(
        inv.by_object_id(9_000_001).is_none(),
        "the over-enchanted sword is destroyed"
    );
    assert!(
        inv.by_object_id(9_000_002).is_some(),
        "its plain duplicate — same item id — must survive"
    );
}

/// A player of `access_level` (3001, client 1) with two Long Swords under a
/// weapon ceiling of 30: 9_000_001 is +31, 9_000_002 is +30.
fn over_enchanted_owner(access_level: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    const SWORD: i32 = 2;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_player_access(&mut world, 1, 3001, access_level);
    world.cfg.character.over_enchant_protection = true;
    world.data.enchant.max_weapon_enchant = 30;
    for (sword, enchant) in [(9_000_001, 31), (9_000_002, 30)] {
        give_item(&mut world, 3001, sword, SWORD, 1);
        world
            .objects
            .get_component_mut::<Inventory>(&3001)
            .unwrap()
            .set_item_enchant(sword, enchant);
    }
    drain(&mut rx);
    (world, rx)
}

/// Salvation `UseItem`: clicking an over-enchanted item destroys it and warns
/// (two chat lines and a banner). An item at the ceiling is left alone.
#[test]
fn using_an_over_enchanted_item_destroys_it_and_warns() {
    use data::model::punishment::IllegalActionPunishment;

    let (mut world, mut rx) = over_enchanted_owner(0);
    world.cfg.character.over_enchant_punishment = IllegalActionPunishment::Broadcast;
    on_packet(&mut world, 1, use_item_packet(9_000_001));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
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

    // At the ceiling the item is left alone.
    on_packet(&mut world, 1, use_item_packet(9_000_002));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert!(inv.by_object_id(9_000_002).is_some(), "+30 is not past 30");
}

/// `!player.isGM()`: a GM uses an over-enchanted item like any other.
#[test]
fn a_gm_may_use_an_over_enchanted_item() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, mut rx) = over_enchanted_owner(100);
    on_packet(&mut world, 1, use_item_packet(9_000_001));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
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

/// `OverEnchantPunishment` is the punishment, not `DefaultPunish`; at `NONE`
/// the item still goes, with no warning.
#[test]
fn an_over_enchanted_item_brings_the_configured_punishment() {
    use data::model::punishment::IllegalActionPunishment;

    let jailed = |world: &World| world.objects.get_component::<Player>(&3001).unwrap().jailed;

    let (mut world, _rx) = over_enchanted_owner(0);
    world.cfg.general.default_punish = IllegalActionPunishment::Kick;
    world.cfg.general.default_punish_param = 60;
    world.cfg.character.over_enchant_punishment = IllegalActionPunishment::Jail;
    on_packet(&mut world, 1, use_item_packet(9_000_001));
    assert!(!jailed(&world), "five seconds later, not at once");
    advance_ticks(&mut world, 51);
    assert!(jailed(&world));

    let (mut world, mut rx) = over_enchanted_owner(0);
    world.cfg.character.over_enchant_punishment = IllegalActionPunishment::None;
    on_packet(&mut world, 1, use_item_packet(9_000_001));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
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

// ---------------------------------------------------------------------------
// Cluster 5 — interruption and fake death
// ---------------------------------------------------------------------------

/// The parse. `AltGameCancelByHit` is a *string* key Java reads twice, once
/// per branch, so the two booleans are the interesting part.
#[test]
fn the_interruption_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert!(c.alt_game_cancel_cast, "`cast` enables the cast branch");
    assert!(!c.alt_game_cancel_bow, "…and leaves the bow branch off");
    assert!(!c.alt_game_stun_break, "BreakStun");
    assert!(!c.fake_death_damage_stand);
    // Shipped as `FakeDeathUntarget = True ` (trailing space), which
    // `Boolean.parseBoolean` reads as false.
    assert!(!c.fake_death_untarget);
    assert_eq!(c.player_fake_death_up_protection, 0, "never arms");
    assert_eq!(c.effect_tick_ratio_ms, 666);
    assert_eq!(c.triggered_buffs_max_amount, 12);
}

/// `Formulas.calcAtkBreak` starts at `init = 0` and returns `false` when it
/// stays there. The port hardcoded the 15, so a cast was interruptible however
/// the key was set.
#[test]
fn a_cast_is_only_interruptible_while_the_cast_branch_is_on() {
    use data::model::formulas::progression::calc_atk_break;
    // A roll of 0 breaks whenever the branch applies at all.
    assert!(
        calc_atk_break(100.0, 1.0, 0, 0.0, 1.0, true),
        "with the branch on, a low roll interrupts"
    );
    assert!(
        !calc_atk_break(100.0, 1.0, 0, 0.0, 1.0, false),
        "with it off, `init <= 0` refuses outright — even on a roll of 0"
    );
}

/// `EffectTickRatio` sets both the DoT cadence and the per-tick amount, so
/// halving it halves the interval and the damage together.
#[test]
fn the_effect_tick_ratio_drives_both_cadence_and_amount() {
    use crate::game_loop::skills::effects::{dot_interval_ticks, dot_tick_damage};
    // Curse Poison lvl 1: power 11, ticks 5 → every 5 × 666 ms for ~36.6.
    assert_eq!(
        dot_interval_ticks(5, 666),
        33,
        "3330 ms in 100 ms game ticks"
    );
    assert!((dot_tick_damage(11.0, 5, 666) - 36.63).abs() < 0.01);
    // Halved ratio → halved both.
    assert_eq!(dot_interval_ticks(5, 333), 16);
    assert!((dot_tick_damage(11.0, 5, 333) - 18.315).abs() < 0.01);
    // Guards.
    assert_eq!(dot_interval_ticks(0, 666), 0, "no ticks, no schedule");
    assert_eq!(dot_interval_ticks(5, 0), 0, "a zero ratio suppresses it");
}

// ---------------------------------------------------------------------------
// Cluster 6 — cooldowns and what survives a session
// ---------------------------------------------------------------------------

/// The parse. `SkillReuseList` is a list key and ships **empty**, which is half
/// of why the reuse-override pair is inert.
#[test]
fn the_cooldown_and_persistence_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.armor_set_equip_active_skill_reuse_ms, 60_000);
    assert_eq!(c.item_equip_active_skill_reuse_ms, 300_000);
    assert!(c.store_ui_settings);
    assert!(!c.enable_modify_skill_reuse, "the override map is off…");
    assert!(c.skill_reuse_list.is_empty(), "…and empty besides");
    assert!(!c.subclass_store_skill_cooltime);
    assert!(c.summon_store_skill_cooltime);
    assert!(
        !c.store_recipe_shop_list,
        "manufacture stores are transient"
    );
}

/// Completing an armour set grants its active skills; Java stamps a reuse on
/// them straight away (`Inventory.ArmorSetListener`), so the set cannot be
/// re-equipped to refire them. The port granted the skills ready to use.
///
/// The skill's own reuse wins where it declares one — the config is only the
/// fallback — so the test pins both arms.
#[test]
fn armour_set_actives_are_granted_on_cooldown() {
    use data::model::components::skills::Reuses;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // Two granted actives: one with its own reuse, one without.
    const OWN_REUSE: i32 = 9_401;
    const NO_REUSE: i32 = 9_402;
    for (id, reuse) in [(OWN_REUSE, 5_000), (NO_REUSE, 0)] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            level: 1,
            reuse_delay: reuse,
            ..Default::default()
        });
    }

    crate::game_loop::items::armor_sets::stamp_equip_reuse_for_test(
        &mut world,
        3001,
        &[(OWN_REUSE, 1), (NO_REUSE, 1)],
    );

    let reuses = world
        .objects
        .get_component::<Reuses>(&3001)
        .expect("the stamp created the component");
    assert_eq!(
        reuses.0.get(&OWN_REUSE).map(|r| r.total_ms),
        Some(5_000),
        "a skill with its own reuse keeps it"
    );
    assert_eq!(
        reuses.0.get(&NO_REUSE).map(|r| r.total_ms),
        Some(60_000),
        "one without falls back to ArmorSetEquipActiveSkillReuse"
    );
}

/// `0` disables the stamp outright, which is Java's `> 0` guard.
#[test]
fn a_zero_armour_set_reuse_stamps_nothing() {
    use data::model::components::skills::Reuses;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.data.skill_data.insert_for_test(Skill {
        id: 9_403,
        level: 1,
        reuse_delay: 0,
        ..Default::default()
    });
    world.cfg.character.armor_set_equip_active_skill_reuse_ms = 0;
    crate::game_loop::items::armor_sets::stamp_equip_reuse_for_test(
        &mut world,
        3001,
        &[(9_403, 1)],
    );
    assert!(
        world
            .objects
            .get_component::<Reuses>(&3001)
            .is_none_or(|r| r.0.is_empty()),
        "the > 0 guard means no stamp at all"
    );
}

// ---------------------------------------------------------------------------
// Cluster 7 — character creation, and what a kill drops in your lap
// ---------------------------------------------------------------------------

#[test]
fn the_creation_and_loot_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.starting_level, 1, "Java's `> 1` guard never fires");
    assert_eq!(c.starting_sp, 0, "…nor its `> 0`");
    assert!(
        c.forbidden_names.contains(&"annou".to_string()),
        "the announcement lookalikes ship: {:?}",
        c.forbidden_names
    );
    assert!(!c.auto_loot_herbs, "herbs fall to the ground here");
    assert!(c.auto_loot_slot_limit);
    assert!(c.auto_loot_item_ids.contains(&57), "AutoLootItemIds = 57");
}

/// **The divergence.** Java's ordinary auto-loot arm carries
/// `!item.hasExImmediateEffect()`, so a herb is *excluded* from plain
/// `AutoLoot` and only `AutoLootHerbs` can pick one up. The port applied
/// `AutoLoot` to everything, so on this dist — `AutoLoot = True`,
/// `AutoLootHerbs = False` — herbs were vacuumed into the inventory instead of
/// dropping for the walk-over pickup that is the point of a herb.
#[test]
fn herbs_are_excluded_from_ordinary_auto_loot() {
    use crate::game_loop::combat::death::auto_loots_for_test as auto_loots;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    const HERB: i32 = 8_600;
    const PLAIN: i32 = 8_601;
    for (id, herb) in [(HERB, true), (PLAIN, false)] {
        let mut t = data::item_data::template::ItemTemplate::default();
        t.item_id = id;
        t.ex_immediate_effect = herb;
        world.data.item_data.insert_for_test(t);
    }

    // The shipped pair: auto-loot on, herbs off.
    world.cfg.character.auto_loot = true;
    world.cfg.character.auto_loot_herbs = false;
    assert!(
        auto_loots(&world, PLAIN, false),
        "an ordinary drop is looted"
    );
    assert!(
        !auto_loots(&world, HERB, false),
        "a herb is not — AutoLoot does not reach it"
    );

    // Only its own key can.
    world.cfg.character.auto_loot_herbs = true;
    assert!(auto_loots(&world, HERB, false), "AutoLootHerbs picks it up");

    // …and with ordinary auto-loot off, the herb key still governs herbs.
    world.cfg.character.auto_loot = false;
    assert!(auto_loots(&world, HERB, false));
    assert!(!auto_loots(&world, PLAIN, false));
}

/// `AutoLootItemIds` overrides every other flag, which is why Java tests it
/// first.
#[test]
fn the_auto_loot_id_list_overrides_every_other_flag() {
    use crate::game_loop::combat::death::auto_loots_for_test as auto_loots;
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    const HERB: i32 = 8_602;
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = HERB;
    t.ex_immediate_effect = true;
    world.data.item_data.insert_for_test(t);

    world.cfg.character.auto_loot = false;
    world.cfg.character.auto_loot_raids = false;
    world.cfg.character.auto_loot_herbs = false;
    assert!(!auto_loots(&world, HERB, false), "everything off");
    world.cfg.character.auto_loot_item_ids.insert(HERB);
    assert!(
        auto_loots(&world, HERB, true),
        "the id list wins even for a herb on a raid"
    );
}

/// `ForbiddenNames` rejects a name *containing* a listed substring, in any
/// case, not only one equal to it, with Java's `REASON_INCORRECT_NAME` (4).
/// Any other name goes on to the database.
#[test]
fn character_create_refuses_a_forbidden_name() {
    use crate::game_loop::client::lobby::create::handle_character_create;
    use network::server_packets::opcodes;

    for (name, refused) in [
        ("annou", true),
        ("xxAnnouncexx", true),
        ("Legolas", false),
        // The start of a listed word is not the word.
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

// ---------------------------------------------------------------------------
// Cluster 8 — subclasses, and what may be learned
// ---------------------------------------------------------------------------

#[test]
fn the_subclass_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.base_subclass_level, 40);
    assert_eq!(c.max_subclass_level, 80);
    assert_eq!(c.base_dualclass_level, 85);
    assert!(!c.auto_learn_fs_skills);
    assert!(!c.allow_transform_without_quest);
}

/// `SubClassHolder.MAX_LEVEL` — a subclass has its own ceiling,
/// `min(MaxSubclassLevel, table.maxLevel - 1)`, below the base class's. The
/// port had none, so a subclass levelled to the experience table's maximum.
///
/// The exp cap is what enforces it, and the idiom is off by one on purpose:
/// `exp_for_level(N) - 1` stops you at `N - 1`, so reaching level 80 means
/// capping at `exp_for_level(81) - 1`.
#[test]
fn a_subclass_stops_at_its_own_ceiling_and_the_base_class_does_not() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let table_max = world.data.experience.max_level as i32;
    assert!(table_max >= 5, "the fixture table needs room for both caps");

    // Cap the subclass two levels under the table so the two cases differ.
    let sub_cap = table_max - 3;
    world.cfg.character.max_subclass_level = sub_cap;

    let level_after_flood = |world: &mut World, class_index: i32| {
        {
            let p = world
                .objects
                .get_component_mut::<Player>(&3001)
                .expect("player");
            p.class_index = class_index;
            p.level = 1;
            p.exp = 0;
        }
        crate::game_loop::death::add_exp_and_sp(world, 3001, 1e18, 0.0, false);
        world
            .objects
            .get_component::<Player>(&3001)
            .expect("player")
            .level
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

// ---------------------------------------------------------------------------
// Cluster 9 — the last of Player.ini
// ---------------------------------------------------------------------------

#[test]
fn the_last_character_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(c.max_personal_fame_points, 100_000);
    assert_eq!(c.fortress_zone_fame_task_frequency, 300);
    assert_eq!(c.fortress_zone_fame_acquire_points, 31);
    assert_eq!(c.max_bonus_exp, 0.0, "Java's `> 0` guard never fires");
    assert_eq!(c.max_bonus_sp, 0.0);
    assert_eq!(c.player_movement_block_time_ms, 0, "seconds x 1000");
    assert!(!c.silence_mode_exclude);
}

/// `Player.setFame` clamps every write to `[0, MaxPersonalFamePoints]`
/// (100000 on this dist; 0 disables fame). The port once added the
/// castle-zone award unclamped, past the ceiling (and again on the next login,
/// since even the DB restore goes through `setFame`).
#[test]
fn fame_is_clamped_to_max_personal_fame_points() {
    use crate::game_loop::siege::set_fame_clamped;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let fame = |w: &World| {
        w.objects
            .get_component::<Player>(&3001)
            .expect("player")
            .fame
    };

    // A 0 ceiling: the award is clamped straight back to zero.
    world.cfg.character.max_personal_fame_points = 0;
    set_fame_clamped(&mut world, 3001, |cur| cur + 125);
    assert_eq!(fame(&world), 0, "a 0 ceiling disables fame entirely");

    // Raise it and the same award lands, still bounded.
    world.cfg.character.max_personal_fame_points = 200;
    set_fame_clamped(&mut world, 3001, |cur| cur + 125);
    assert_eq!(fame(&world), 125);
    set_fame_clamped(&mut world, 3001, |cur| cur + 125);
    assert_eq!(fame(&world), 200, "and stops on the ceiling, not past it");

    // The lower bound is Java's too (`else if (fame < 0) newFame = 0`).
    set_fame_clamped(&mut world, 3001, |_| -50);
    assert_eq!(fame(&world), 0, "never negative");
}

// ---------------------------------------------------------------------------
// `MaximumPlayerLevel` — the level cap (docs/SCOPE.md, "The level cap")
// ---------------------------------------------------------------------------

/// A world carrying the **real** experience table, since the level cap is a
/// property of that table meeting `MaximumPlayerLevel`.
fn capped_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.data.experience = data::ExperienceData::load_from(data::DIST_GAME).into();
    (world, db, l)
}

/// Java reads the key and increments it on the very next line
/// (`PLAYER_MAXIMUM_LEVEL++`), and every comparison in the tree is written
/// against the incremented value — so the field carries 111 for a shipped 110.
#[test]
fn maximum_player_level_is_stored_incremented_as_java_stores_it() {
    let c = CharacterConfig::load_from(data::DIST_GAME);
    assert_eq!(
        c.maximum_player_level, 111,
        "`MaximumPlayerLevel = 110` in Player.ini, plus Java's `++`"
    );
}

/// The cap itself: all the exp in the world stops a character at **110**
/// (`MaximumPlayerLevel`), one point short of level 111's threshold.
#[test]
fn a_character_stops_at_the_salvation_cap_of_110() {
    let (mut world, _db, _l) = capped_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 1e18, 0.0, false);

    let p = world
        .objects
        .get_component::<Player>(&3001)
        .expect("player");
    assert_eq!(p.level, 110, "MaximumPlayerLevel");
    assert_eq!(
        p.exp,
        world.data.experience.exp_for_level(111) - 1,
        "`getExpForLevel(MAX_LEVEL) - 1` — one point short of the row above"
    );
}

/// `PlayerStat.setLevel` clamps at `MAX_LEVEL - 1` for everyone who sets a
/// level outright — the community board, the subclass swap, `//set_level`.
/// The exp cap cannot catch those: they never go through `addExp`.
#[test]
fn setting_a_level_outright_is_clamped_to_the_cap() {
    let (mut world, _db, _l) = capped_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    crate::game_loop::death::set_level(&mut world, 3001, 120);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3001)
            .expect("player")
            .level,
        110
    );

    // The lower bound is Java's too — `setLevel` never goes below 1.
    crate::game_loop::death::set_level(&mut world, 3001, -5);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3001)
            .expect("player")
            .level,
        1
    );
}

/// A **subclass** stops lower still, on `MaxSubclassLevel`, and the exp cap is
/// what enforces it — so the two ceilings have to agree on the same table.
#[test]
fn the_subclass_ceiling_sits_under_the_main_cap() {
    let (mut world, _db, _l) = capped_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    assert_eq!(world.cfg.character.max_subclass_level, 80);
    // Lower it so the two answers differ at all: shipped, both are 80.
    world.cfg.character.max_subclass_level = 75;
    {
        let p = world
            .objects
            .get_component_mut::<Player>(&3001)
            .expect("player");
        p.class_index = 1;
    }

    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 1e18, 0.0, false);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&3001)
            .expect("player")
            .level,
        75
    );
}

/// The shipped pair, `AutoLoot = False` with `AutoLootItemIds = 57`: adena
/// still goes straight to the killer. It used to vanish, for the giving end
/// looked at `AutoLoot` again.
#[test]
fn listed_ids_are_auto_looted_with_auto_loot_off() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    world.cfg.character.auto_loot = false;
    world.cfg.character.auto_loot_item_ids.insert(57);
    add_test_npc(&mut world, NPC_OID + 40, 40001, "Monster", 5, 30, 0, 0);
    add_hate(&mut world, NPC_OID + 40, 3001, 100.0, 100.0);
    // Every roll of the kill passes (the 70% adena line among them).
    world.force_rolls([0; 12]);
    game_loop::npc::death::npc_do_die(&mut world, NPC_OID + 40, 3001);
    assert_eq!(adena_of(&world, 3001), 5);
}
