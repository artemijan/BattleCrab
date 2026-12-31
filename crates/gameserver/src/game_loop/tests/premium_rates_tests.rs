use super::npc_tests::assert_shows;
use super::*;

use crate::game_loop::combat::death::{PremiumDropRate, premium_drop_mult};
use crate::game_loop::death::{roll_drops, roll_spoil_drops};
use data::config::premium::PremiumConfig;

const PLAYER: i32 = 8001;
const CID: u32 = 1;
const ADENA: i32 = 57;
const PINNED: i32 = 6656;
const UNLISTED: i32 = 1060;

fn drop_rates() -> PremiumConfig {
    let by_id = || [(ADENA, 2.0), (PINNED, 1.0)].into_iter().collect();
    PremiumConfig {
        rate_drop_chance: 5.0,
        rate_drop_amount: 3.0,
        rate_drop_chance_by_id: by_id(),
        rate_drop_amount_by_id: by_id(),
        ..Default::default()
    }
}

fn death_drops(world: &mut World, rolls: [i32; 2]) -> Vec<(i32, i64)> {
    let t = world.data.npc_data.get(40001).unwrap().clone();
    world.force_rolls(rolls);
    roll_drops(world, &t, PLAYER, false)
}

pub(super) fn grant_premium(world: &mut World, oid: i32) {
    world.cfg.premium.enabled = true;
    let account = world.player(oid).account.clone();
    crate::game_loop::admin::premium::add_premium_time(
        world,
        &account,
        30 * crate::game_loop::admin::premium::DAY_MILLIS,
    );
}

#[test]
fn the_per_item_override_replaces_the_flat_rate() {
    let (mut world, _db, _l) = cast_test_world();
    world.cfg.premium = drop_rates();
    world.cfg.premium.rate_drop_chance_by_id.insert(1061, 4.0);

    for (item, chance, amount) in [
        (ADENA, 2.0, 2.0),
        (PINNED, 1.0, 1.0),
        (UNLISTED, 5.0, 3.0),
        (1061, 4.0, 3.0),
    ] {
        let mult = |which| premium_drop_mult(&world, item, false, which);
        assert_eq!(mult(PremiumDropRate::Chance), chance, "chance of {item}");
        assert_eq!(mult(PremiumDropRate::Amount), amount, "amount of {item}");
    }
}

#[test]
fn herbs_and_raid_drops_get_no_premium_bonus() {
    use data::item_data::template::ItemTemplate;
    // `ex_immediate_effect` on the item template is what marks a herb.
    const HERB: i32 = 8600;
    let (mut world, _db, _l) = cast_test_world();
    world.cfg.premium = drop_rates();
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: HERB,
        ex_immediate_effect: true,
        ..ItemTemplate::for_test()
    });

    for which in [PremiumDropRate::Chance, PremiumDropRate::Amount] {
        let mult = |item, is_raid| premium_drop_mult(&world, item, is_raid, which);
        assert_eq!(mult(HERB, false), 1.0, "no premium herb bonus");
        assert_eq!(mult(UNLISTED, true), 1.0, "no premium raid bonus");
        assert_eq!(
            mult(ADENA, true),
            2.0,
            "the map is read before the raid arm"
        );
    }
}

fn killer_without_premium() -> World {
    let (mut world, _rx) = with_caster(combat_test_world().0, PLAYER);
    world.cfg.premium = drop_rates();
    world
}

#[test]
fn a_premium_killer_gets_the_doubled_adena_count() {
    let loot = |world: &mut World| death_drops(world, [0, 0]);

    let mut world = killer_without_premium();

    let plain = loot(&mut world);
    assert_eq!(plain, vec![(ADENA, 5)], "the fixture drop is 5 adena");

    grant_premium(&mut world, PLAYER);
    let premium = loot(&mut world);
    assert_eq!(
        premium,
        vec![(ADENA, 10)],
        "the per-item x2 amount override applied"
    );
}

