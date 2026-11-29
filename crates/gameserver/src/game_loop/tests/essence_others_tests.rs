//! E12.4c1: the small `ai/others` scripts on the real dist.

use super::*;
use crate::game_loop::quests;
use crate::model::components::combat::{CoreAiDisabled, Immobilized, SeesThroughSilentMove};
use crate::model::components::skills::Buffs;

const ME: i32 = 6601;
const GIRAN: (i32, i32, i32) = (83400, 148600, -3400);

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    (world, rx)
}

fn spawn(world: &mut World, npc_id: i32) -> i32 {
    game_loop::npc::spawn_npc_at(world, npc_id, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0).unwrap()
}

#[test]
fn the_blood_queen_sees_through_silent_move() {
    let (mut world, _rx) = setup();
    let queen = spawn(&mut world, 20142);
    assert!(world.objects.has_component::<SeesThroughSilentMove>(&queen));
    let other = spawn(&mut world, 20120);
    assert!(!world.objects.has_component::<SeesThroughSilentMove>(&other));
}

#[test]
fn a_training_dummy_neither_fights_nor_moves() {
    let (mut world, _rx) = setup();
    let dummy = spawn(&mut world, 22183);
    assert!(world.objects.has_component::<CoreAiDisabled>(&dummy));
    assert!(world.objects.has_component::<Immobilized>(&dummy));
}

/// Nobody can wear transformation 258, so the beast goes back at the first
/// two-second check.
#[test]
fn a_divine_beast_goes_back_without_its_transformation() {
    let (mut world, _rx) = setup();
    let beast =
        game_loop::servitor::summon_servitor(&mut world, ME, 14870, 710, 0, 0, 0).expect("beast");
    assert_eq!(game_loop::servitor::servitor_of(&world, ME), Some(beast));
    advance_world(&mut world, 25);
    assert_eq!(game_loop::servitor::servitor_of(&world, ME), None);
}

fn buff_ids(world: &World) -> Vec<i32> {
    world
        .objects
        .get_component::<Buffs>(&ME)
        .map(|b| b.0.iter().map(|x| x.skill_id).collect())
        .unwrap_or_default()
}

#[test]
fn a_first_login_gets_the_buffs_once() {
    let (mut world, _rx) = setup();
    game_loop::helpers::set_player_var(&mut world, ME, "FIRST_LOGIN_BUFF", "true");
    quests::dispatch::notify_login(&mut world, 1, ME);
    let ids = buff_ids(&world);
    for id in [1204, 1086, 1085] {
        assert!(ids.contains(&id), "buff {id}");
    }
    // Might and Shield are `P` skills in Essence: Java applies them and
    // nothing lands (`addContinuousEffects` is false for a passive).
    for id in [1068, 1040] {
        assert!(!ids.contains(&id), "buff {id} leaves nothing");
    }
    assert!(game_loop::helpers::player_var(&world, ME, "FIRST_LOGIN_BUFF").is_none());

    world
        .objects
        .get_component_mut::<Buffs>(&ME)
        .unwrap()
        .0
        .clear();
    quests::dispatch::notify_login(&mut world, 1, ME);
    assert!(buff_ids(&world).is_empty(), "only the first login");
}

