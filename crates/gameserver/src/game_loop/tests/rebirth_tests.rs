//! `RebirthManager` and the `Rebirth` bypass handler (`Custom/Rebirth.ini`).

use super::*;
use crate::config::custom_misc::RebirthConfig;
use crate::game_loop::character::rebirth;

const CID: u32 = 1;
const OID: i32 = 8401;
const ADENA: i32 = 57;
const TOKEN: i32 = 1232;
/// Not in any tree the test world loads: the wipe takes it.
const OLD_SKILL: i32 = 3;

fn rebirth_world(allow: bool) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _, db_rx, _) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.data.experience =
        crate::data::ExperienceData::from_table(vec![0, 0, 100, 1_000, 10_000], 4);
    world.id_pool = 0x6000_0000..0x6000_1000;
    world.cfg.rebirth = RebirthConfig::load_from(crate::data::DIST_GAME);
    world.cfg.rebirth.allow = allow;
    world.cfg.rebirth.min_level = 4;
    let mut out = ingame_player(&mut world, CID, OID, 0, 0, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&OID).unwrap();
        p.level = 4;
        p.exp = 12_345;
    }
    world
        .objects
        .get_component_mut::<SkillBook>(&OID)
        .unwrap()
        .0
        .insert(OLD_SKILL, 1);
    give_item(&mut world, OID, 0x5000_0001, ADENA, 1_000_000);
    drain(&mut out);
    (world, out, db_rx)
}

fn count_of(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&OID)
        .unwrap()
        .count_of(item_id)
}

fn texts(out: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<String> {
    drain(out)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect()
}

fn run(world: &mut World, command: &str) {
    assert!(rebirth::bypass(world, CID, OID, None, command));
}

/// The dist file loads with the feature off and Java's shipped values.
#[test]
fn the_dist_config_loads() {
    let cfg = RebirthConfig::load_from(crate::data::DIST_GAME);
    assert!(!cfg.allow);
    assert_eq!((cfg.min_level, cfg.max_count), (75, 3));
    assert_eq!((cfg.item_id, cfg.item_amount), (57, 1_000_000));
    assert_eq!((cfg.reward_item_id, cfg.reward_item_amount), (1232, 10));
    assert_eq!(cfg.skill_refund_mode, "MID");
    assert_eq!(cfg.fighter_skills.len(), 6);
    assert!(cfg.delete_protected_skill_groups.contains("STARTING_CLASS"));
}

/// Off by configuration, the request is refused and nothing is taken.
#[test]
fn a_disabled_rebirth_is_refused() {
    let (mut world, mut out, _db) = rebirth_world(false);
    run(&mut world, "rebirth_confirmrequest");
    assert!(texts(&mut out).contains(&"Rebirth is disabled by configuration.".to_string()));
    assert_eq!(count_of(&world, ADENA), 1_000_000);
    assert!(world.rebirths.is_empty());
}

/// The rebirth: the price taken, the row inserted, level 1 with level 1's
/// exp, the old skill forgotten, the tokens given; then one skill bought,
/// a second refused at the one-per-rebirth limit, and the first reset for
/// half its cost back.
#[test]
fn a_rebirth_and_its_skills() {
    let (mut world, mut out, mut db) = rebirth_world(true);
    run(&mut world, "rebirth_confirmrequest");
    let said = texts(&mut out);
    assert!(said.contains(&"Rebirth applied successfully. You have been reborn!".to_string()));
    assert!(said.contains(&"You received 10 rebirth token(s).".to_string()));
    assert_eq!(count_of(&world, ADENA), 0);
    assert_eq!(count_of(&world, TOKEN), 10);
    assert_eq!(world.rebirths.get(&OID), Some(&(1, String::new())));
    assert!(
        drain_rx(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::InsertFirstRebirth { char_id } if *char_id == OID))
    );
    let p = world.objects.get_component::<Player>(&OID).unwrap();
    assert_eq!((p.level, p.exp), (1, 0));
    let book = &world.objects.get_component::<SkillBook>(&OID).unwrap().0;
    assert!(!book.contains_key(&OLD_SKILL));

    run(&mut world, "rebirth_confirmSkill 1086");
    assert!(texts(&mut out).contains(&"Rebirth skill purchased successfully.".to_string()));
    assert_eq!(count_of(&world, TOKEN), 4);
    assert_eq!(world.rebirths[&OID].1, "1086");
    let book = &world.objects.get_component::<SkillBook>(&OID).unwrap().0;
    assert_eq!(book.get(&1086), Some(&1));

    run(&mut world, "rebirth_confirmSkill 1077");
    assert!(
        texts(&mut out)
            .contains(&"You have reached the maximum number of skills allowed. (1).".to_string())
    );
    assert_eq!(count_of(&world, TOKEN), 4);

    run(&mut world, "rebirth_resetSkill 1086");
    assert!(texts(&mut out).contains(&"Refunded 3 rebirth token(s).".to_string()));
    assert_eq!(count_of(&world, TOKEN), 7);
    assert_eq!(world.rebirths[&OID].1, "");
    let book = &world.objects.get_component::<SkillBook>(&OID).unwrap().0;
    assert!(!book.contains_key(&1086));
}

/// A skill that left the pool is dropped from the stored list on the next
/// read, and level-ups give the chosen skills back while the feature is on.
#[test]
fn stale_skills_drop_and_chosen_skills_return() {
    let (mut world, mut out, _db) = rebirth_world(true);
    world.rebirths.insert(OID, (1, "424242,1086".into()));
    run(&mut world, "rebirth_openmenu");
    assert_eq!(world.rebirths[&OID].1, "1086");
    drain(&mut out);
    crate::game_loop::combat::death::progression::reward_skills(&mut world, OID);
    let book = &world.objects.get_component::<SkillBook>(&OID).unwrap().0;
    assert_eq!(book.get(&1086), Some(&1));
}

/// Commands outside the handler's list are not its own.
#[test]
fn other_commands_are_not_handled() {
    let (mut world, _out, _db) = rebirth_world(true);
    assert!(!rebirth::bypass(
        &mut world,
        CID,
        OID,
        None,
        "rebirth_other"
    ));
}
