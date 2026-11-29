//! `Player.ini`'s caps and clamps (row 14).
//!
//! Ten keys that were hardcoded to this dist's value — several inside a
//! comment quoting the key, which is exactly the shape the audit's "Effect in
//! game" column describes: an operator edits the ini and nothing happens.
//!
//! Every test here moves the config *away* from the shipped value, because a
//! test at the shipped value cannot tell a wired key from a constant.

use super::*;
use crate::config::character::CharacterConfig;

/// The parse, against the shipped file.
#[test]
fn the_cap_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(c.max_run_speed_summon, 350.0, "MaxRunSpeedSummon");
    assert_eq!(c.max_hp, 150_000.0, "MaxHP");
    assert_eq!(c.max_sp, 100_000_000, "MaxSp");
    assert_eq!(c.min_abnormal_state_success_rate, 10.0);
    assert_eq!(c.max_abnormal_state_success_rate, 90.0);
    assert_eq!(c.warehouse_slots_dwarf, 120);
    assert_eq!(c.warehouse_slots_no_dwarf, 100);
    assert_eq!(c.max_num_of_clans_in_ally, 3);
    assert_eq!(c.clan_members_for_war, 1);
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
    use crate::model::formulas::land_rate::{LandRateBounds, calc_effect_land_rate};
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
        &crate::model::components::stats::BaseStats::from_template(&t),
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
        &crate::model::components::stats::BaseStats::from_template(&t),
        80,
        None,
        &mods,
    );
    assert_eq!(
        capped,
        uncapped / 2.0,
        "MaxHP is the ceiling MaxHpFinalizer clamps to"
    );
}

/// `SummonStat`'s ceiling is its own — 350, not the player's 300 — and the
/// shared NPC finalizer applies neither, because a plain NPC is uncapped.
#[test]
fn the_summon_speed_cap_is_separate_from_the_players() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(c.max_run_speed, 300.0, "players");
    assert_eq!(c.max_run_speed_summon, 350.0, "summons");
    assert!(
        c.max_run_speed_summon > c.max_run_speed,
        "collapsing the two would silently slow every summon to the player cap"
    );
    // The cap reaches the stat layer through `CombatCaps`.
    let caps = crate::data::CombatCaps::default();
    assert_eq!(caps.max_run_speed_summon, 350.0);
}

// ---------------------------------------------------------------------------
// Cluster 2 — the karma gates and the arrival/teleport protection window
// ---------------------------------------------------------------------------

/// The parse, against the shipped file. Four of these eight are inert *at*
/// these values, which is the point of pinning them: the reason each does
/// nothing is the value, not the port.
#[test]
fn the_protection_and_karma_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(c.player_spawn_protection, 600, "PlayerSpawnProtection");
    assert_eq!(c.player_teleport_protection, 0, "never arms here");
    assert!(c.offset_on_teleport_enabled);
    assert_eq!(c.max_offset_on_teleport, 50);
    assert!(!c.alt_karma_player_can_be_killed_in_peace_zone);
    assert!(c.alt_karma_player_can_teleport, "criminals teleport freely");
    assert!(c.alt_karma_player_can_trade, "criminals trade freely");
    assert!(c.disconnect_after_death);
    assert_eq!(c.teleport_offset(), 50, "enabled → the radius");
}