fn wear_mask(world: &mut World, enchant: i32) {
    let obj_id = 0x5100_0001;
    let World { objects, data, .. } = world;
    let inv = objects
        .get_component_mut::<crate::model::inventory::Inventory>(&ME)
        .expect("inventory");
    inv.add_item(&data.item_data, obj_id, 100545, 1);
    inv.equip_item(
        &data.item_data,
        obj_id,
        crate::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    inv.set_enchant_level(obj_id, enchant);
}

/// A titled level-76+ monster hit and killed by a +8 mask wearer brings out
/// the Ghost Fighter, after the wearer.
#[test]
fn a_phantom_mask_calls_a_ghost_knight() {
    let (mut world, _rx) = setup();
    wear_mask(&mut world, 8);
    let npc_id = (76..=90)
        .flat_map(|level| world.data.npc_data.monsters_of_level(level))
        .find(|t| !t.title.is_empty())
        .map(|t| t.id)
        .expect("a titled monster");
    let npc = spawn(&mut world, npc_id);

    // Unmarked: no knight.
    quests::notify_kill(&mut world, ME, npc, npc_id, false);
    assert!(world.npcs_with_id(22900).is_empty());

    quests::notify_attack(&mut world, ME, npc, npc_id, None, false);
    quests::notify_kill(&mut world, ME, npc, npc_id, false);
    let ghosts = world.npcs_with_id(22900).to_vec();
    assert_eq!(ghosts.len(), 1);
    let hate = world
        .objects
        .get_component::<crate::model::npc::AggroList>(&ghosts[0])
        .and_then(|a| a.0.get(&ME).map(|e| e.hate))
        .unwrap_or(0.0);
    assert_eq!(hate, 500.0);
}

// E12.4c2: Atingo and Beoro.

fn hit(world: &mut World, npc: i32, npc_id: i32, damage: i32) {
    world.quest_attack_damage = damage;
    quests::notify_attack(world, ME, npc, npc_id, None, false);
    world.quest_attack_damage = 0;
}

fn set_hp(world: &mut World, npc: i32, ratio: f64) {
    let v = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&npc)
        .unwrap();
    v.cur_hp = f64::from(v.max_hp) * ratio;
}

fn fighting(world: &mut World, npc: i32) {
    world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&npc)
        .unwrap()
        .intention = crate::model::npc::NpcIntention::Attack;
}

fn invul(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&oid)
        .is_some_and(|f| f.invul)
}

/// Ten minutes after load Atingo is out; hit in a fight he calls one
/// invulnerable pet, which his death frees.
#[test]
fn atingo_leaves_a_pet_that_his_death_frees() {
    let (mut world, _rx) = setup();
    quests::dispatch::notify_load(&mut world);
    assert!(world.npcs_with_id(25914).is_empty());
    advance_world(&mut world, 6_010);
    let atingo = world.npcs_with_id(25914).to_vec();
    assert_eq!(atingo.len(), 1);
    let atingo = atingo[0];

    hit(&mut world, atingo, 25914, 10);
    assert_eq!(
        world
            .objects
            .get_component::<crate::model::npc::Npc>(&atingo)
            .unwrap()
            .script_value,
        0,
        "not fighting yet"
    );
    fighting(&mut world, atingo);
    hit(&mut world, atingo, 25914, 10);
    let pet = world
        .objects
        .get_component::<crate::model::npc::Npc>(&atingo)
        .unwrap()
        .script_value;
    assert!(pet > 0);
    let pet_id = game_loop::npc::npc_id_of(&world, pet).unwrap();
    assert!(pet_id == 25924 || crate::scripts::atingo::PETS.contains(&pet_id));
    assert!(invul(&world, pet));
    hit(&mut world, atingo, 25914, 10);
    assert_eq!(
        world.npcs_with_id(25924).len()
            + crate::scripts::atingo::PETS
                .iter()
                .map(|&id| world.npcs_with_id(id).len())
                .sum::<usize>(),
        1,
        "one pet a life"
    );

    world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&atingo)
        .unwrap()
        .dead = true;
    quests::notify_kill(&mut world, ME, atingo, 25914, false);
    assert!(!invul(&world, pet));
}

fn has_roar(world: &World) -> bool {
    world
        .objects
        .get_component::<Buffs>(&ME)
        .is_some_and(|b| b.0.iter().any(|x| x.skill_id == 48469))
}

/// As in Java: any hit on Beoro is healed back and petrifies the player,
/// and Beoro never reaches his 50% turn.
#[test]
fn beoro_heals_every_hit_and_petrifies_the_hitter() {
    let (mut world, _rx) = setup();
    let beoro = spawn(&mut world, 25948);
    set_hp(&mut world, beoro, 0.4);
    let before = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&beoro)
        .unwrap()
        .cur_hp;
    hit(&mut world, beoro, 25948, 1000);
    let after = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&beoro)
        .unwrap()
        .cur_hp;
    assert_eq!(after, before + 1000.0);
    assert!(has_roar(&world));
    assert!(world.npcs_with_id(25949).is_empty(), "no Hermit Beoro");
    assert!(world.npcs_with_id(25950).is_empty(), "no Royda");
    assert!(!world.beoro.transform_attempted);
}

