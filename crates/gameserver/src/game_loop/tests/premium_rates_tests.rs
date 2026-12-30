//! What premium status actually *buys* (G16): per-item drop overrides and the
//! quest-reward rates.
//!
//! Both blocks were parsed into `PremiumConfig` and read by nobody — a premium
//! killer's drops and quest rewards were identical to everyone else's.

use super::*;

use crate::game_loop::combat::death::{PremiumDropRate, premium_drop_mult};
use data::config::premium::PremiumConfig;
use data::model::Player;

const PLAYER: i32 = 8001;
const CID: u32 = 1;
const ADENA: i32 = 57;
/// An item the per-item maps pin to x1, and one they do not name.
const PINNED: i32 = 6656;
const UNLISTED: i32 = 1060;

/// Flat death-drop rates of x5 chance and x3 amount; adena is x2 on both by
/// item, [`PINNED`] x1.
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

pub(super) fn grant_premium(world: &mut World, oid: i32) {
    world.cfg.premium.enabled = true;
    let account = world
        .objects
        .get_component::<Player>(&oid)
        .unwrap()
        .account
        .clone();
    crate::game_loop::admin::premium::add_premium_time(
        world,
        &account,
        30 * crate::game_loop::admin::premium::DAY_MILLIS,
    );
}

// ---------------------------------------------------------------------------
// Per-item drop overrides
// ---------------------------------------------------------------------------

