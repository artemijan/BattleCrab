//! Ertheia's newbie chain, first half: 10732–10739 and the Faeron Training
//! Grounds (251, 252), on the real templates and htmls.

use super::*;

pub(super) const PLAYER: i32 = 7501;
const SPOT: (i32, i32, i32) = (-80000, 249000, -3300);
pub(super) const ERTHEIA: i32 = 6;
pub(super) const ERTHEIA_FIGHTER: i32 = 182;
const ERTHEIA_WIZARD: i32 = 183;

const NAVARI: i32 = 33931;
const GERETH: i32 = 33932;
const DIA: i32 = 34005;
const KATALIN: i32 = 33943;
const AYANTHE: i32 = 33942;
const GUIDE: i32 = 33950;
const DUMMY: i32 = 19546;
const AYANTHE_2: i32 = 33944;
const FLOATO: i32 = 27526;
const FLOATO2: i32 = 27531;
const RATEL: i32 = 27527;
const GRAKON: i32 = 33947;
const EVNA: i32 = 33935;
const DENYA: i32 = 33934;
const PELU: i32 = 33936;
const CERI: i32 = 33937;
const SIVANTHE: i32 = 33951;

const Q10732: &str = "Q10732_AForeignLand";
const Q10733: &str = "Q10733_TheTestForSurvival";
const Q10734: &str = "Q10734_DoOrDie";
const Q10735: &str = "Q10735_ASpecialPower";
const Q10736: &str = "Q10736_ASpecialPower";
const Q10737: &str = "Q10737_GrakonsWarehouse";
const Q10738: &str = "Q10738_AnInnerBeauty";
const Q10739: &str = "Q10739_SupplyAndDemand";

const RECOMMENDATION: i32 = 39519;
const SPIRITSHOTS: i32 = 2509;
const SOULSHOTS: i32 = 1835;
const STAFF: i32 = 7816;
const FISTS: i32 = 7819;
const SUPPORT_BOX: i32 = 39520;
const WEAPON_BOX: i32 = 39522;
const ACCESSORY_BOX: i32 = 39525;
const EARRING: i32 = 112;

pub(super) fn ertheia_world(level: i32, class_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level_race_class(&mut world, PLAYER, level, ERTHEIA, class_id);
    (world, rx)
}

pub(super) fn npc_here(world: &mut World, npc_id: i32) -> i32 {
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    game_loop::npc::spawn::spawn_npc_at(world, npc_id, p.x + 50, p.y, p.z, 0).expect("spawned")
}

pub(super) fn complete(world: &mut World, quest: &str) {
    let qs = world
        .objects
        .get_component_mut::<model::components::social::Quests>(&PLAYER)
        .unwrap();
    qs.0.entry(quest.to_string()).or_default().state = model::quest::state::COMPLETED;
}

fn quest_started(world: &World, quest: &str) -> bool {
    world
        .objects
        .get_component::<model::components::social::Quests>(&PLAYER)
        .and_then(|q| q.0.get(quest))
        .is_some_and(|q| q.is_started())
}

/// Next to `npc`, by a real teleport (the region cell follows).
fn stand_by(world: &mut World, npc: i32) {
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    crate::game_loop::death::teleport_player(world, PLAYER, p.x + 30, p.y, p.z);
}

fn instance_npcs(world: &World, id: i32, npc_id: i32) -> Vec<i32> {
    world
        .instances
        .get(id)
        .unwrap()
        .npcs
        .iter()
        .copied()
        .filter(|&o| {
            game_loop::npc::npc_id_of(world, o) == Some(npc_id)
                && world
                    .objects
                    .get_component::<Vitals>(&o)
                    .is_some_and(|v| !v.dead)
        })
        .collect()
}