/// A Royda under 70% calls one pet, with hate for the hitter.
#[test]
fn a_hurt_royda_calls_one_pet() {
    let (mut world, _rx) = setup();
    let royda = spawn(&mut world, 25950);
    set_hp(&mut world, royda, 0.8);
    hit(&mut world, royda, 25950, 10);
    let pets = |w: &World| {
        w.npcs_with_id(25951).len()
            + crate::scripts::atingo::PETS
                .iter()
                .map(|&id| w.npcs_with_id(id).len())
                .sum::<usize>()
    };
    assert_eq!(pets(&world), 0);
    set_hp(&mut world, royda, 0.6);
    hit(&mut world, royda, 25950, 10);
    hit(&mut world, royda, 25950, 10);
    assert_eq!(pets(&world), 1);
}

/// A skill cast at Beoro petrifies the caster; one cast near him does not.
#[test]
fn a_skill_at_beoro_petrifies_the_caster() {
    let (mut world, _rx) = setup();
    let beoro = spawn(&mut world, 25948);
    quests::notify_skill_see(&mut world, ME, beoro, 25948, 1177);
    assert!(!has_roar(&world));
    world.quest_skill_see_targets = vec![beoro];
    quests::notify_skill_see(&mut world, ME, beoro, 25948, 1177);
    world.quest_skill_see_targets.clear();
    assert!(has_roar(&world));
}

// E12.4c3: the guards.

/// A town guard whispers one of its three lines and opens no window; a
/// guard listed twice in Java's array (30042) whispers twice.
#[test]
fn a_talking_guard_whispers_a_line() {
    use crate::network::server_packets as sp;
    let (mut world, mut rx) = setup();
    for (npc_id, whispers) in [(30039, 1), (30042, 2)] {
        let guard = spawn(&mut world, npc_id);
        drain(&mut rx);
        assert!(quests::dispatch::notify_first_talk(
            &mut world, 1, ME, guard, npc_id
        ));
        let sent = drain(&mut rx);
        let lines: Vec<Vec<u8>> = [40001, 40002, 40003]
            .iter()
            .map(|&s| sp::npc_say(guard, npc_id, s))
            .collect();
        assert_eq!(
            sent.iter()
                .filter(|p| lines.iter().any(|l| p[..] == l[..]))
                .count(),
            whispers,
            "{npc_id}"
        );
        assert!(!sent.iter().any(|p| p[0] == sp::opcodes::NPC_HTML_MESSAGE));
    }
}

/// A guard stops random walking; only a non-SWORD, non-POLE one is rooted.
#[test]
fn siege_guards_root_all_but_swords_and_poles() {
    use crate::game_loop::npc::spawn_scripts::SpawnActivity;
    let (mut world, _rx) = setup();
    for (npc_id, rooted) in [(35064, false), (35069, false), (35067, true)] {
        let guard = spawn(&mut world, npc_id);
        assert!(
            world
                .objects
                .get_component::<SpawnActivity>(&guard)
                .is_some_and(|a| !a.random_walk),
            "{npc_id} walks"
        );
        assert_eq!(
            world.objects.has_component::<Immobilized>(&guard),
            rooted,
            "{npc_id}"
        );
    }
}

/// A defender of another field who hits a guard drops out of its hate.
#[test]
fn a_siege_guard_stops_hating_a_stranger_defender() {
    let (mut world, _rx) = setup();
    let guard = spawn(&mut world, 35064);
    world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&guard)
        .unwrap()
        .script_value = 1;
    let set_side = |world: &mut World, state: u8, side: i32| {
        let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
        p.siege_state = state;
        p.siege_side = side;
    };
    let hate = |world: &World| {
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&guard)
            .and_then(|a| a.0.get(&ME).map(|i| i.hate))
            .unwrap_or(0.0)
    };
    crate::game_loop::npc::minions::add_hate(&mut world, guard, ME, 100.0);
    set_side(&mut world, 2, 1);
    quests::notify_attack(&mut world, ME, guard, 35064, None, false);
    assert_eq!(hate(&world), 100.0, "this field's defender");
    set_side(&mut world, 2, 3);
    quests::notify_attack(&mut world, ME, guard, 35064, None, false);
    assert_eq!(hate(&world), 0.0, "another field's defender");
}

// --- E12.4c5 -----------------------------------------------------------------