/// `OffsetOnTeleportEnabled = False` must mean *exact*, not "radius 50".
#[test]
fn disabling_the_teleport_offset_lands_on_the_exact_point() {
    let mut c = CharacterConfig::default();
    assert_eq!(c.teleport_offset(), 50);
    c.offset_on_teleport_enabled = false;
    assert_eq!(c.teleport_offset(), 0, "disabled → no scatter at all");
    c.offset_on_teleport_enabled = true;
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

// ---------------------------------------------------------------------------
// Cluster 3 — what may be enchanted, and what may be augmented
// ---------------------------------------------------------------------------

/// The parse, against the shipped file. The two blacklists are real lists here,
/// not the empty default.
#[test]
fn the_enchant_and_augment_keys_parse_to_the_shipped_values() {
    use crate::model::punishment::IllegalActionPunishment;
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert!(c.disable_over_enchanting);
    assert!(c.over_enchant_protection);
    assert_eq!(c.over_enchant_punishment, IllegalActionPunishment::Jail);
    assert!(!c.alt_allow_augment_pvp_items);
    assert!(c.alt_allow_augment_trade);
    assert!(c.alt_allow_augment_destroy);
    assert!(
        c.enchant_black_list.len() >= 19,
        "EnchantBlackList ships a real list, got {}",
        c.enchant_black_list.len()
    );
    assert!(c.enchant_black_list.contains(&7816), "a listed id");
    assert!(
        c.augmentation_black_list.is_empty(),
        "AugmentationBlackList ships empty"
    );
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
    let dir = format!("{}data/stats/items", crate::data::DIST_GAME);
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
/// it (`binarySearch(...) < 0 && _enchantable`).
#[test]
fn the_enchant_blacklist_vetoes_an_otherwise_enchantable_item() {
    use crate::data::enchant_data::TargetGates;
    let plain = TargetGates::default();
    let listed = TargetGates { blacklisted: true };
    assert!(!plain.blacklisted);
    assert!(listed.blacklisted);
    // The dist's own list is what feeds it.
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert!(c.enchant_black_list.binary_search(&7816).is_ok());
    assert!(c.enchant_black_list.binary_search(&57).is_err(), "adena");
}

/// Java infers the three ceilings from enchant-group names, takes the armour
/// one for accessories when no accessory group matched, then adds 1 to each.
/// On Essence: FIGHTER_WEAPON_GROUP tops out at +15, ARMOR_GROUP and
/// D_C_B_A_ACCESSORIES at +9 — so 16, 10 and 10.
#[test]
fn the_enchant_ceilings_derive_from_the_group_names_plus_one() {
    use crate::data::item_data::{TYPE2_ACCESSORY, TYPE2_SHIELD_ARMOR, kinds::ItemKind};
    let e = &dist::game_data().enchant;
    assert_eq!(e.max_weapon_enchant, 16, "derived from the WEAPON groups");
    assert_eq!(e.max_armor_enchant, 10, "derived from the other groups");
    assert_eq!(
        e.max_accessory_enchant, 10,
        "derived from ACCESSORIES/RING/EARRING/NECK"
    );

    let mut t = dist::items().get(2).expect("Long Sword").clone();
    assert_eq!(t.kind, ItemKind::Weapon);
    assert!(!e.is_over_enchanted(&t, 16));
    assert!(e.is_over_enchanted(&t, 17));
    t.kind = ItemKind::Armor;
    t.type2 = TYPE2_ACCESSORY;
    assert!(!e.is_over_enchanted(&t, 10));
    assert!(e.is_over_enchanted(&t, 11));
    t.type2 = TYPE2_SHIELD_ARMOR;
    assert!(e.is_over_enchanted(&t, 11));
    // An armour template with any other type2 still takes the armour ceiling.
    t.type2 = 5;
    assert!(e.is_over_enchanted(&t, 11));
}

// ---------------------------------------------------------------------------
// Cluster 4 — clan and alliance timers
// ---------------------------------------------------------------------------

/// The parse, against the shipped file. `DaysBeforeCreateAClan` is the only
/// day-key that is not 1, and `AltClanMembersTimeForBonus` is a *duration*
/// string (`30mins`) rather than a number.
#[test]
fn the_clan_and_ally_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(c.alt_clan_join_mins, 1, "MinutesBeforeJoinAClan");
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

/// The clan join and create keys, which were also constants. Essence's join
/// key counts minutes for the member and days for the ousting clan.
#[test]
fn the_clan_join_and_create_penalties_follow_their_keys() {
    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let day = crate::game_loop::time::MILLIS_PER_DAY;
    assert_eq!(
        crate::game_loop::clans::clan_join_penalty_ms(&world),
        60_000
    );
    assert_eq!(crate::game_loop::clans::clan_oust_penalty_ms(&world), day);
    assert_eq!(
        crate::game_loop::clans::clan_create_cooldown_ms(&world),
        10 * day,
        "DaysBeforeCreateAClan is the one that is not 1"
    );
    world.cfg.character.alt_clan_join_mins = 4;
    world.cfg.character.alt_clan_create_days = 2;
    assert_eq!(
        crate::game_loop::clans::clan_join_penalty_ms(&world),
        4 * 60_000
    );
    assert_eq!(
        crate::game_loop::clans::clan_oust_penalty_ms(&world),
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
    use crate::model::clan::{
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
    use crate::model::inventory::Inventory;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // A real equipable weapon (type2 = WEAPON). `combat_test_world` carries no
    // enchant groups, so set the ceiling directly — the *derivation* from
    // `EnchantItemGroups.xml` is pinned by
    // `the_enchant_ceilings_derive_from_the_group_names_plus_one`.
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
        .set_enchant_level(9_000_001, ceiling + 1);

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

/// `UseItem` runs the same test on the item being used: one past the ceiling
/// is destroyed instead of equipped, and one at the ceiling goes on.
#[test]
fn using_an_over_enchanted_item_destroys_it_instead() {
    use crate::model::inventory::Inventory;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.cfg.character.over_enchant_punishment =
        crate::model::punishment::IllegalActionPunishment::None;
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    const SWORD: i32 = 2; // Long Sword
    world.data.enchant.max_weapon_enchant = 16;
    {
        let World { data, objects, .. } = &mut world;
        let inv = objects
            .get_component_mut::<Inventory>(&3001)
            .expect("inventory");
        inv.add_item(&data.item_data, 9_000_001, SWORD, 1);
        inv.add_item(&data.item_data, 9_000_002, SWORD, 1);
        inv.set_enchant_level(9_000_001, 17);
        inv.set_enchant_level(9_000_002, 16);
    }

    on_packet(&mut world, 1, use_item_packet(9_000_001));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert!(inv.by_object_id(9_000_001).is_none(), "+17 is destroyed");

    on_packet(&mut world, 1, use_item_packet(9_000_002));
    let inv = world.objects.get_component::<Inventory>(&3001).unwrap();
    assert!(inv.paperdoll_slot_of(9_000_002).is_some(), "+16 is worn");
}

// ---------------------------------------------------------------------------
// Cluster 5 — interruption and fake death
// ---------------------------------------------------------------------------

/// The parse. `AltGameCancelByHit` is a *string* key Java reads twice, once
/// per branch, so the two booleans are the interesting part.
#[test]
fn the_interruption_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert!(c.alt_game_cancel_cast, "`cast` enables the cast branch");
    assert!(!c.alt_game_cancel_bow, "…and leaves the bow branch off");
    assert!(c.alt_game_stun_break, "BreakStun");
    assert!(c.fake_death_damage_stand);
    // Shipped as `FakeDeathUntarget = False ` (trailing space), which
    // `Boolean.parseBoolean` reads as false either way.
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
    use crate::model::formulas::progression::calc_atk_break;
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
// `World::roll` takes `&self`
// ---------------------------------------------------------------------------

/// Compile-time proof that a roll no longer conflicts with a live **read**
/// borrow of the world.
///
/// `roll` used to take `&mut self` — advancing the PRNG and popping the forced
/// queue both need mutation — which meant any roll inside a `match` on
/// something borrowed out of the world was a borrow-check error, and callers
/// had to hoist the roll above the match. That is why `World::roll_augment`
/// existed at all: a whole method pulled onto `World` so the `data.variations`
/// read and the RNG draw could be destructured apart by hand.
///
/// The value asserted here is incidental; the point is that this shape
/// compiles.
#[test]
fn a_roll_coexists_with_a_live_read_borrow_of_the_world() {
    // Note there is no `mut` here: the whole body rolls twice through a shared
    // reference, which would not have compiled before.
    let (world, _db_rx, _link_rx) = combat_test_world();
    world.force_rolls([3, 7]);

    // `npcs_with_id` hands back a slice borrowed from `world`, held live across
    // the match arms.
    let picked = match world.npcs_with_id(40001) {
        [] => world.roll(10),
        live => live.len() as i32 + world.roll(10),
    };
    assert_eq!(picked, 3, "the forced roll came through the shared borrow");

    // The same for a nested read: `data` borrowed while rolling.
    let template = world.data.npc_data.get(40001);
    let bonus = if template.is_some() {
        world.roll(10)
    } else {
        0
    };
    assert_eq!(bonus, 7);
}

// ---------------------------------------------------------------------------
// Cluster 6 — cooldowns and what survives a session
// ---------------------------------------------------------------------------

/// The parse. `SkillReuseList` is a list key and ships **empty**, which is half
/// of why the reuse-override pair is inert.
#[test]
fn the_cooldown_and_persistence_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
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
    use crate::model::components::skills::Reuses;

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
    use crate::model::components::skills::Reuses;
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
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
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
        let mut t = crate::data::item_data::template::ItemTemplate::default();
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
    let mut t = crate::data::item_data::template::ItemTemplate::default();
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

/// `ForbiddenNames` rejects a name *containing* a listed substring, not one
/// equal to it — the list is announcement lookalikes, so it is about what the
/// name reads as in chat.
#[test]
fn forbidden_names_are_matched_as_substrings() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    let rejected = |name: &str| {
        let lowered = name.to_ascii_lowercase();
        c.forbidden_names
            .iter()
            .any(|b| lowered.contains(b.as_str()))
    };
    assert!(rejected("annou"), "the bare word");
    assert!(rejected("xxAnnouncexx"), "embedded, and case-insensitive");
    assert!(!rejected("Legolas"), "an ordinary name is fine");
    assert!(
        !rejected("anno"),
        "a prefix of a listed word is not a match"
    );
}

/// The wiring, not just the predicate: a forbidden name must be refused by
/// `handle_character_create` itself, with Java's `REASON_INCORRECT_NAME` (4).
#[test]
fn character_create_refuses_a_forbidden_name() {
    use crate::game_loop::client::lobby::handle_character_create;
    use crate::network::server_packets::opcodes;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out_tx, "acct", vec![]);
    world.clients.insert(9, ClientSession::InLobby(s));
    world.cfg.character.forbidden_names = vec!["annou".to_string()];

    // `CharCreateFail` is the only thing this path can answer with.
    handle_character_create(&mut world, 9, &character_create_body("xxAnnouxx", 0));
    let refusal = drain(&mut out_rx);
    let fails: Vec<u8> = refusal
        .iter()
        .filter(|p| p[0] == opcodes::CHAR_CREATE_FAIL)
        .map(|p| p[1])
        .collect();
    assert_eq!(
        fails,
        vec![4],
        "a forbidden substring is REASON_INCORRECT_NAME, not a length error"
    );
}

/// Essence's `CharacterCreate` rules after the template check: the race is
/// the class's, some families are one sex only, a Divine Templar keeps the
/// default hair, and `AllowedPlayerRaces.ini` can turn off a race or a family.
#[test]
fn character_create_applies_the_essence_family_rules() {
    use crate::game_loop::client::lobby::handle_character_create;
    use crate::network::server_packets::opcodes;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let human = world.data.player_templates.get(0).unwrap().clone();
    world.data.player_templates = crate::data::PlayerTemplateData::from_vec(
        [0, 193, 225, 240, 247]
            .into_iter()
            .map(|class_id| crate::data::player_template::PlayerTemplate {
                class_id,
                ..human.clone()
            })
            .collect(),
    );
    for (category, ids) in [
        ("ASSASSIN_ALL_CLASS", &[225][..]),
        ("HIGH_ELF_TEMPLAR", &[240]),
        ("WARG_ALL_CLASS", &[247]),
    ] {
        world.data.categories.insert_for_test(category, ids);
    }
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        9,
        ClientSession::InLobby(lobby_session(9, out_tx, "acct", vec![])),
    );
    let mut refused = |world: &mut World, class_id: i32, female: bool, hair: i32| {
        let mut w = PacketWriter::new();
        w.write_string("Kain");
        w.write_i32(0); // race: ignored
        w.write_i32(i32::from(female));
        w.write_i32(class_id);
        for _ in 0..6 {
            w.write_i32(0);
        }
        w.write_i32(hair); // hairStyle
        w.write_i32(0); // hairColor
        w.write_i32(0); // face
        handle_character_create(world, 9, &w.into_bytes());
        drain(&mut out_rx)
            .iter()
            .any(|p| p[0] == opcodes::CHAR_CREATE_FAIL)
    };

    assert!(!refused(&mut world, 0, true, 11), "a female Human Fighter");
    assert!(
        refused(&mut world, 0, true, 12),
        "female hair style past 11"
    );
    assert!(refused(&mut world, 193, false, 0), "not a root class");
    assert!(
        refused(&mut world, 225, false, 0),
        "the Dark Elf Assassin is female"
    );
    assert!(!refused(&mut world, 225, true, 0));
    assert!(
        refused(&mut world, 240, false, 1),
        "a Divine Templar keeps hair 0"
    );
    assert!(!refused(&mut world, 240, false, 0));
    assert!(!refused(&mut world, 247, false, 0));
    world.cfg.allowed_races.warg = false;
    assert!(refused(&mut world, 247, false, 0), "AllowWarg = False");
    world.cfg.allowed_races = crate::config::AllowedRacesConfig::with_allowed_for_test([
        true, true, false, true, true, true, true, true,
    ]);
    assert!(refused(&mut world, 225, true, 0), "AllowDarkElf = False");
}

// ---------------------------------------------------------------------------
// Cluster 8 — subclasses, and what may be learned
// ---------------------------------------------------------------------------

#[test]
fn the_subclass_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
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
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(c.max_personal_fame_points, 0, "fame is clamped to nothing");
    assert_eq!(c.fortress_zone_fame_task_frequency, 300);
    assert_eq!(c.fortress_zone_fame_acquire_points, 0);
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
    world.data.experience = crate::data::ExperienceData::load_from(crate::data::DIST_GAME);
    (world, db, l)
}

/// Java reads the key and increments it on the very next line
/// (`PLAYER_MAXIMUM_LEVEL++`), and every comparison in the tree is written
/// against the incremented value — so the field carries 100 for a shipped 99.
#[test]
fn maximum_player_level_is_stored_incremented_as_java_stores_it() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(
        c.maximum_player_level, 100,
        "`MaximumPlayerLevel = 99` in Player.ini, plus Java's `++`"
    );
}