/// `PremiumRateDropChanceByItemId` / `…AmountByItemId` **replace** the flat
/// rate rather than stacking with it: an item pinned to x1 gains nothing from
/// premium, and one the map does not name takes the flat rate.
#[test]
fn the_per_item_override_replaces_the_flat_rate() {
    let (mut world, _db, _l) = cast_test_world();
    world.cfg.premium = drop_rates();
    // The two maps are told apart by an item only one of them names.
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

/// **Java's herb and raid arms are empty** — a premium killer gets no bonus at
/// all on a herb drop or a raid drop unless the item is in the map. (The two
/// `Premium herb chance? :)` musings are Java's own.)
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

/// End to end: the same mob, killed by the same character, drops twice the
/// adena once that character's account is premium.
#[test]
fn a_premium_killer_gets_the_doubled_adena_count() {
    let loot = |world: &mut World| {
        let t = world.data.npc_data.get(40001).unwrap().clone();
        // chance roll pass, amount is fixed (min == max), gap gates pass.
        world.force_rolls([0, 0]);
        crate::game_loop::death::roll_drops_for_test(world, &t, PLAYER)
    };

    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.premium = drop_rates();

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

// ---------------------------------------------------------------------------
// Quest reward rates
// ---------------------------------------------------------------------------

/// `PremiumRateQuestXp`/`Sp` multiply a quest turn-in **before** the server's
/// `RateQuestReward*`.
#[test]
fn premium_multiplies_quest_rewards() {
    // `combat_test_world` for its exp table — `add_exp_and_sp` needs one to
    // place the award against a level.
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.rates.rate_quest_reward_xp = 2.0;
    world.cfg.rates.rate_quest_reward_sp = 2.0;
    world.cfg.premium.rate_quest_xp = 3.0;
    world.cfg.premium.rate_quest_sp = 3.0;

    let exp_of = |w: &World| {
        w.objects
            .get_component::<Player>(&PLAYER)
            .map(|p| (p.exp, p.sp))
            .unwrap()
    };
    let (e0, s0) = exp_of(&world);
    crate::game_loop::quests::add_quest_exp_and_sp(&mut world, PLAYER, 1_000, 100);
    let (e1, s1) = exp_of(&world);
    assert_eq!(e1 - e0, 2_000, "server rate only");
    assert_eq!(s1 - s0, 200);

    grant_premium(&mut world, PLAYER);
    crate::game_loop::quests::add_quest_exp_and_sp(&mut world, PLAYER, 1_000, 100);
    let (e2, s2) = exp_of(&world);
    assert_eq!(e2 - e1, 6_000, "premium x3 then server x2");
    assert_eq!(s2 - s1, 600);
}

/// The **chance** side, which the amount test above can't see: a drop the base
/// rate would have missed lands once the premium multiplier doubles its chance.
#[test]
fn the_premium_chance_multiplier_can_turn_a_miss_into_a_drop() {
    // The fixture mob drops adena at 70 %. Roll 0.80: a miss at 70, a hit once
    // adena's ×2 override takes it to 140.
    let loot = |world: &mut World| {
        let t = world.data.npc_data.get(40001).unwrap().clone();
        world.force_rolls([0, 800_000]); // level-gap pass, then the chance roll
        crate::game_loop::death::roll_drops_for_test(world, &t, PLAYER)
    };

    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.premium = drop_rates();

    assert!(loot(&mut world).is_empty(), "80 % roll misses a 70 % drop");

    grant_premium(&mut world, PLAYER);
    assert_eq!(
        loot(&mut world),
        vec![(ADENA, 10)],
        "the doubled chance turns it into a drop"
    );
}

/// Spoil has its **own** premium pair (`PremiumRateSpoilChance`/`Amount`) and
/// — unlike the death branch — reads no per-item overrides at all.
#[test]
fn spoil_uses_the_flat_premium_spoil_rates() {
    let spoil = |world: &mut World| {
        let t = world.data.npc_data.get(40001).unwrap().clone();
        world.force_rolls([0, 800_000]); // level-gap pass, then the chance roll
        crate::game_loop::death::roll_spoil_drops_for_test(world, &t, PLAYER)
    };

    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.cfg.premium = drop_rates();
    // The fixture mob has no spoil list; give it a 70 % one worth 5.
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
    // The death-drop pair, flat or by item, would neither land the roll nor
    // give this amount.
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

// ---------------------------------------------------------------------------
// `.premium` — the account panel (G33)
// ---------------------------------------------------------------------------

/// Decode the `NpcHtmlMessage` a voiced command produced, if any.
fn voiced_html(pkts: &[Vec<u8>]) -> Option<String> {
    pkts.iter()
        .find(|p| p[0] == server_packets::opcodes::NPC_HTML_MESSAGE)
        .and_then(|p| decode_npc_html(p))
}

fn say(world: &mut World, text: &str) {
    let mut w = PacketWriter::new();
    w.write_string(text);
    w.write_i32(0); // ChatType::General
    crate::game_loop::social::chat::handle_say2(world, CID, &w.into_bytes());
}

/// **Without premium the panel advertises what premium would give**, showing
/// the base rates as "Normal" alongside the premium ones.
#[test]
fn the_premium_panel_shows_normal_status_and_the_upgrade_rates() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.enabled = true;
    world.cfg.rates.rate_xp = 2.0;
    world.cfg.premium.rate_xp = 3.0;
    drain(&mut rx);

    say(&mut world, ".premium");
    let html = voiced_html(&drain(&mut rx)).expect("the panel is an NpcHtmlMessage");
    assert!(
        html.contains("Normal"),
        "no premium → Normal status: {html}"
    );
    // Java multiplies the premium rate *onto* the base rate, so the page shows
    // the effective x6, not the x3 multiplier.
    assert!(html.contains("x2"), "base rate shown: {html}");
    assert!(html.contains("x6"), "effective premium rate shown: {html}");
}

/// **With premium it reports Premium status and the date it ends.**
#[test]
fn the_premium_panel_reports_status_and_expiry_when_active() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.enabled = true;
    let account = world
        .objects
        .get_component::<Player>(&PLAYER)
        .unwrap()
        .account
        .to_lowercase();
    // 2100-01-01 00:00 UTC.
    world.premium.insert(account, 4_102_444_800_000);
    drain(&mut rx);

    say(&mut world, ".premium");
    let html = voiced_html(&drain(&mut rx)).expect("the panel is an NpcHtmlMessage");
    assert!(
        html.contains("Account Status: <font color=\"LEVEL\">Premium<"),
        "active status: {html}"
    );
    assert!(
        html.contains("Expires: <font color=\"00A5FF\">01.01.2100 00:00<"),
        "the end date: {html}"
    );
}

/// **With the system off the line is said aloud, not handled** — Java only
/// registers the handler when `EnablePremiumSystem` is on, so an unregistered
/// voiced command falls through to chat. Sending a panel anyway would leak a
/// feature the operator switched off.
#[test]
fn premium_is_not_a_command_when_the_system_is_disabled() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    world.cfg.premium.enabled = false;
    drain(&mut rx);

    say(&mut world, ".premium");
    let pkts = drain(&mut rx);
    assert!(
        voiced_html(&pkts).is_none(),
        "no panel when the system is off"
    );
}