fn script_bypass(world: &mut World, npc: i32, cmd: &str) {
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(npc));
    handle_request_bypass_to_server(world, 1, &bypass_body(cmd));
}

fn html_of(sent: &[Vec<u8>]) -> String {
    sent.iter().filter_map(|p| decode_npc_html(p)).collect()
}

fn my_xy(world: &World) -> (i32, i32) {
    let p = crate::game_loop::space::position::pos_of(world, ME).unwrap();
    (p.0, p.1)
}

fn found_clan(world: &mut World, id: i32) {
    world.clans.insert(id, test_clan(id, ME));
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .clan_id = id;
}

/// Deton at his Field of Massacre post opens that field's page and sends a
/// player to the field; anywhere else he opens nothing.
#[test]
fn deton_ferries_from_his_post_and_says_nothing_elsewhere() {
    let (mut world, mut rx) = setup();
    let post = (183568, -16014, -2700);
    let deton = game_loop::npc::spawn_npc_at(&mut world, 34143, post.0, post.1, post.2, 0).unwrap();
    set_position(&mut world, ME, (post.0 + 50, post.1, post.2));
    drain(&mut rx);
    assert!(quests::dispatch::notify_first_talk(
        &mut world, 1, ME, deton, 34143
    ));
    assert!(html_of(&drain(&mut rx)).contains("toMassacreSouth"));
    script_bypass(&mut world, deton, "Script Deton toMassacreNorth");
    assert_eq!(my_xy(&world), (188337, -25395));

    let elsewhere = spawn(&mut world, 34143);
    set_position(&mut world, ME, GIRAN);
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, elsewhere, 34143);
    assert_eq!(html_of(&drain(&mut rx)), "");
}

/// A device stands locked until a clan takes it; then its clan's kills of
/// Cruma monsters give the Clan Stronghold Effect, a hit is announced once
/// per 5 s, and its death frees the clan.
#[test]
fn a_clan_takes_the_stronghold_device_and_its_kills_pay() {
    use crate::model::components::combat::NotAutoAttackable;
    let (mut world, mut rx) = setup();
    let device = spawn(&mut world, 34156);
    assert!(invul(&world, device));
    assert!(world.objects.has_component::<NotAutoAttackable>(&device));
    assert!(world.objects.has_component::<Immobilized>(&device));
    assert!(!game_loop::combat::target::is_auto_attackable(
        &world, ME, device
    ));
    world.forced_now_millis = Some(1_000_000);

    drain(&mut rx);
    script_bypass(&mut world, device, "Script ClanStrongholdDevice capture");
    assert!(html_of(&drain(&mut rx)).contains("join a clan"));

    found_clan(&mut world, 77);
    script_bypass(&mut world, device, "Script ClanStrongholdDevice capture");
    assert!(html_of(&drain(&mut rx)).contains("fight local monsters"));
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&device)
        .unwrap();
    assert_eq!((npc.script_value, npc.crest_clan_id), (77, 77));
    assert_eq!(npc.title_override.as_deref(), Some("Clan77"));
    assert!(!invul(&world, device), "open to a forced attack");
    script_bypass(&mut world, device, "Script ClanStrongholdDevice capture");
    assert!(html_of(&drain(&mut rx)).contains("has been captured"));

    let porta = spawn(&mut world, 22200);
    quests::notify_kill(&mut world, ME, porta, 22200, false);
    assert!(buff_ids(&world).contains(&48078));

    let name = world
        .objects
        .get_component::<Player>(&ME)
        .unwrap()
        .name
        .clone();
    let shout = crate::network::server_packets::npc_say_param(device, 34156, 1_804_035, &name);
    let shouts = |sent: &[Vec<u8>]| sent.iter().filter(|p| p[..] == shout[..]).count();
    drain(&mut rx);
    quests::notify_attack(&mut world, ME, device, 34156, None, false);
    assert_eq!(shouts(&drain(&mut rx)), 1, "announced");
    quests::notify_attack(&mut world, ME, device, 34156, None, false);
    assert_eq!(shouts(&drain(&mut rx)), 0, "once per 5 s");
    world.forced_now_millis = Some(1_006_000);
    quests::notify_attack(&mut world, ME, device, 34156, None, false);
    assert_eq!(shouts(&drain(&mut rx)), 1);

    quests::notify_kill(&mut world, ME, device, 34156, false);
    assert!(!world.clan_stronghold.current_clan_id.contains_key(&77));
}

