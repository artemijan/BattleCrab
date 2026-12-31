//! Emperor Helios at his throne, Kekropus, and quest 10859.

use super::*;
use crate::game_loop::helpers::in_zone;
use crate::game_loop::npc::bosses::grand_boss;
use crate::game_loop::npc::bosses::grand_boss::{HELIOS, HELIOS_THRONE as THRONE};
use crate::game_loop::npc::death::npc_do_die;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{
    PLAYER, RAID, SPOT, appear, casts, give_quest, open_chat, page_after, raid_before, strike,
};
use commons::number::ToNumber;
use data::model::components::player::AdminFlags;

const KEKROPUS: i32 = 34222;
const FIRST: i32 = 29303;
const SECOND: i32 = 29304;
const LEOPOLD: i32 = 29306;
const RED: i32 = 29307;
const BLUE: i32 = 29308;
const ORIGINS: [i32; 2] = [29309, 29310];
const ESCORT: [i32; 4] = [29311, 29312, 29313, 29314];
const MIMILLION: i32 = 29315;
const MIMILLUS: i32 = 29316;
const RAGE: i32 = 16625;
const PRANARACH: i32 = 16624;
const AUDIENCE: i32 = 16613;
const ENTRANCE: (i32, i32) = (79_313, 153_617);
const PLACE: (i32, i32, i32) = (92_771, 161_909, 3494);
const Q10859: &str = "Q10859_OwnTheEarthAndTheHeavens";

pub(super) fn superion() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    raid_before(KEKROPUS, HELIOS, 102, |c| c.helios_min_players = 14)
}

fn helios_status(world: &World) -> i32 {
    grand_boss::status(world, HELIOS).unwrap()
}

fn to_throne(world: &mut World) {
    let (x, y, z) = PLACE;
    for (i, member) in RAID.into_iter().enumerate() {
        let at = (x - 700, y - 60 * i.to_i32(), z);
        stand(world, member, at);
    }
}

/// Up with Kekropus's help, and ten minutes later before Helios.
pub(super) fn begin(world: &mut World, kekropus: i32) -> i32 {
    event(world, kekropus, "Kekropus", "helios");
    appear(world);
    assert_eq!(helios_status(world), 1);
    for member in RAID {
        let (x, y, _) = pos_of(world, member).unwrap();
        let off = f64::from(x - ENTRANCE.0).hypot(f64::from(y - ENTRANCE.1));
        assert!(off < 300.0, "{off}");
    }
    pass(world, 590);
    commons::assert_empty!(living(world, FIRST));
    to_throne(world);
    pass(world, 12);
    assert_eq!(helios_status(world), 2);
    living(world, FIRST)[0]
}

/// This form falls, whatever killed it, and the next takes the throne.
fn next_form(world: &mut World, boss: i32, next: i32) -> i32 {
    npc_do_die(world, boss, 0);
    pass(world, 1);
    assert!(pos_of(world, boss).is_none(), "his old form is gone");
    assert_eq!(helios_status(world), 2);
    pass(world, 15);
    living(world, next)[0]
}

/// None of his court does anything on its own.
pub(super) fn hold_court(world: &mut World) {
    for npc in ESCORT.into_iter().chain([MIMILLION, MIMILLUS]) {
        for oid in living(world, npc) {
            let still = data::model::components::combat::CoreAiDisabled;
            world.objects.add_components(&oid, still);
        }
    }
}

/// `ask` gets the raid in only from the leader of its command channel, which the
/// player is again afterwards.
#[track_caller]
pub(super) fn assert_led_by_its_leader(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    ask: impl FnOnce(&mut World),
) {
    world.command_channels.get_mut(&1).unwrap().leader = RAID[7];
    let page = page_after(world, rx, ask);
    assert!(page.contains("Association Leader"), "{page}");
    world.command_channels.get_mut(&1).unwrap().leader = PLAYER;
}

/// While `boss` is in each of the statuses of `busy`, `ask` is answered with
/// the words beside it. The boss waits again afterwards.
#[track_caller]
pub(super) fn assert_shut_while_busy(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    boss: i32,
    busy: &[(i32, &str)],
    ask: impl Fn(&mut World),
) {
    for &(status, words) in busy {
        grand_boss::set_status(world, boss, status);
        let page = page_after(world, rx, &ask);
        assert!(page.contains(words), "status {status}: {page}");
    }
    grand_boss::set_status(world, boss, 0);
}