/// Navari to Gereth, Gereth's recommendation (once — F85) through Dia to
/// Ayanthe for a wizard; a human never sees any of it.
#[test]
fn q10732_and_q10733_lead_a_wizard_to_ayanthe() {
    let (mut world, mut rx) = ertheia_world(1, ERTHEIA_WIZARD);
    let navari = npc_here(&mut world, NAVARI);
    let gereth = npc_here(&mut world, GERETH);
    let dia = npc_here(&mut world, DIA);
    let ayanthe = npc_here(&mut world, AYANTHE);

    talk(&mut world, navari, Q10732);
    assert!(any_html(&mut rx).contains("33931-02.htm"));
    event(&mut world, navari, Q10732, "33931-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10732), Some(1));
    event(&mut world, gereth, Q10732, "33932-02.html");
    assert!(quest_completed(&world, PLAYER, Q10732));

    talk(&mut world, gereth, Q10733);
    drain(&mut rx);
    event(&mut world, gereth, Q10733, "33932-02.htm");
    event(&mut world, gereth, Q10733, "33932-02.htm");
    assert_eq!(
        item_count(&world, PLAYER, RECOMMENDATION),
        1,
        "F85: one recommendation"
    );
    event(&mut world, dia, Q10733, "34005-03.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10733),
        Some(3),
        "a wizard goes to Ayanthe"
    );
    event(&mut world, ayanthe, Q10733, "33942-02.html");
    assert!(quest_completed(&world, PLAYER, Q10733));
    assert_eq!(
        item_count(&world, PLAYER, RECOMMENDATION),
        0,
        "quest item gone"
    );

    // Another race: the quest is not offered.
    let (mut world, _rx) = ertheia_world(1, ERTHEIA_WIZARD);
    set_level_race(&mut world, PLAYER, 1, 0);
    let navari = npc_here(&mut world, NAVARI);
    talk(&mut world, navari, Q10732);
    event(&mut world, navari, Q10732, "33931-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10732), None);
}

/// A fighter's Do Or Die: conds 1, 3, 5, 6, 8; the guide's buffs; F82 (the
/// start button checks the restrictions) and F83 (`other_buffs` only at the
/// guide's step), F86 (all eight buffs land).
#[test]
fn q10734_fighter_beats_two_dummies() {
    let (mut world, _rx) = ertheia_world(2, ERTHEIA_FIGHTER);
    let katalin = npc_here(&mut world, KATALIN);
    let guide = npc_here(&mut world, GUIDE);

    talk(&mut world, katalin, Q10734);
    event(&mut world, katalin, Q10734, "33943-03.htm");
    assert!(!quest_started(&world, Q10734), "F82: Q10733 not done");

    complete(&mut world, Q10733);
    talk(&mut world, katalin, Q10734);
    event(&mut world, katalin, Q10734, "33943-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10734), Some(1));

    let before = all_buff_ids(&world, PLAYER).len();
    event(&mut world, guide, Q10734, "other_buffs");
    assert_eq!(
        all_buff_ids(&world, PLAYER).len(),
        before,
        "F83: not at cond 1"
    );

    let dummy = npc_here(&mut world, DUMMY);
    game_loop::npc::death::npc_do_die(&mut world, dummy, PLAYER);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10734),
        Some(3),
        "a fighter skips 2"
    );
    talk(&mut world, katalin, Q10734);
    assert_eq!(quest_cond(&world, PLAYER, Q10734), Some(5));

    event(&mut world, guide, Q10734, "buffs");
    assert_eq!(quest_cond(&world, PLAYER, Q10734), Some(6));
    advance_world(&mut world, 50);
    let buffs = all_buff_ids(&world, PLAYER);
    for id in [15642, 15645, 15643, 15644, 15651, 15652, 15653] {
        assert!(buffs.contains(&id), "F86: every melody: {buffs:?}");
    }
    assert!(buffs.contains(&15649), "the warrior's harmony: {buffs:?}");
    assert!(!buffs.contains(&15650));

    let dummy = npc_here(&mut world, DUMMY);
    game_loop::npc::death::npc_do_die(&mut world, dummy, PLAYER);
    assert_eq!(quest_cond(&world, PLAYER, Q10734), Some(8));
    talk(&mut world, katalin, Q10734);
    assert!(quest_completed(&world, PLAYER, Q10734));
}

/// The wizard's training grounds: Floatos, shots, more Floatos, Ratels and
/// Ayanthe's reward. Leaving at cond 4 and coming back finds the stage's
/// pair respawned (F84).
#[test]
fn q10735_runs_the_faeron_training_grounds() {
    let (mut world, mut rx) = ertheia_world(5, ERTHEIA_WIZARD);
    complete(&mut world, Q10734);
    let ayanthe = npc_here(&mut world, AYANTHE);
    talk(&mut world, ayanthe, Q10735);
    assert!(any_html(&mut rx).contains("33942-02.htm"));
    event(&mut world, ayanthe, Q10735, "33942-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(1));

    let enter = |world: &mut World| {
        event(world, ayanthe, "FaeronTrainingGrounds1", "enter_instance");
        let id = world
            .instances
            .allowed_instance_of(PLAYER)
            .expect("entered");
        let teacher = instance_npcs(world, id, AYANTHE_2)[0];
        stand_by(world, teacher);
        (id, teacher)
    };
    let (id, teacher) = enter(&mut world);
    assert!(
        instance_npcs(&world, id, FLOATO).is_empty(),
        "not before the talk"
    );
    talk(&mut world, teacher, "FaeronTrainingGrounds1");
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(2));
    let floatos = instance_npcs(&world, id, FLOATO);
    assert_eq!(floatos.len(), 2);
    for f in floatos {
        game_loop::npc::death::npc_do_die(&mut world, f, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(3));
    assert_eq!(quest_var_int(&world, PLAYER, Q10735, "memoStateEx0"), 0);

    talk(&mut world, teacher, "FaeronTrainingGrounds1");
    assert_eq!(item_count(&world, PLAYER, SPIRITSHOTS), 150);
    talk(&mut world, teacher, "FaeronTrainingGrounds1");
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(4));
    assert_eq!(item_count(&world, PLAYER, SPIRITSHOTS), 150, "shots once");
    assert_eq!(instance_npcs(&world, id, FLOATO2).len(), 2);

    // Leave mid-stage; the new instance has no Floatos until the talk.
    event(
        &mut world,
        teacher,
        "FaeronTrainingGrounds1",
        "exit_instance",
    );
    advance_world(&mut world, 10);
    let ayanthe_pos = *world.objects.get_component::<Position>(&ayanthe).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (ayanthe_pos.x + 30, ayanthe_pos.y, ayanthe_pos.z);
    let (id, teacher) = enter(&mut world);
    assert!(instance_npcs(&world, id, FLOATO2).is_empty());
    talk(&mut world, teacher, "FaeronTrainingGrounds1");
    let floatos = instance_npcs(&world, id, FLOATO2);
    assert_eq!(floatos.len(), 2, "F84: the stage's pair is back");
    talk(&mut world, teacher, "FaeronTrainingGrounds1");
    assert_eq!(instance_npcs(&world, id, FLOATO2).len(), 2, "not twice");
    for f in floatos {
        game_loop::npc::death::npc_do_die(&mut world, f, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(5));

    event(
        &mut world,
        teacher,
        "FaeronTrainingGrounds1",
        "33944-07.html",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(6));
    for r in instance_npcs(&world, id, RATEL) {
        game_loop::npc::death::npc_do_die(&mut world, r, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(7));

    // "Talk to Ayanthe to leave the training grounds": her `exit_instance`
    // takes the player out before the report outside.
    event(
        &mut world,
        teacher,
        "FaeronTrainingGrounds1",
        "exit_instance",
    );
    stand_by(&mut world, ayanthe);
    talk(&mut world, ayanthe, Q10735);
    assert!(quest_completed(&world, PLAYER, Q10735));
    assert_eq!(item_count(&world, PLAYER, SPIRITSHOTS), 650);

    // Q10736 is the fighter's; a wizard is not offered it.
    let katalin = npc_here(&mut world, KATALIN);
    talk(&mut world, katalin, Q10736);
    event(&mut world, katalin, Q10736, "33943-02.htm");
    assert!(!quest_started(&world, Q10736));
    let _ = SOULSHOTS;
}

/// A fighter's 10737–10739: the support box (once — F82) to Grakon for
/// fists, the note to Evna, the four boxes and Sivanthe's gear.
#[test]
fn q10737_to_q10739_equip_a_fighter() {
    let (mut world, _rx) = ertheia_world(6, ERTHEIA_FIGHTER);
    complete(&mut world, Q10736);
    let katalin = npc_here(&mut world, KATALIN);
    let grakon = npc_here(&mut world, GRAKON);
    let evna = npc_here(&mut world, EVNA);

    talk(&mut world, katalin, Q10737);
    event(&mut world, katalin, Q10737, "33943-03.htm");
    event(&mut world, katalin, Q10737, "33943-03.htm");
    assert_eq!(item_count(&world, PLAYER, SUPPORT_BOX), 1, "F82: one box");
    event(&mut world, grakon, Q10737, "33947-05.html");
    assert!(quest_completed(&world, PLAYER, Q10737));
    assert_eq!(item_count(&world, PLAYER, FISTS), 1);
    assert_eq!(item_count(&world, PLAYER, STAFF), 0);
    assert_eq!(item_count(&world, PLAYER, SUPPORT_BOX), 0);

    set_level_race_class(&mut world, PLAYER, 6, ERTHEIA, ERTHEIA_FIGHTER);
    talk(&mut world, grakon, Q10738);
    event(&mut world, grakon, Q10738, "33947-04.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10738), Some(1));
    event(&mut world, evna, Q10738, "33935-03.html");
    assert!(quest_completed(&world, PLAYER, Q10738));

    set_level_race_class(&mut world, PLAYER, 6, ERTHEIA, ERTHEIA_FIGHTER);
    talk(&mut world, evna, Q10739);
    event(&mut world, evna, Q10739, "33935-03.htm");
    event(&mut world, evna, Q10739, "33935-03.htm");
    assert_eq!(item_count(&world, PLAYER, WEAPON_BOX), 1, "F85: one box");
    let pelu = npc_here(&mut world, PELU);
    event(&mut world, pelu, Q10739, "33936-02.html");
    assert_eq!(
        quest_cond(&world, PLAYER, Q10739),
        Some(1),
        "Pelu waits for Denya"
    );
    for (npc, ev, cond) in [
        (DENYA, "33934-02.html", 2),
        (PELU, "33936-02.html", 3),
        (CERI, "33937-02.html", 4),
    ] {
        let n = npc_here(&mut world, npc);
        event(&mut world, n, Q10739, ev);
        assert_eq!(quest_cond(&world, PLAYER, Q10739), Some(cond));
    }
    assert_eq!(item_count(&world, PLAYER, ACCESSORY_BOX), 1);
    let sivanthe = npc_here(&mut world, SIVANTHE);
    talk(&mut world, sivanthe, Q10739);
    assert!(quest_completed(&world, PLAYER, Q10739));
    assert_eq!(item_count(&world, PLAYER, EARRING), 2);
    assert_eq!(item_count(&world, PLAYER, ACCESSORY_BOX), 0);
}

// ---------------------------------------------------------------------------
// Batch 7: 10740–10746, the Remembrance Tower, Karaphon Habitat (253).
// ---------------------------------------------------------------------------

const Q10740: &str = "Q10740_NeverForget";
const Q10741: &str = "Q10741_ADraughtForTheCold";
const Q10742: &str = "Q10742_AFurryFriend";
const Q10743: &str = "Q10743_StrangeFungus";
const Q10745: &str = "Q10745_TheSecretIngredients";
const Q10746: &str = "Q10746_SeeTheWorld";

const LEIRA: i32 = 33952;
const RICKY: i32 = 19552;
const KIKU_S_CAVE: i32 = 33995;
const KIKU: i32 = 23453;
const DOLKIN: i32 = 33954;
const DOLKIN_INSTANCE: i32 = 34002;
const KARAPHON: i32 = 23459;
const KEEN_HONEYBEE: i32 = 23460;
const KEEN_GROWLER: i32 = 23461;
const KARLA: i32 = 33933;

/// Every live NPC with `npc_id` in the overworld.
fn npcs_of(world: &mut World, npc_id: i32) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &Vitals)>(|(n, v)| {
            if n.npc_id == npc_id && !v.dead {
                out.push(n.object_id);
            }
        });
    out
}

fn kill(world: &mut World, npc_id: i32) {
    let mob = npc_here(world, npc_id);
    game_loop::npc::death::npc_do_die(world, mob, PLAYER);
}

/// Sivanthe's relics, the tower lighting up for 3 s (its emitter on and
/// off), Sivanthe's ring.
#[test]
fn q10740_lights_the_remembrance_tower() {
    let (mut world, mut rx) = ertheia_world(8, ERTHEIA_FIGHTER);
    let sivanthe = npc_here(&mut world, SIVANTHE);
    let tower = npc_here(&mut world, 33989);
    talk(&mut world, sivanthe, Q10740);
    event(&mut world, sivanthe, Q10740, "33951-03.htm");
    for _ in 0..20 {
        kill(&mut world, 23449);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10740), Some(2));
    drain(&mut rx);
    event(&mut world, tower, Q10740, "33989-02.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10740), Some(3));
    assert_eq!(item_count(&world, PLAYER, 39526), 0);
    let trigger = |on: u8| {
        let mut pkt = vec![0xCF];
        pkt.extend_from_slice(&17250700i32.to_le_bytes());
        pkt.push(on);
        pkt
    };
    assert!(drain(&mut rx).contains(&trigger(1)), "the emitter lights");
    advance_world(&mut world, 40);
    assert!(
        drain(&mut rx).contains(&trigger(0)),
        "and goes out 3 s later"
    );
    talk(&mut world, sivanthe, Q10740);
    assert!(quest_completed(&world, PLAYER, Q10740));
    assert_eq!(item_count(&world, PLAYER, 875), 2);
}

/// Ten jars (once — F85), honey from the bees, meat from the Kikus.
#[test]
fn q10741_fills_ten_honey_jars() {
    let (mut world, _rx) = ertheia_world(10, ERTHEIA_FIGHTER);
    let sivanthe = npc_here(&mut world, SIVANTHE);
    talk(&mut world, sivanthe, Q10741);
    event(&mut world, sivanthe, Q10741, "33951-03.htm");
    event(&mut world, sivanthe, Q10741, "33951-03.htm");
    assert_eq!(item_count(&world, PLAYER, 39527), 10, "F85: ten jars once");
    for _ in 0..12 {
        kill(&mut world, 23452);
    }
    assert_eq!(item_count(&world, PLAYER, 39528), 10, "one honey a jar");
    assert_eq!(quest_cond(&world, PLAYER, Q10741), Some(1));
    for _ in 0..10 {
        kill(&mut world, KIKU);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10741), Some(2));
    let leira = npc_here(&mut world, LEIRA);
    event(&mut world, leira, Q10741, "33952-02.html");
    assert!(quest_completed(&world, PLAYER, Q10741));
}

/// Ricky's run: the start Ricky on Leira's route (once — F89), leaving at
/// its end; the caves' own `caveId`s; the wrong cave's Kiku; Ricky following
/// the player back to Leira.
#[test]
fn q10742_brings_ricky_home() {
    let (mut world, mut rx) = ertheia_world(11, ERTHEIA_FIGHTER);
    let leira = npc_here(&mut world, LEIRA);
    talk(&mut world, leira, Q10742);
    event(&mut world, leira, Q10742, "33952-03.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10742), Some(1));
    event(&mut world, leira, Q10742, "33952-03.htm");
    let walkers = npcs_of(&mut world, RICKY);
    assert_eq!(walkers.len(), 1, "F89: one Ricky");
    assert!(
        world
            .objects
            .has_component::<game_loop::walkers::WalkState>(&walkers[0]),
        "on the ricky_quest route"
    );
    crate::game_loop::quests::dispatch::notify_route_finished(&mut world, walkers[0], RICKY);
    advance_world(&mut world, 15);
    assert!(
        npcs_of(&mut world, RICKY).is_empty(),
        "gone at the route's end"
    );

    // The three caves, from their spawn lines.
    let mut caves = Vec::new();
    let lines: Vec<(usize, usize, usize)> = world
        .data
        .spawn_data
        .spawns
        .iter()
        .enumerate()
        .flat_map(|(s, t)| {
            t.groups.iter().enumerate().flat_map(move |(g, grp)| {
                grp.npcs
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.npc_id == KIKU_S_CAVE)
                    .map(move |(n, _)| (s, g, n))
            })
        })
        .collect();
    for (s, g, n) in lines {
        caves.push(game_loop::npc::spawn::spawn_one(&mut world, s, g, n).expect("cave"));
    }
    assert_eq!(caves.len(), 3);
    let cave = quest_var_int(&world, PLAYER, Q10742, "cave");
    let cave_id = |world: &mut World, oid: i32| -> i32 {
        let (t, g, n) = world
            .objects
            .get_component::<model::npc::Npc>(&oid)
            .unwrap()
            .spawn_ref;
        world.data.spawn_data.spawns[t].groups[g].npcs[n].parameters["caveId"]
            .parse()
            .unwrap()
    };
    let mut ids: Vec<i32> = caves.iter().map(|&c| cave_id(&mut world, c)).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![0, 1, 2], "each cave's own caveId");
    let right = *caves
        .iter()
        .find(|&&c| cave_id(&mut world, c) == cave)
        .unwrap();
    let wrong = *caves
        .iter()
        .find(|&&c| cave_id(&mut world, c) != cave)
        .unwrap();

    stand_by(&mut world, wrong);
    drain(&mut rx);
    event(&mut world, wrong, Q10742, "spawn_ricky");
    assert!(any_html(&mut rx).contains("No Ricky"), "the wrong cave");
    assert_eq!(npcs_of(&mut world, KIKU).len(), 1, "a Kiku comes out");
    assert!(npcs_of(&mut world, RICKY).is_empty());

    stand_by(&mut world, right);
    event(&mut world, right, Q10742, "spawn_ricky");
    let ricky = npcs_of(&mut world, RICKY);
    assert_eq!(ricky.len(), 1, "Ricky comes out");
    event(&mut world, right, Q10742, "spawn_ricky");
    assert_eq!(npcs_of(&mut world, RICKY).len(), 1, "only one follows");

    // Back at Leira's, with Ricky beside.
    stand_by(&mut world, leira);
    let me = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    // As if Ricky had walked along: drop the leg in flight, then place him.
    world
        .objects
        .remove_component::<model::components::space::Movement>(&ricky[0]);
    game_loop::npc::relocate_npc(&mut world, ricky[0], me.x + 20, me.y, me.z, 0);
    advance_world(&mut world, 30);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10742),
        Some(2),
        "Ricky found Leira"
    );
    advance_world(&mut world, 15);
    assert!(npcs_of(&mut world, RICKY).is_empty(), "and goes home");
    talk(&mut world, leira, Q10742);
    assert!(quest_completed(&world, PLAYER, Q10742));
}