const SATURDAY_NOON: i64 = 1_762_603_200_000; // 2025-11-08 12:00 UTC
const TUESDAY_NOON: i64 = SATURDAY_NOON - 4 * 86_400_000;

/// Kerry sells a hall only at the weekend, sends its clan in, and the reset
/// frees it after two weeks.
#[test]
fn kerry_sells_a_provisional_hall_at_the_weekend() {
    use crate::game_loop::upkeep::global_vars;
    let (mut world, mut rx) = setup();
    world.clan_halls.insert(187, hall(187, 0, (0, 0, 0)));
    found_clan(&mut world, 77);
    give_item(&mut world, ME, 0x7300_0001, 57, 60_000_000);
    let kerry = spawn(&mut world, 33359);

    world.forced_now_millis = Some(TUESDAY_NOON);
    drain(&mut rx);
    script_bypass(&mut world, kerry, "Script ProvisionalHalls buy");
    assert!(html_of(&drain(&mut rx)).contains("didn't win"));

    world.forced_now_millis = Some(SATURDAY_NOON);
    script_bypass(&mut world, kerry, "Script ProvisionalHalls buy");
    assert_eq!(global_vars::get_i64(&world, "PCH_OWNER_187", 0), 77);
    assert_eq!(
        global_vars::get_i64(&world, "PCH_TIME_187", 0),
        SATURDAY_NOON - 12 * 3_600_000 + 60_000,
        "00:01 that Saturday"
    );
    assert_eq!(world.clan_halls[&187].owner_id, 77);
    let adena = world
        .objects
        .get_component::<Inventory>(&ME)
        .map_or(0, |i| i.count_of(57));
    assert_eq!(adena, 10_000_000);

    script_bypass(&mut world, kerry, "Script ProvisionalHalls enter");
    assert_eq!(my_xy(&world), (-122200, -116552));
    assert!(game_loop::helpers::player_var(&world, ME, "PCH_RETURN").is_some());

    set_position(&mut world, ME, GIRAN);
    script_bypass(&mut world, kerry, "Script ProvisionalHalls PCH_RESET_187");
    assert_eq!(world.clan_halls[&187].owner_id, 77, "not yet");
    world.forced_now_millis = Some(SATURDAY_NOON + 14 * 86_400_000);
    script_bypass(&mut world, kerry, "Script ProvisionalHalls PCH_RESET_187");
    assert_eq!(world.clan_halls[&187].owner_id, 0);
    assert_eq!(global_vars::get_i64(&world, "PCH_OWNER_187", 0), 0);
}

/// Entering Giran's town zone sends one `ExCastleState` per castle.
#[test]
fn a_castle_town_shows_every_castle_s_side() {
    let (mut world, mut rx) = setup();
    use crate::model::castle::{Castle, CastleSide};
    world.castles = vec![
        Castle {
            side: CastleSide::Light,
            ..castle_row(1, "Gludio")
        },
        Castle {
            side: CastleSide::Dark,
            ..castle_row(2, "Dion")
        },
        castle_row(3, "Giran"),
    ];
    drain(&mut rx);
    quests::dispatch::notify_enter_zone(&mut world, ME, 11020);
    let sent = drain(&mut rx);
    for c in &world.castles {
        let pkt = crate::network::server_packets::ex_castle_state(c.id, c.side);
        assert!(sent.iter().any(|p| p[..] == pkt[..]), "castle {}", c.id);
    }
}

/// The sweep hands an idle guard 999 hate on a player in range, but not on
/// a defender of its own field.
#[test]
fn an_idle_siege_guard_picks_up_a_player_in_range() {
    let (mut world, _rx) = setup();
    quests::dispatch::notify_load(&mut world);
    let guard = spawn(&mut world, 35064);
    let field = world
        .objects
        .get_component::<crate::model::npc::Npc>(&guard)
        .unwrap()
        .script_value;
    let hate = |world: &World| {
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&guard)
            .and_then(|a| a.0.get(&ME).map(|i| i.hate))
            .unwrap_or(0.0)
    };
    {
        let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
        p.siege_state = 2;
        p.siege_side = field;
    }
    advance_world(&mut world, 40);
    assert_eq!(hate(&world), 0.0, "its own field's defender");

    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .siege_state = 0;
    advance_world(&mut world, 31);
    assert_eq!(hate(&world), 999.0);
}