#[test]
fn kekropus_lets_a_raid_up() {
    let (mut world, mut rx, kekropus) = superion();
    let ask = |w: &mut World| event(w, kekropus, "Kekropus", "helios");
    open_chat(&mut world, kekropus);
    assert!(any_html(&mut rx).contains("Script Kekropus helios"));
    world.cfg.grand_boss.helios_min_players = 15;
    assert!(
        page_after(&mut world, &mut rx, ask).contains("at least 15 of your comrades with Lv. 99")
    );
    world.cfg.grand_boss.helios_min_players = 14;
    set_level(&mut world, RAID[9], 98);
    assert!(page_after(&mut world, &mut rx, ask).contains("at least 14"));
    set_level(&mut world, RAID[9], 99);
    assert_led_by_its_leader(&mut world, &mut rx, ask);
    let busy = [(2, "impossible to enter"), (3, "too late")];
    assert_shut_while_busy(&mut world, &mut rx, HELIOS, &busy, ask);

    event(&mut world, kekropus, "Kekropus", "teleport");
    let (x, y, _) = pos_of(&world, PLAYER).unwrap();
    assert_eq!((x, y), (79_827, 152_588));
    assert_eq!(helios_status(&world), 0);
    set_position(&mut world, PLAYER, SPOT);
    begin(&mut world, kekropus);
    for npc in ESCORT {
        assert_eq!(living(&world, npc).len(), 5);
    }
}

#[test]
fn helios_falls_in_three_forms() {
    let (mut world, mut rx, kekropus) = superion();
    give_quest(&mut world, PLAYER, Q10859, "1");
    let first = begin(&mut world, kekropus);
    hold_court(&mut world);
    drain(&mut rx);
    strike(&mut world, first, 0.9);
    assert!(says(&drain(&mut rx), 2_222_001));
    assert!(!has_buff(&world, first, RAGE) && !has_buff(&world, PLAYER, AUDIENCE));
    pass(&mut world, 7);
    assert!(has_buff(&world, PLAYER, AUDIENCE));
    strike(&mut world, first, 0.49);
    assert!(has_buff(&world, first, RAGE));

    let second = next_form(&mut world, first, SECOND);
    hold_court(&mut world);
    assert_eq!(living(&world, ESCORT[0]).len(), 10);
    strike(&mut world, second, 0.9);
    assert!(has_buff(&world, second, RAGE));
    pass(&mut world, 10);
    let (blue, red) = (living(&world, BLUE)[0], living(&world, RED)[0]);
    let invul = |oid: i32| world.comp::<AdminFlags>(oid).invul;
    assert!(invul(blue) && invul(red));
    commons::assert_empty!(living(&world, MIMILLUS));
    pass(&mut world, 10);
    hold_court(&mut world);
    let (mimillion, mimillus) = (living(&world, MIMILLION)[0], living(&world, MIMILLUS)[0]);
    commons::assert_empty!(living(&world, LEOPOLD));
    assert!(casts(&mut world, red, None, 15).contains(&16617));
    let leopold = living(&world, LEOPOLD)[0];
    let at = pos_of(&world, leopold);
    assert_ne!(casts(&mut world, leopold, None, 60), [] as [i32; 0]);
    assert_eq!(pos_of(&world, leopold), at, "F240: it does not wander");
    // His watchman's death takes a spear away, and nobody speaks of it again.
    drain(&mut rx);
    npc_do_die(&mut world, mimillus, 0);
    assert!(says(&drain(&mut rx), 2_222_010));
    assert!(living(&world, BLUE).is_empty() && living(&world, RED) == [red]);
    pass(&mut world, 125);
    let out = drain(&mut rx);
    assert!(says(&out, 2_222_012) && !says(&out, 2_222_013), "F240");

    let third = next_form(&mut world, second, HELIOS);
    assert!(living(&world, LEOPOLD).is_empty(), "a cannon to each form");
    npc_do_die(&mut world, mimillion, 0);
    commons::assert_empty!(living(&world, RED));
    strike(&mut world, third, 0.9);
    commons::assert_empty!(living(&world, ORIGINS[0]));
    strike(&mut world, third, 0.79);
    for origin in ORIGINS {
        assert_eq!(living(&world, origin).len(), 1);
    }
    strike(&mut world, third, 0.49);
    pass(&mut world, 7);
    assert!(has_buff(&world, third, PRANARACH));
    pass(&mut world, 5);
    assert_eq!(living(&world, LEOPOLD).len(), 1);
    // Nothing gets through the shield, until it is dissolved.
    let hurt = |world: &mut World| {
        let before = hp(world, third);
        combat::npc_receive_damage(world, third, PLAYER, 100_000.0, combat::DamageHit::SKILL);
        before - hp(world, third)
    };
    assert!(hurt(&mut world) < 1.0);
    let dissolver = world.data.skill_data.get(16626, 1).cloned().unwrap();
    crate::game_loop::skills::effects::apply_skill_effects(&mut world, PLAYER, third, &dissolver);
    assert!(!has_buff(&world, third, PRANARACH));
    assert!(hurt(&mut world) > 1000.0);

    npc_do_die(&mut world, third, PLAYER);
    assert_eq!(helios_status(&world), 3);
    assert!(world.helios.is_none());
    assert_eq!(quest_cond(&world, PLAYER, Q10859), Some(2));
    pass(&mut world, 60);
    for npc in ESCORT.into_iter().chain(ORIGINS).chain([LEOPOLD, FIRST]) {
        assert!(living(&world, npc).is_empty(), "{npc}");
    }
    assert!(world.grand_bosses[&HELIOS].respawn_time > commons::util::now_millis());
}

