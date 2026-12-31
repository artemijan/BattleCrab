//! Bosses, their creatures and the areas around them: one rule of one script
//! each, by the original.

use super::freya_line_tests::{feed_kegor, to_the_mine};
use super::*;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::npc::relocate_npc;
use crate::game_loop::space::position::{pos_of, set_position};
use crate::game_loop::testutils::story::{PLAYER, SPOT, give_quest, kill, npc_here, ti_world};
use crate::game_loop::upkeep::global_vars;
use crate::scripts::ai::areas::rune::rune_castle::venom;
use crate::scripts::ai::bosses::kelbim;

const GATEKEEPER: i32 = 35506;

/// With Venom dead the gatekeeper is deleted as he spawns, and stays away —
/// no respawn every 60 s — until the siege's end brings Venom and him back.
#[test]
fn venoms_gatekeeper_stays_away_until_venom_lives() {
    let (mut world, _rx) = ti_world(80);
    world.sieges.insert(8, data::model::siege::Siege::new(8));
    global_vars::set(&mut world, "VenomStatus", &1);
    let line = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .find_map(|(s, t)| {
            t.groups.iter().enumerate().find_map(|(g, grp)| {
                grp.npcs
                    .iter()
                    .position(|d| d.npc_id == GATEKEEPER)
                    .map(|n| (s, g, n))
            })
        })
        .expect("the gatekeeper's spawn line");
    game_loop::npc::spawn::spawn_one(&mut world, line.0, line.1, line.2).expect("spawned");
    advance_world(&mut world, 2);
    assert!(living(&world, GATEKEEPER).is_empty(), "deleted");
    advance_world(&mut world, 700);
    assert!(living(&world, GATEKEEPER).is_empty(), "not back after 70 s");

    venom::on_siege_finish(&mut world, 8);
    assert_eq!(living(&world, GATEKEEPER).len(), 1, "back with Venom");
    advance_world(&mut world, 2);
    assert_eq!(living(&world, GATEKEEPER).len(), 1, "and he stays");
}

/// A summon walking into Apherus' shut prison is sent to town, as a player
/// is; a monster put there stays.
#[test]
fn a_summon_cannot_enter_the_shut_apherus_prison() {
    let (mut world, _rx) = ti_world(92);
    let inside = (213_715, 115_261, -867);
    let summon = npc_here(&mut world, 20_001);
    world.set_summon_owner(summon, servitor_of(PLAYER));
    relocate_npc(&mut world, summon, inside.0, inside.1, inside.2, 0);
    assert_ne!(at(&world, summon), inside, "sent to town");

    let monster = npc_here(&mut world, 20_001);
    relocate_npc(&mut world, monster, inside.0, inside.1, inside.2, 0);
    // teleToLocation's z + 5.
    assert_eq!(
        pos_of(&world, monster),
        Some((inside.0, inside.1, inside.2 + 5))
    );
}

/// Any creature on a Seed of Annihilation way goes to its end, not only a
/// player.
#[test]
fn a_monster_on_a_seed_of_annihilation_way_goes_to_its_end() {
    let (mut world, _rx) = ti_world(85);
    let monster = npc_here(&mut world, 20_001);
    relocate_npc(&mut world, monster, -182_488, 186_655, -10_550, 0);
    assert_eq!(pos_of(&world, monster), Some((-213_175, 182_648, -10_987)));
}

/// The fire going out sends every idle squad leader within 600 home, at
/// the fire or not, and leaves their sleep/eat sign up. One who is fighting,
/// or further away, does not mind it.
#[test]
fn a_campfire_going_out_sends_every_idle_leader_home() {
    let (mut world, _rx) = ti_world(85);
    let fire = npc_here(&mut world, 18_927);
    let mut leader_at = |x: i32| {
        let oid = game_loop::npc::spawn::spawn_npc_at(&mut world, 22_786, x, SPOT.1, SPOT.2, 0)
            .expect("spawned");
        let n = world.comp_mut::<data::model::npc::Npc>(oid);
        n.display_effect = 2;
        n.vars.insert("dines".to_string(), 1);
        oid
    };
    let idle = leader_at(SPOT.0 + 250);
    let busy = leader_at(SPOT.0 - 200);
    let far = leader_at(SPOT.0 + 900);
    // Off his post by 100, so that home is somewhere to go.
    relocate_npc(&mut world, idle, SPOT.0 + 350, SPOT.1, SPOT.2, 0);
    // The fire's first beat, 1 s after its spawn: 30 s + 0, then 1 of 2 or 4
    // — it goes out. The rolls are pinned for that tick alone.
    advance_world(&mut world, 9);
    world.comp_mut::<NpcAi>(busy).intention = NpcIntention::Attack;
    world.force_rolls([0, 1]);
    advance_world(&mut world, 1);
    world.clear_forced_rolls();
    assert!(!is_dead(&world, fire));
    let dines = |oid: i32| {
        let n = world.comp::<data::model::npc::Npc>(oid);
        (n.vars.get("dines").copied().unwrap_or(0), n.display_effect)
    };
    assert_eq!(dines(idle), (0, 2), "not dining; the sign stays up");
    assert_eq!(dines(busy).0, 1, "the fighting one is left alone");
    assert_eq!(dines(far).0, 1, "and so is the one beyond 600");

    // Three seconds later he walks back to his post.
    advance_world(&mut world, 31);
    let walk = world.objects.get_component::<Movement>(&idle);
    assert_eq!(
        walk.map(|m| (m.0.dest_x, m.0.dest_y)),
        Some((SPOT.0 + 250, SPOT.1)),
        "on his way home"
    );
}