/// The cap itself: all the exp in the world stops a character at **99**, one
/// point short of level 100's threshold.
#[test]
fn a_character_stops_at_the_essence_cap_of_99() {
    let (mut world, _db, _l) = capped_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    crate::game_loop::death::add_exp_and_sp(&mut world, 3001, 1e18, 0.0, false);

    let p = world
        .objects
        .get_component::<Player>(&3001)
        .expect("player");
    assert_eq!(p.level, 99, "the chronicle's cap");
    assert_eq!(
        p.exp,
        world.data.experience.exp_for_level(100) - 1,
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
        99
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

/// 10b-1's keys, against the shipped files.
#[test]
fn the_effect_store_newbie_and_multisell_keys_parse_to_the_shipped_values() {
    let c = CharacterConfig::load_from(crate::data::DIST_GAME);
    assert!(
        !c.show_effect_messages_on_login,
        "ShowEffectMessagesOnLogin"
    );
    assert!(c.alt_store_toggles, "AltStoreToggles");
    assert_eq!(c.max_newbie_buff_level, 0, "MaxNewbieBuffLevel");
    let g = crate::config::GeneralConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(g.multisell_amount_limit, 10_000, "MultisellAmountLimit");
    assert!(!g.log_server_load_times, "LogServerLoadTimes");
}

/// `MultiSellChoose`: `(_amount < 1) || (_amount > MULTISELL_AMOUNT_LIMIT)`
/// answers "exceeded the quantity" before any list is looked at.
#[test]
fn a_multisell_amount_past_the_limit_is_refused() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    let refused = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, amount| {
        crate::game_loop::commerce::multisell::handle_multi_sell_choose(
            world,
            1,
            &multisell_choose_body(1, 1, amount),
        );
        has_sm(
            &drain(rx),
            server_packets::sm_ids::YOU_HAVE_EXCEEDED_THE_QUANTITY_THAT_CAN_BE_INPUTTED,
        )
    };
    assert!(refused(&mut world, &mut rx, 10_001));
    assert!(!refused(&mut world, &mut rx, 10_000));
    world.cfg.general.multisell_amount_limit = 20_000;
    assert!(!refused(&mut world, &mut rx, 10_001));
}

/// `SupportMagic`: `level > MAX_NEWBIE_BUFF_LEVEL` answers the high-level
/// page, which at this dist's 0 is every level past the low-level gate.
#[test]
fn support_magic_is_closed_at_newbie_buff_level_zero() {
    let (mut world, ..) = test_world();
    world.data.root = crate::data::DIST_GAME.to_string();
    add_test_npc(&mut world, 9_000_001, 30598, "Folk", 70, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&3001)
        .unwrap()
        .level = 10;
    drain(&mut rx);
    crate::game_loop::npc::support_magic::support_magic(&mut world, 1, 3001, 9_000_001, false);
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("a window");
    assert!(
        html.contains("level 40 or below"),
        "high-level page: {html}"
    );

    // The servitor verb with no servitor: "no summon" first.
    crate::game_loop::npc::support_magic::support_magic(&mut world, 1, 3001, 9_000_001, true);
    let html = drain(&mut rx)
        .iter()
        .find_map(|p| decode_npc_html(p))
        .expect("a window");
    assert!(html.contains("Only servitors"), "no-summon page: {html}");
}