// --- E12.4c6 -----------------------------------------------------------------

/// The castle nearest Giran, owned by clan 77 on `side`.
fn own_nearest_castle(world: &mut World, side: crate::model::castle::CastleSide) -> i32 {
    let castle = world
        .data
        .zone_data
        .nearest_castle_at(GIRAN.0, GIRAN.1, GIRAN.2)
        .unwrap();
    world.castles = vec![crate::model::castle::Castle {
        side,
        ..castle_row(castle, "Giran")
    }];
    found_clan(world, 77);
    world.clans.get_mut(&77).unwrap().castle_id = castle;
    castle
}

/// Away from the dark side a proclaimer whispers, shows the owner's gift and
/// casts Blessing of Light on its button.
#[test]
fn a_proclaimer_shows_the_owner_s_gift_and_blesses() {
    use crate::model::castle::CastleSide;
    let (mut world, mut rx) = setup();
    own_nearest_castle(&mut world, CastleSide::Light);
    let proclaimer = spawn(&mut world, 36611);
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, proclaimer, 36611);
    let sent = drain(&mut rx);
    let whisper = crate::network::server_packets::npc_say_typed(proclaimer, 36611, 2, 1_300_172);
    assert!(sent.iter().any(|p| p[..] == whisper[..]), "whisper");
    let html = html_of(&sent);
    assert!(html.contains("Clan77"), "{html}");
    assert!(html.contains("Giran Castle"));

    script_bypass(&mut world, proclaimer, "Script Proclaimer giveBuff");
    assert!(buff_ids(&world).contains(&19036));
}

/// A player whose clan holds a dark-side castle gets the refusal, and no
/// blessing.
#[test]
fn a_proclaimer_refuses_the_dark_side() {
    use crate::model::castle::CastleSide;
    let (mut world, mut rx) = setup();
    own_nearest_castle(&mut world, CastleSide::Dark);
    let proclaimer = spawn(&mut world, 36611);
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, proclaimer, 36611);
    assert!(html_of(&drain(&mut rx)).contains("forces of darkness"));
    script_bypass(&mut world, proclaimer, "Script Proclaimer giveBuff");
    assert!(html_of(&drain(&mut rx)).contains("forces of darkness"));
    assert!(!buff_ids(&world).contains(&19036));
}

fn set_class(world: &mut World, class_id: i32) {
    let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
    p.class_id = class_id;
    p.base_class_id = class_id;
}

/// Juni wants a coupon and a 4th class, then sends the player into the lab;
/// Hermin there sends them out to Aden.
#[test]
fn juni_checks_the_coupon_and_opens_the_lab() {
    let (mut world, mut rx) = setup();
    let juni = spawn(&mut world, 34152);
    drain(&mut rx);
    script_bypass(
        &mut world,
        juni,
        "Script AdditionalServicesAdvisor teleport_inside",
    );
    assert!(
        html_of(&drain(&mut rx)).contains("Class Change Coupon"),
        "no coupon"
    );

    give_item(&mut world, ME, 0x7300_0001, 103209, 1);
    set_class(&mut world, 0);
    script_bypass(
        &mut world,
        juni,
        "Script AdditionalServicesAdvisor teleport_inside",
    );
    assert!(html_of(&drain(&mut rx)).contains("3rd"), "not a 4th class");

    set_class(&mut world, 88);
    script_bypass(
        &mut world,
        juni,
        "Script AdditionalServicesAdvisor teleport_inside",
    );
    let instance = crate::game_loop::space::instances::instance_of_for_test(&world, ME);
    assert_ne!(instance, 0);
    assert_eq!(world.instances.get(instance).unwrap().template_id, 190);
    assert_eq!(my_xy(&world), (-111378, -116546));

    let hermin = spawn(&mut world, 34153);
    set_position(&mut world, ME, GIRAN);
    script_bypass(
        &mut world,
        hermin,
        "Script AdditionalServicesAdvisor teleport_aden",
    );
    assert_eq!(
        crate::game_loop::space::instances::instance_of_for_test(&world, ME),
        0
    );
    assert_eq!(my_xy(&world), (146856, 25803));
}