/// Every third Growler brings out an Evolved Growler on the player; ten
/// spores from those.
#[test]
fn q10743_evolves_every_third_growler() {
    let (mut world, _rx) = ertheia_world(13, ERTHEIA_FIGHTER);
    let leira = npc_here(&mut world, LEIRA);
    talk(&mut world, leira, Q10743);
    event(&mut world, leira, Q10743, "33952-03.htm");
    kill(&mut world, 23455);
    kill(&mut world, 23455);
    assert!(npcs_of(&mut world, 23456).is_empty());
    kill(&mut world, 23486);
    assert_eq!(npcs_of(&mut world, 23456).len(), 1, "the third evolves");
    assert_eq!(quest_var_int(&world, PLAYER, Q10743, "KillCount"), 3);
    for _ in 0..10 {
        kill(&mut world, 23456);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10743), Some(2));
}

/// Karaphon Habitat: the Quest and Reenter entry conditions, the
/// Karaphon's ingredients (cond 1 only — F87), the 12 h 45 min penalty and
/// its SM, Dolkin's double once (F88), the report and Karla's box.
#[test]
fn q10745_runs_the_karaphon_habitat() {
    let (mut world, mut rx) = ertheia_world(17, ERTHEIA_WIZARD);
    world.cfg.character.maximum_player_level = 111;
    let dolkin = npc_here(&mut world, DOLKIN);
    event(&mut world, dolkin, "KaraphonHabitat", "enter_instance");
    assert!(
        world.instances.allowed_instance_of(PLAYER).is_none(),
        "no quest, no entry"
    );

    talk(&mut world, dolkin, Q10745);
    event(&mut world, dolkin, Q10745, "33954-02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10745), Some(1));
    event(&mut world, dolkin, "KaraphonHabitat", "enter_instance");
    let id = world
        .instances
        .allowed_instance_of(PLAYER)
        .expect("entered at cond 1");
    drain(&mut rx);
    let before = world.now_millis();
    for mob in [KEEN_HONEYBEE, KEEN_GROWLER, KARAPHON] {
        let oid = instance_npcs(&world, id, mob)[0];
        game_loop::npc::death::npc_do_die(&mut world, oid, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10745), Some(2));
    assert_eq!(item_count(&world, PLAYER, 39533), 1);
    assert!(has_sm(&drain(&mut rx), 2720), "the entry-restricted SM");
    let times = game_loop::space::instances::all_instance_times(&mut world, PLAYER);
    assert_eq!(times.len(), 1);
    assert_eq!(times[0].0, 253);
    let left = times[0].1 - before;
    assert!(
        (765 * 60_000..765 * 60_000 + 5_000).contains(&left),
        "{left}"
    );

    advance_world(&mut world, 60);
    assert_eq!(instance_npcs(&world, id, DOLKIN_INSTANCE).len(), 1);
    let extra = game_loop::space::instances::spawn_npc(
        &mut world,
        id,
        KEEN_GROWLER,
        -82298,
        246047,
        -14152,
        0,
    )
    .unwrap();
    game_loop::npc::death::npc_do_die(&mut world, extra, PLAYER);
    advance_world(&mut world, 60);
    assert_eq!(
        instance_npcs(&world, id, DOLKIN_INSTANCE).len(),
        1,
        "F88: one Dolkin"
    );

    let double = instance_npcs(&world, id, DOLKIN_INSTANCE)[0];
    stand_by(&mut world, double);
    event(&mut world, double, "KaraphonHabitat", "exit_instance");
    advance_world(&mut world, 10);
    stand_by(&mut world, dolkin);

    // Back at cond 1 (by hand), the penalty still bars the way.
    {
        let qs = world
            .objects
            .get_component_mut::<model::components::social::Quests>(&PLAYER)
            .unwrap();
        qs.0.get_mut(Q10745)
            .unwrap()
            .vars
            .insert("cond".into(), "1".into());
    }
    drain(&mut rx);
    event(&mut world, dolkin, "KaraphonHabitat", "enter_instance");
    assert!(has_sm(&drain(&mut rx), 2100), "may not re-enter yet");
    assert!(world.instances.allowed_instance_of(PLAYER).is_none());
    {
        let qs = world
            .objects
            .get_component_mut::<model::components::social::Quests>(&PLAYER)
            .unwrap();
        qs.0.get_mut(Q10745)
            .unwrap()
            .vars
            .insert("cond".into(), "2".into());
    }

    event(&mut world, dolkin, Q10745, "33954-05.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10745), Some(3));
    assert_eq!(item_count(&world, PLAYER, 39534), 1);
    kill(&mut world, KARAPHON);
    assert_eq!(
        quest_cond(&world, PLAYER, Q10745),
        Some(3),
        "F87: not back to 2"
    );
    assert_eq!(item_count(&world, PLAYER, 39533), 0);
    let karla = npc_here(&mut world, KARLA);
    event(&mut world, karla, Q10745, "33933-02.html");
    assert!(quest_completed(&world, PLAYER, Q10745));
    assert_eq!(item_count(&world, PLAYER, 40263), 1, "the mage's box");
}

/// `calculateReenterTime`: the next of a template's daily and weekly resets, in
/// UTC and strictly after now; a fixed delay beats them all.
#[test]
fn reenter_times_follow_the_template() {
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    // Tuesday 2026-12-08 12:00 UTC.
    let now = 1_796_731_200_000;
    let reenter_time = |resets: &str| {
        super::effect_scope_tests::with_datapack_file(
            "reenter",
            "data/instances",
            &format!(
                r#"<instance id="7"><reenter apply="ON_FINISH">{resets}</reenter></instance>"#
            ),
            data::instance_data::InstanceData::load_from,
        )
        .get(7)
        .expect("the template")
        .calculate_reenter_time(now)
    };
    let daily = r#"<reset hour="6" minute="30" />"#;
    let friday = r#"<reset day="FRIDAY" hour="6" minute="30" />"#;
    for (why, resets, wait) in [
        (
            "daily, passed today",
            daily.to_string(),
            18 * HOUR + 30 * MINUTE,
        ),
        (
            "daily, still to come",
            r#"<reset hour="18" />"#.to_string(),
            6 * HOUR,
        ),
        (
            "daily, this very moment",
            r#"<reset hour="12" />"#.to_string(),
            DAY,
        ),
        (
            "weekly, later this week",
            friday.to_string(),
            3 * DAY - 5 * HOUR - 30 * MINUTE,
        ),
        (
            "weekly, later today",
            r#"<reset day="TUESDAY" hour="18" />"#.to_string(),
            6 * HOUR,
        ),
        (
            "weekly, passed today: a week on",
            r#"<reset day="TUESDAY" hour="6" minute="30" />"#.to_string(),
            7 * DAY - 5 * HOUR - 30 * MINUTE,
        ),
        (
            "the earliest of several, in any order",
            format!("{friday}{daily}{friday}"),
            18 * HOUR + 30 * MINUTE,
        ),
        (
            "a fixed delay wins, even a later one",
            format!(r#"{daily}<reset time="4000" />"#),
            4000 * MINUTE,
        ),
    ] {
        assert_eq!(reenter_time(&resets), now + wait, "{why}");
    }
    assert_eq!(reenter_time(""), -1, "no reset: no penalty");
}

/// Karla to Astiel, the trip to Gludin, Levian's equipment set.
#[test]
fn q10746_sends_the_player_to_gludin() {
    let (mut world, _rx) = ertheia_world(19, ERTHEIA_FIGHTER);
    let karla = npc_here(&mut world, KARLA);
    talk(&mut world, karla, Q10746);
    event(&mut world, karla, Q10746, "33933-02.htm");
    let astiel = npc_here(&mut world, 33948);
    talk(&mut world, astiel, Q10746);
    assert_eq!(quest_cond(&world, PLAYER, Q10746), Some(2));
    event(&mut world, astiel, Q10746, "33948-03.html");
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    assert_eq!((p.x, p.y), (-80684, 149770), "Gludin");
    let levian = npc_here(&mut world, 30037);
    talk(&mut world, levian, Q10746);
    assert!(quest_completed(&world, PLAYER, Q10746));
    assert_eq!(item_count(&world, PLAYER, 46849), 1);
}