/// A clan dissolving leaves the castle sieges it signed up for.
#[test]
fn a_dissolved_clan_leaves_its_siege_registrations() {
    let (mut world, _db, _l) = combat_test_world();
    world.clans.insert(10, test_clan(10, 100));
    let mut siege = data::model::siege::Siege::new(3);
    siege.add_clan(10, data::model::siege::SiegeClanType::Attacker);
    world.sieges.insert(3, siege);

    crate::game_loop::clans::destroy_clan(&mut world, 10);

    assert!(!world.sieges[&3].is_registered(10));
}

/// 571–573: a kill below the count sends the NPC log list
/// (`sendNpcLogList(killer)`).
#[test]
fn a_field_raid_kill_below_the_count_sends_the_npc_log() {
    const Q571: &str = "Q00571_SpecialMissionProofOfUnityFieldRaid";
    let (mut world, mut rx) = ti_world(86);
    give_quest(&mut world, PLAYER, Q571, "1");
    drain(&mut rx);
    kill(&mut world, 25944);
    let window = server_packets::opcodes::EX_QUEST_NPC_LOG_LIST;
    assert!(drain(&mut rx).iter().any(|p| is_ex(p, window)));
}

/// `MithrilMine` "BUFF": re-armed whatever Kegor's script value.
#[test]
fn kegors_blessing_timer_keeps_running_out_of_the_fight() {
    let (mut world, _rx) = ti_world(82);
    to_the_mine(&mut world);
    let kegor = feed_kegor(&mut world);
    world.comp_mut::<model::npc::Npc>(kegor).script_value = 0;
    advance_ticks(&mut world, 40);
    assert!(has_script_timer(&world, "MithrilMine", "BUFF", kegor));
}

/// Maguen `DIST_CHECK_TIMER`: once `IS_NEAR_PLAYER` is set, the check only
/// re-arms; the colours do not start again.
#[test]
fn a_maguen_already_near_does_not_start_its_colours_again() {
    let (mut world, _rx) = ti_world(85);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let nemo = npc_here(&mut world, 32735);
    event(&mut world, nemo, "Nemo", "giveCollector");
    event(&mut world, nemo, "Nemo", "summonMaguen");
    let maguen = world.npcs_with_id(18839)[0];
    world
        .comp_mut::<model::npc::Npc>(maguen)
        .vars
        .insert("IS_NEAR_PLAYER".to_string(), 1);
    let (x, y, z) = pos_of(&world, PLAYER).unwrap();
    relocate_npc(&mut world, maguen, x + 20, y, z, 0);
    advance_ticks(&mut world, 15);
    assert!(has_script_timer(&world, "Maguen", "DISTANCE", maguen));
    assert!(!has_script_timer(&world, "Maguen", "COLOUR 1", maguen));
}

/// Kelbim's way opens at boot without the earthquake; his `unlock_kelbim`
/// timer brings it.
#[test]
fn kelbim_quakes_only_by_his_timer() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    drain(&mut rx);
    kelbim::reset(&mut world, false);
    assert!(
        !drain(&mut rx).iter().any(|p| p[0] == 0xD3),
        "boot: no quake"
    );
    kelbim::reset(&mut world, true);
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == 0xD3),
        "timer: the quake"
    );
}

/// A refused mercenary ticket clicked again is "no target change":
/// `ValidateLocation(item)`, and only then.
#[test]
fn a_refused_ticket_clicked_again_validates_its_place() {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};
    const OID: i32 = 9400;
    let field = (116_400, 145_600, -2_564);
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.zone_data = data::zone_data::ZoneData::load_from(data::DIST_GAME).into();
    world.data.castle_siege_guards.insert_for_test(57, 3);
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, OID, 0);
    set_position(&mut world, OID, field);
    let (x, y, z) = (field.0 + 50, field.1, field.2);
    let item = spawn_ground_item(&mut world, 57, 1, 0, x, y, z, 0, DropSource::Npc);
    assert_eq!(world.data.zone_data.siege_castle_at(x, y, z), Some(3));
    let at = *world.position(item);
    let validate = server_packets::validate_location(item, at.x, at.y, at.z, at.heading);
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(item, 0));
    let first = drain(&mut rx);
    assert!(has_sm(
        &first,
        server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_CANCEL_MERCENARY_POSITIONING
    ));
    assert!(!first.contains(&validate), "a new target says nothing");

    handle_action(&mut world, 1, &action_body(item, 0));
    assert!(drain(&mut rx).contains(&validate), "the same one again");
}