/// The gender pages: a one-sex class flips the choice with a message, and
/// `choose_gender_confirm` shows the confirm page like `choose_gender`.
#[test]
fn hermin_holds_the_one_sex_classes_to_their_sex() {
    let (mut world, mut rx) = setup();
    let hermin = spawn(&mut world, 34153);
    drain(&mut rx);
    script_bypass(
        &mut world,
        hermin,
        "Script AdditionalServicesAdvisor choose_class 225",
    );
    let html = html_of(&drain(&mut rx));
    assert!(html.contains("not available"), "{html}");
    assert!(html.contains("choose_gender 225 male"));

    script_bypass(
        &mut world,
        hermin,
        "Script AdditionalServicesAdvisor choose_gender 225 male",
    );
    let html = html_of(&drain(&mut rx));
    assert!(html.contains("confirm_class 225 female"), "{html}");

    script_bypass(
        &mut world,
        hermin,
        "Script AdditionalServicesAdvisor choose_gender_confirm 88 female",
    );
    assert!(html_of(&drain(&mut rx)).contains("confirm_class 88 female"));
}

/// `confirm_class` rebuilds a Duelist as a female Archmage: the coupon goes,
/// the skills go, the SP scrolls, the human mount book and the sealed
/// Dragon Slayer book come, the hair resets, the olympiad record is deleted
/// and the client is sent off.
#[test]
fn hermin_turns_a_duelist_into_an_archmage() {
    let (mut world, _tx, mut db, _l) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let mut rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    set_class(&mut world, 88);
    give_item(&mut world, ME, 0x7300_0001, 103209, 1);
    world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&ME)
        .unwrap()
        .0
        .insert(54231, 1); // Dragon Slayer Appearance
    world.olympiad.nobles.insert(
        ME,
        crate::model::olympiad::NobleStats::fresh(88, "Me".into(), 10),
    );
    {
        let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
        p.hair_style = 3;
        p.is_female = false;
    }
    let hermin = spawn(&mut world, 34153);
    drain(&mut rx);

    script_bypass(
        &mut world,
        hermin,
        "Script AdditionalServicesAdvisor confirm_class 88 male",
    );
    assert_eq!(
        world.objects.get_component::<Player>(&ME).unwrap().class_id,
        88,
        "same class: nothing happens"
    );
    while db.try_recv().is_ok() {}

    script_bypass(
        &mut world,
        hermin,
        "Script AdditionalServicesAdvisor confirm_class 94 female",
    );
    assert!(!world.clients.contains_key(&1), "sent back to log in");
    assert!(!world.olympiad.nobles.contains_key(&ME));
    let mut last = None;
    let mut noble_removed = false;
    while let Ok(cmd) = db.try_recv() {
        match cmd {
            crate::db::DbCommand::StorePlayer { save } => last = Some(save),
            crate::db::DbCommand::RemoveNobleStats { char_id } => noble_removed = char_id == ME,
            _ => {}
        }
    }
    assert!(noble_removed);
    let save = last.expect("a StorePlayer");
    assert_eq!((save.base.class_id, save.base.base_class_id), (94, 94));
    assert_eq!((save.base.sex, save.base.hair_style), (1, 0));
    let count = |id: i32| -> i64 {
        save.items
            .iter()
            .filter(|i| i.item_id == id)
            .map(|i| i.count)
            .sum()
    };
    assert_eq!(count(103209), 0, "coupon spent");
    assert_eq!(count(94829), 50, "SP scrolls");
    assert_eq!(count(90038), 1, "Mount Golden Lion");
    assert_eq!(count(96780), 1, "Dragon Slayer book back");
}

// --- E12.4c7 -----------------------------------------------------------------

/// The premium-window pages in `sent`.
fn premium_pages(sent: &[Vec<u8>]) -> Vec<String> {
    sent.iter()
        .filter(|p| {
            p.len() > 3
                && p[0] == crate::network::server_packets::opcodes::EX
                && i16::from_le_bytes([p[1], p[2]])
                    == crate::network::server_packets::opcodes::EX_PREMIUM_MANAGER_SHOW_HTML
        })
        .filter_map(|p| {
            let mut r = commons::network::PacketReader::new(&p[3..]);
            r.read_i32()?;
            r.read_string()
        })
        .collect()
}

