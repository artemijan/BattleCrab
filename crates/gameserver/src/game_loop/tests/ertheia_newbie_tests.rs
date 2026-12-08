//! Ertheia's newbie chain, first half: 10732–10739 and the Faeron Training
//! Grounds (251, 252), on the real templates and htmls.

use super::*;

const PLAYER: i32 = 7501;
const SPOT: (i32, i32, i32) = (-80000, 249000, -3300);
const ERTHEIA: i32 = 6;
const ERTHEIA_FIGHTER: i32 = 182;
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

fn ertheia_world(level: i32, class_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let rx = ingame_player(&mut world, 1, PLAYER, SPOT.0, SPOT.1, SPOT.2);
    set_level_race_class(&mut world, PLAYER, level, ERTHEIA, class_id);
    (world, rx)
}

fn npc_here(world: &mut World, npc_id: i32) -> i32 {
    let p = *world.objects.get_component::<Position>(&PLAYER).unwrap();
    game_loop::npc::spawn_npc_at(world, npc_id, p.x + 50, p.y, p.z, 0).expect("spawned")
}

fn event(world: &mut World, npc: i32, script: &str, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("npc_{npc}_Script {script} {event}")),
    );
}

fn talk(world: &mut World, npc: i32, quest: &str) {
    handle_request_bypass_to_server(world, 1, &bypass_body(&format!("npc_{npc}_Script {quest}")));
}

fn complete(world: &mut World, quest: &str) {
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

fn stand_by(world: &mut World, npc: i32) {
    let p = *world.objects.get_component::<Position>(&npc).unwrap();
    let me = world
        .objects
        .get_component_mut::<Position>(&PLAYER)
        .unwrap();
    (me.x, me.y, me.z) = (p.x + 30, p.y, p.z);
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
    game_loop::npc::npc_do_die(&mut world, dummy, PLAYER);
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
    game_loop::npc::npc_do_die(&mut world, dummy, PLAYER);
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
        game_loop::npc::npc_do_die(&mut world, f, PLAYER);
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
        game_loop::npc::npc_do_die(&mut world, f, PLAYER);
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
        game_loop::npc::npc_do_die(&mut world, r, PLAYER);
    }
    assert_eq!(quest_cond(&world, PLAYER, Q10735), Some(7));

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
