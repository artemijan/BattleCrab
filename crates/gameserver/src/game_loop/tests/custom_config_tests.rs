//! The small `config/Custom/*.ini` files E13.10a brought in: the dist values
//! and what each one changes.

use super::*;
use crate::config::custom_misc::{
    CancelReturnConfig, CustomDepositableItemsConfig, FreeMountsConfig,
    MerchantZeroSellPriceConfig, NpcStatMultipliersConfig, ScreenWelcomeMessageConfig,
    ServerTimeConfig,
};
use crate::game_loop::combat::death::progression;

const DIST: &str = crate::data::DIST_GAME;

/// Every file ships off, with Java's defaults behind it.
#[test]
fn the_dist_files_load() {
    assert!(!MerchantZeroSellPriceConfig::load_from(DIST).enabled);
    assert!(!ServerTimeConfig::load_from(DIST).display);
    let mounts = FreeMountsConfig::load_from(DIST);
    assert!(!mounts.strider && !mounts.wyvern);
    let welcome = ScreenWelcomeMessageConfig::load_from(DIST);
    assert!(!welcome.enabled);
    assert_eq!(welcome.text, "Welcome to our server!");
    assert_eq!(welcome.time_ms, 10_000);
    let deposit = CustomDepositableItemsConfig::load_from(DIST);
    assert!(!deposit.enabled && !deposit.quest_items);
    let npc = NpcStatMultipliersConfig::load_from(DIST);
    assert!(!npc.enabled);
    assert_eq!(npc.raidboss.hp, 1.0);
    assert_eq!(npc.defender.clan_help_range, 1.0);
    let cancel = CancelReturnConfig::load_from(DIST);
    assert!(!cancel.enabled && cancel.mob && cancel.player && !cancel.player_olys);
    assert_eq!(cancel.time_ms, 10_000);
}

/// `DisplayServerTime`'s line: `H:mm.` with no hour padding.
#[test]
fn the_server_time_line() {
    let at = (7 * 60 + 5) * 60_000;
    assert_eq!(
        crate::game_loop::client::user_commands::server_time_line(at),
        "Server time is 7:05."
    );
}

/// Monster, RaidBoss/GrandBoss, Guard and Defender templates scale; the
/// ranges are cut back to an int; other types are left alone.
#[test]
fn npc_stat_multipliers_scale_by_type() {
    let mut data = crate::data::NpcData::empty();
    let mut monster = crate::data::npc_data::default_template(1);
    monster.type_name = "Monster".into();
    monster.base_hp_max = 100.0;
    monster.aggro_range = 301;
    let mut boss = crate::data::npc_data::default_template(2);
    boss.type_name = "GrandBoss".into();
    boss.base_p_atk = 10.0;
    let mut folk = crate::data::npc_data::default_template(3);
    folk.type_name = "Folk".into();
    folk.base_hp_max = 100.0;
    for t in [monster, boss, folk] {
        data.insert_for_test(t);
    }
    let mut cfg = NpcStatMultipliersConfig {
        enabled: true,
        ..Default::default()
    };
    cfg.monster.hp = 2.5;
    cfg.monster.aggro_range = 1.5;
    cfg.raidboss.p_atk = 3.0;
    data.apply_stat_multipliers(&cfg);
    assert_eq!(data.get(1).unwrap().base_hp_max, 250.0);
    assert_eq!(data.get(1).unwrap().aggro_range, 451);
    assert_eq!(data.get(2).unwrap().base_p_atk, 30.0);
    assert_eq!(data.get(3).unwrap().base_hp_max, 100.0);
}

/// `CustomDepositableEnabled`: "not a quest item" replaces the template's
/// flag, or everything with `DepositableQuestItems`.
#[test]
fn custom_depositable_items() {
    let mut items = crate::data::ItemData::empty();
    for (id, quest, depositable) in [(1, false, false), (2, true, true)] {
        let mut t = crate::data::item_data::template::ItemTemplate {
            item_id: id,
            is_quest_item: quest,
            ..Default::default()
        };
        t.trade_flags.depositable = depositable;
        items.insert_for_test(t);
    }
    items.apply_custom_depositable(false);
    assert!(items.get(1).unwrap().trade_flags.depositable);
    assert!(!items.get(2).unwrap().trade_flags.depositable);
    items.apply_custom_depositable(true);
    assert!(items.get(2).unwrap().trade_flags.depositable);
}

/// `rewardSkills` gives the race tree the level reaches (Essence ships no
/// `raceSkillTree`, so the test brings its own), and the free mount skills
/// when on, which the save leaves out.
#[test]
fn reward_skills_gives_the_race_tree_and_the_free_mounts() {
    let (mut world, ..) = test_world();
    world.data.skill_data = dist::skills_owned();
    world.data.skill_trees = dist::skill_trees_owned();
    world.cfg.free_mounts.strider = true;
    let _out = ingame_player(&mut world, 1, 7001, 0, 0, 0);
    let p = world.objects.get_component::<Player>(&7001).unwrap();
    let (race, level) = (p.race, p.level);
    for (skill_id, get_level) in [(1177, level), (1216, level + 1)] {
        world.data.skill_trees.insert_race_for_test(
            race,
            crate::data::skill_tree::SkillLearn {
                skill_id,
                skill_level: 1,
                get_level,
                ..Default::default()
            },
        );
    }
    progression::reward_skills(&mut world, 7001);
    let book = &world.objects.get_component::<SkillBook>(&7001).unwrap().0;
    assert_eq!(book.get(&1177), Some(&1));
    assert!(!book.contains_key(&1216));
    assert_eq!(book.get(&progression::FREE_STRIDER_SKILL), Some(&1));
    assert!(!book.contains_key(&progression::FREE_WYVERN_SKILL));
    let saved = crate::game_loop::net::build_save_data(&world, 7001).unwrap();
    assert!(
        !saved
            .skills
            .iter()
            .any(|&(id, ..)| id == progression::FREE_STRIDER_SKILL)
    );
}