fn bypass(world: &mut World, cmd: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(cmd));
}

fn my_count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&ME)
        .map_or(0, |i| i.count_of(item_id))
}

/// The merchant opens the premium window; its buttons work with no npc, and
/// run twice with the merchant clicked and in range.
#[test]
fn the_dimensional_merchant_answers_from_the_premium_window() {
    let (mut world, mut rx) = setup();
    let merchant = spawn(&mut world, 32478);
    drain(&mut rx);
    quests::dispatch::notify_first_talk(&mut world, 1, ME, merchant, 32478);
    let pages = premium_pages(&drain(&mut rx));
    assert_eq!(pages.len(), 1);
    assert!(pages[0].contains("Script GameAssistant"));

    bypass(&mut world, "Script GameAssistant Chat_Weapons");
    assert_eq!(
        premium_pages(&drain(&mut rx)).len(),
        1,
        "no npc: the listener"
    );

    script_bypass(&mut world, merchant, "Script GameAssistant Chat_Weapons");
    assert_eq!(
        premium_pages(&drain(&mut rx)).len(),
        2,
        "listener and Script link"
    );

    bypass(&mut world, "Script GameAssistant package_withdraw");
    let sm = crate::network::server_packets::system_message_with(
        crate::network::server_packets::sm_ids::YOU_HAVE_NOT_DEPOSITED_ANY_ITEMS_IN_YOUR_WAREHOUSE,
        &[],
    );
    assert!(drain(&mut rx).iter().any(|p| p[..] == sm[..]));
}

/// The first press gives all five marks; the next stops at the first one held.
#[test]
fn the_adventurers_marks_come_all_at_once() {
    let (mut world, mut rx) = setup();
    bypass(&mut world, "Script GameAssistant Take_Adventures_Mark");
    for mark in [91654, 91655, 91656, 91657, 91931] {
        assert_eq!(my_count(&world, mark), 1, "mark {mark}");
    }
    drain(&mut rx);
    bypass(&mut world, "Script GameAssistant Take_Adventures_Mark");
    let sent = drain(&mut rx);
    assert!(!html_of(&sent).is_empty(), "check your inventory");
    assert_eq!(my_count(&world, 91654), 1);
}

/// A coupon buys a cloak; `_2` trades the +2 cloak and two packages for a
/// fresh +2 cloak.
#[test]
fn a_sayha_cloak_trade_keeps_its_enchant() {
    let (mut world, mut rx) = setup();
    bypass(&mut world, "Script GameAssistant exc_white_sayha_cloak");
    assert!(
        premium_pages(&drain(&mut rx))[0].contains("<html"),
        "no coupon"
    );
    give_item(&mut world, ME, 0x7300_0001, 91227, 1);
    bypass(&mut world, "Script GameAssistant exc_white_sayha_cloak");
    assert_eq!(my_count(&world, 91211), 1);
    assert_eq!(my_count(&world, 91227), 0);

    let cloak = world
        .objects
        .get_component::<Inventory>(&ME)
        .unwrap()
        .items()
        .iter()
        .find(|i| i.item_id == 91211)
        .unwrap()
        .object_id;
    world
        .objects
        .get_component_mut::<Inventory>(&ME)
        .unwrap()
        .set_enchant_level(cloak, 2);
    give_item(&mut world, ME, 0x7300_0002, 93303, 1);
    drain(&mut rx);
    bypass(&mut world, "Script GameAssistant exc_white_sayha_cloak_2");
    assert!(
        !premium_pages(&drain(&mut rx)).is_empty(),
        "one package short"
    );

    give_item(&mut world, ME, 0x7300_0003, 93303, 1);
    bypass(&mut world, "Script GameAssistant exc_white_sayha_cloak_2");
    let inv = world.objects.get_component::<Inventory>(&ME).unwrap();
    let cloaks: Vec<_> = inv.items().iter().filter(|i| i.item_id == 91211).collect();
    assert_eq!(cloaks.len(), 1);
    assert_ne!(cloaks[0].object_id, cloak, "a fresh cloak");
    assert_eq!(cloaks[0].enchant_level, 2);
    assert_eq!(inv.count_of(93303), 0);
}