#[test]
fn the_five_hours_end_in_any_form() {
    let (mut world, _rx, kekropus) = superion();
    let first = begin(&mut world, kekropus);
    let second = next_form(&mut world, first, SECOND);
    strike(&mut world, second, 0.9);
    let third = next_form(&mut world, second, HELIOS);
    strike(&mut world, third, 0.4);
    // Nobody to fight on while the hours run.
    for member in RAID {
        stand(&mut world, member, SPOT);
    }
    let timers = world.script_timers.len();
    world.script_timers.cancel("Helios", "resetRaid");
    assert_eq!(world.script_timers.len(), timers - 1, "F240: still running");
    set_position(&mut world, RAID[1], PLACE);
    game_loop::quests::timers::add(&mut world, "Helios", "resetRaid", 1000, 0, 0, false);
    pass(&mut world, 2);
    appear(&mut world);
    assert_eq!(helios_status(&world), 0);
    assert!(world.helios.is_none() && living(&world, HELIOS).is_empty());
    let zone = world.data.zone_data.by_id(THRONE).unwrap();
    assert!(!in_zone(&world, RAID[1], zone));
    // The next raid has the whole of it again.
    for member in RAID {
        set_position(&mut world, member, SPOT);
    }
    let mut boss = begin(&mut world, kekropus);
    strike(&mut world, boss, 0.4);
    assert!(has_buff(&world, boss, RAGE), "F240");
    for next in [SECOND, HELIOS] {
        boss = next_form(&mut world, boss, next);
    }
    strike(&mut world, boss, 0.79);
    assert_eq!(living(&world, ORIGINS[0]).len(), 1, "F240");
}

#[test]
fn he_strikes_at_who_threatens_him() {
    let (mut world, _rx, kekropus) = superion();
    let mut boss = begin(&mut world, kekropus);
    let blows: [&[i32]; 3] = [
        &[16609, 16610, 16611],
        &[16612, 16614, 16615],
        &[16616, 16621, 16622, 16623],
    ];
    for (form, blows) in blows.into_iter().enumerate() {
        hold_court(&mut world);
        let mut seen = Vec::new();
        for _ in 0..12 {
            let casting = |world: &World| {
                let cast = world
                    .objects
                    .get_component::<data::model::components::combat::Casting>(&boss);
                cast.map(|c| c.0.skill_id)
            };
            let before = casting(&world);
            strike(&mut world, boss, 0.9);
            if before.is_none() {
                seen.extend(casting(&world));
            }
            seen.extend(casts(&mut world, boss, None, 5));
        }
        assert!(seen.len() > 3, "{form}: {seen:?}");
        assert!(seen.iter().all(|s| blows.contains(s)), "{form}: {seen:?}");
        if let Some(&next) = [SECOND, HELIOS].get(form) {
            boss = next_form(&mut world, boss, next);
        }
    }
}