#[test]
fn premium_multiplies_quest_rewards() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.rates.rate_quest_reward_xp = 2.0;
    world.cfg.rates.rate_quest_reward_sp = 2.0;
    world.cfg.premium.rate_quest_xp = 3.0;
    world.cfg.premium.rate_quest_sp = 3.0;

    let (e0, s0) = exp_and_sp(&world, PLAYER);
    crate::game_loop::quests::add_quest_exp_and_sp(&mut world, PLAYER, 1_000, 100);
    let (e1, s1) = exp_and_sp(&world, PLAYER);
    assert_eq!(e1 - e0, 2_000, "server rate only");
    assert_eq!(s1 - s0, 200);

    grant_premium(&mut world, PLAYER);
    crate::game_loop::quests::add_quest_exp_and_sp(&mut world, PLAYER, 1_000, 100);
    let (e2, s2) = exp_and_sp(&world, PLAYER);
    assert_eq!(e2 - e1, 6_000, "premium x3 then server x2");
    assert_eq!(s2 - s1, 600);
}

#[test]
fn the_premium_chance_multiplier_can_turn_a_miss_into_a_drop() {
    // The mob drops adena at 70 %: a roll of 0.80 misses at 70 and hits once
    // adena's x2 override makes it 140.
    let loot = |world: &mut World| death_drops(world, [0, 800_000]);

    let mut world = killer_without_premium();

    assert!(loot(&mut world).is_empty(), "80 % roll misses a 70 % drop");

    grant_premium(&mut world, PLAYER);
    assert_eq!(
        loot(&mut world),
        vec![(ADENA, 10)],
        "the doubled chance turns it into a drop"
    );
}

#[test]
fn spoil_uses_the_flat_premium_spoil_rates() {
    let spoil = |world: &mut World| {
        let t = world.data.npc_data.get(40001).unwrap().clone();
        world.force_rolls([0, 800_000]);
        roll_spoil_drops(world, &t, PLAYER)
    };

    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.premium = drop_rates();
    {
        let mut t = world.data.npc_data.get(40001).unwrap().clone();
        t.drop_list_spoil.push(data::npc_data::DropHolder {
            item_id: ADENA,
            min: 5,
            max: 5,
            chance: 70.0,
            lucky: false,
        });
        world.data.npc_data.insert_for_test(t);
    }
    world.cfg.premium.rate_spoil_chance = 1.5;
    world.cfg.premium.rate_spoil_amount = 4.0;
    world.cfg.premium.rate_drop_chance = 1.0;
    world.cfg.premium.rate_drop_chance_by_id.insert(ADENA, 1.0);

    assert!(
        spoil(&mut world).is_empty(),
        "80 % roll misses a 70 % spoil"
    );

    grant_premium(&mut world, PLAYER);
    assert_eq!(
        spoil(&mut world),
        vec![(ADENA, 20)],
        "x1.5 chance lands it, x4 amount makes it 20"
    );
}

#[track_caller]
fn premium_panel(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> String {
    let answer = seen_after(world, rx, |world| say(world, ".premium"));
    html_among(&answer).expect("the panel is an NpcHtmlMessage")
}

#[test]
fn the_premium_panel_shows_normal_status_and_the_upgrade_rates() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.enabled = true;
    world.cfg.rates.rate_xp = 2.0;
    world.cfg.premium.rate_xp = 3.0;

    let html = premium_panel(&mut world, &mut rx);
    assert_shows(
        &html,
        &[
            ("Normal", "no premium → Normal status"),
            ("x2", "base rate shown"),
            ("x6", "effective premium rate shown"),
        ],
    );
}

#[test]
fn the_premium_panel_reports_status_and_expiry_when_active() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.enabled = true;
    let account = world.player(PLAYER).account.to_lowercase();
    // 2100-01-01 00:00 UTC.
    world.premium.insert(account, 4_102_444_800_000);

    let html = premium_panel(&mut world, &mut rx);
    assert!(
        html.contains("Account Status: <font color=\"LEVEL\">Premium<"),
        "active status: {html}"
    );
    assert!(
        html.contains("Expires: <font color=\"00A5FF\">01.01.2100 00:00<"),
        "the end date: {html}"
    );
}

#[test]
fn premium_is_not_a_command_when_the_system_is_disabled() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.enabled = false;
    drain(&mut rx);

    say(&mut world, ".premium");
    let pkts = drain(&mut rx);
    assert!(
        html_among(&pkts).is_none(),
        "no panel when the system is off"
    );
}
