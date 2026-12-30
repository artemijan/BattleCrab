//! The NPC AI and what hangs on it: a blow, a chase, a follow, the leash home,
//! the regen task and the quest timers of an NPC.

use super::*;
use crate::game_loop::npc;
use data::model::components::combat::{AttackState, CoreAiDisabled, RangedReload};
use data::model::components::space::{Movement, Position};
use data::model::components::stats::{NpcRegenTask, Speeds};
use data::model::npc::{AggroList, NpcAi, NpcIntention};
use network::server_packets::opcodes;

const PLAYER: i32 = 8951;
const MOB: i32 = 9351;
const QUEST: &str = "Q00457_LostAndFound";

fn world_with_mob() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, MOB, 99_351, "Monster", 40, 30, 0, 0);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    (world, rx)
}

fn ai(world: &World, oid: i32) -> NpcAi {
    *world.comp::<NpcAi>(oid)
}

/// `onActionAttacked`: already fighting, a blow whose most-hated is not the
/// AI's target re-issues `setIntention(ATTACK, attacker)`, which takes the
/// attacker as the target and thinks.
#[test]
fn a_blow_retargets_a_fighting_mob_whose_target_is_not_the_most_hated() {
    let (mut world, _rx) = world_with_mob();
    const GONE: i32 = 777_777;
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::Attack;
        ai.target = GONE;
    }
    world
        .comp_mut::<AggroList>(MOB)
        .0
        .entry(PLAYER)
        .or_default()
        .hate = 500.0;

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 5.0, combat::DamageHit::default());

    assert_eq!(ai(&world, MOB).target, PLAYER);
}

/// `Defender.addDamageHate` refuses another Defender's hate, but `addDamage`
/// still notifies ATTACKED: the struck Defender runs and enters stance with
/// no hate on the attacker.
#[test]
fn a_defender_struck_by_a_defender_still_reacts() {
    let (mut world, _rx) = world_with_mob();
    add_test_npc(&mut world, 9352, 99_352, "Defender", 60, 60, 0, 0);
    add_test_npc(&mut world, 9353, 99_353, "Defender", 60, 90, 0, 0);

    combat::npc_receive_damage(&mut world, 9352, 9353, 20.0, combat::DamageHit::default());

    assert!(
        combat::has_attack_stance(&world, 9352),
        "clientStartAutoAttack"
    );
    assert!(
        world
            .objects
            .get_component::<Speeds>(&9352)
            .is_some_and(|s| s.running),
        "setRunning"
    );
    assert!(
        !world
            .objects
            .get_component::<AggroList>(&9352)
            .is_some_and(|a| a.0.contains_key(&9353)),
        "no hate, no damage tally"
    );
}

/// A boss's and an area NPC's `isInCombat()` is the attack stance, not a
/// hate list.
#[test]
fn in_combat_reads_the_attack_stance_not_the_hate_list() {
    let (mut world, _rx) = world_with_mob();
    world
        .comp_mut::<AggroList>(MOB)
        .0
        .entry(PLAYER)
        .or_default()
        .hate = 10.0;
    assert!(!npc::bosses::common::in_combat(&world, MOB));
    assert!(!npc::area::npc_in_combat(&world, MOB));

    combat::npc_client_start_auto_attack(&mut world, MOB);

    assert!(npc::bosses::common::in_combat(&world, MOB));
    assert!(npc::area::npc_in_combat(&world, MOB));
}

/// `teleToLocation`: z on the geodata (none here, so as given) plus 5, and a
/// heading of 0 keeps the current one.
#[test]
fn an_npc_teleport_lifts_z_and_keeps_a_zero_heading() {
    let (mut world, _rx) = world_with_mob();
    if let Some(p) = world.objects.get_component_mut::<Position>(&MOB) {
        p.heading = 1234;
    }

    npc::relocate_npc(&mut world, MOB, 200, 0, -100, 0);

    let p = *world.position(MOB);
    assert_eq!((p.x, p.y, p.z, p.heading), (200, 0, -95, 1234));
}

/// `broadcastMoveToLocation`'s throttle runs from the move's
/// `lastBroadcastTime`: a direct chase (announced by `MoveToPawn` alone)
/// resends on its first update, then every 10 ticks, and a mid-leg speed
/// rebase does not restart it.
#[test]
fn the_chase_resend_runs_from_the_last_announcement() {
    let (mut world, mut rx) = world_with_mob();
    let speed = world.comp::<Speeds>(MOB).move_speed();
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::Attack;
        ai.target = PLAYER;
        ai.pawn_offset = 40;
    }
    world.tick = 100;
    world.objects.add_components(
        &MOB,
        Movement(data::model::movement::MoveData {
            start_x: 30,
            start_y: 0,
            start_z: 0,
            dest_x: 3030,
            dest_y: 0,
            dest_z: 0,
            start_tick: 100,
            total_ticks: 1000,
            speed,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    drain(&mut rx);
    let mut resends = Vec::new();
    for tick in 100..=121 {
        world.tick = tick;
        if tick == 105 {
            // A haste lands mid-leg: the broadcast stamp is kept.
            if let Some(s) = world.objects.get_component_mut::<Speeds>(&MOB) {
                s.run_spd *= 2.0;
                s.walk_spd *= 2.0;
            }
        }
        crate::game_loop::space::visibility::movement_tick(&mut world);
        if drain_count(&mut rx, opcodes::MOVE_TO_PAWN) > 0 {
            resends.push(tick);
        }
    }
    assert_eq!(resends, vec![101, 111, 121]);
}

/// Only `setIntention(FOLLOW)` keeps the FOLLOW intention the move broadcast
/// reads: such a follower is announced with `MoveToPawn`, one from a plain
/// `startFollow` with `MoveToLocation`.
#[test]
fn a_plain_follow_is_not_a_follow_intention() {
    const FOLLOWER: i32 = 9352;
    let announced = |start: fn(&mut World, i32, i32)| {
        let (mut world, mut rx) = world_with_mob();
        add_test_npc(&mut world, FOLLOWER, 99_351, "Monster", 40, 800, 0, 0);
        start(&mut world, FOLLOWER, PLAYER);
        assert!(world.objects.has_component::<Movement>(&FOLLOWER));
        drain(&mut rx);
        world.tick += 1;
        crate::game_loop::space::visibility::movement_tick(&mut world);
        drain(&mut rx)
            .iter()
            .filter(|p| matches!(p[0], opcodes::MOVE_TO_LOCATION | opcodes::MOVE_TO_PAWN))
            .map(|p| p[0])
            .collect::<Vec<u8>>()
    };
    assert_eq!(
        announced(npc::ai::follow::start_follow),
        [opcodes::MOVE_TO_LOCATION]
    );
    assert_eq!(
        announced(npc::ai::follow::start_follow_intention),
        [opcodes::MOVE_TO_PAWN]
    );
}

/// "No path found": an NPC goes straight to the requested point, off the
/// geodata.
#[test]
fn an_npc_with_no_path_moves_straight() {
    let (mut world, _rx) = world_with_mob();

    npc::ai::movement::npc_no_path_move(&mut world, MOB, (530, 40, 0));

    let Some(Movement(m)) = world.objects.get_component::<Movement>(&MOB) else {
        panic!("no move started");
    };
    assert_eq!((m.dest_x, m.dest_y, m.dest_z), (530, 40, 0));
    assert!(m.geo_path.is_none());
}

/// `dangerousFall`: a monster whose destination is more than 100 below or
/// above it within 500 asks for a path although the line is not cut, and the
/// request carries `isAttackable()` for the grid search.
#[test]
fn a_dangerous_fall_asks_for_a_path() {
    let (mut world, _rx) = world_with_mob();
    world.path_finding = 1;
    let (tx, paths) = std::sync::mpsc::channel();
    world.path = tx;

    npc::ai::move_npc_to(&mut world, MOB, 230, 0, -200);

    let sent = requests(&paths);
    assert_eq!(sent.len(), 1);
    assert!(sent[0].attackable && !sent[0].playable);
    assert_eq!(sent[0].to, (230, 0, -200));
}

/// The regen task starts on the first loss and fires one period later, then
/// every period — each NPC on its own phase.
#[test]
fn an_npc_regenerates_on_its_own_phase() {
    let (mut world, ..) = combat_test_world();
    let mut t = data::npc_data::default_template(99_354);
    t.type_name = "Monster".into();
    t.level = 20;
    t.base_hp_reg = 8.5;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, 9354, 99_354, "Monster", 20, 100, 0, 0);
    let hp = |world: &World| world.vitals(9354).cur_hp;
    world.tick = 7;
    world.vitals_mut(9354).cur_hp = 10.0;

    crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    assert_eq!(
        world
            .objects
            .get_component::<NpcRegenTask>(&9354)
            .map(|t| t.next_tick),
        Some(37)
    );
    for tick in 8..37 {
        world.tick = tick;
        crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    }
    assert_eq!(hp(&world), 10.0, "nothing before the first period");
    world.tick = 37;
    crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    assert!(
        hp(&world) > 10.0,
        "the first beat, one period after the loss"
    );

    // Full again: the task stops.
    let max = world.vitals(9354).max_hp;
    world.vitals_mut(9354).cur_hp = f64::from(max);
    world.tick = 38;
    crate::game_loop::stats::regen::run_npc_regen_tick(&mut world);
    assert!(!world.objects.has_component::<NpcRegenTask>(&9354));
}

/// `getQuestTimer(name, npc, player)`: the same name on two NPCs is two
/// timers, and `cancelQuestTimer` takes only the one asked for.
#[test]
fn quest_timers_are_keyed_by_npc_and_player() {
    let (mut world, _rx) = world_with_mob();
    use crate::game_loop::quests::timers;
    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, MOB, PLAYER, false);
    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, 0, PLAYER, false);
    assert!(world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER));
    assert!(world.quest_timers.has(QUEST, "CHECK", 0, PLAYER));

    timers::cancel_quest_timer(&mut world, QUEST, "CHECK", 0, PLAYER);
    assert!(world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER));
    assert!(!world.quest_timers.has(QUEST, "CHECK", 0, PLAYER));

    // `cancelQuestTimers(name)`: all of them.
    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, 0, 0, false);
    timers::cancel_quest_timers(&mut world, QUEST, "CHECK");
    assert_eq!(world.quest_timers.len(), 0);
}

/// A player-less timer is kept with no player; a repeating one stays and
/// re-arms when it fires; a player's timers stop at logout.
#[test]
fn player_less_and_repeating_quest_timers() {
    let (mut world, _rx) = world_with_mob();
    use crate::game_loop::quests::timers;
    timers::start_quest_timer(&mut world, QUEST, "despawn", 300_000, MOB, 0, false);
    assert!(world.quest_timers.has(QUEST, "despawn", MOB, 0));

    timers::start_quest_timer(&mut world, QUEST, "CHECK", 1000, MOB, PLAYER, true);
    let seq = world.next_request_seq() - 1;
    assert!(timers::take_due_quest_timer(
        &mut world,
        (QUEST, "CHECK", MOB, PLAYER),
        seq,
        Some(10)
    ));
    assert!(
        world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER),
        "a repeating timer stays"
    );
    // A one-shot leaves the map when it fires.
    timers::start_quest_timer(&mut world, QUEST, "STOP", 2000, MOB, PLAYER, false);
    let seq = world.next_request_seq() - 1;
    assert!(timers::take_due_quest_timer(
        &mut world,
        (QUEST, "STOP", MOB, PLAYER),
        seq,
        None
    ));
    assert!(!world.quest_timers.has(QUEST, "STOP", MOB, PLAYER));

    timers::drop_player_timer_holders(&mut world, PLAYER);
    assert!(!world.quest_timers.has(QUEST, "CHECK", MOB, PLAYER));
    assert!(world.quest_timers.has(QUEST, "despawn", MOB, 0));
}

/// `AttackableAI.onActionAttacked` → `setIntention(ATTACK)` thinks at once:
/// the struck mob swings (or closes) inside the blow, not on the next 1 s
/// think, and `clientStartAutoAttack` puts it in combat stance.
#[test]
fn a_struck_mob_thinks_at_once_and_draws() {
    let (mut world, mut rx) = world_with_mob();
    drain(&mut rx);
    world.tick = 5;

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 10.0, combat::DamageHit::default());

    assert_eq!(intention(&world, MOB), NpcIntention::Attack);
    let swinging = world
        .objects
        .get_component::<AttackState>(&MOB)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    assert!(
        swinging || world.objects.has_component::<Movement>(&MOB),
        "the think ran inside the blow"
    );
    assert!(combat::has_attack_stance(&world, MOB), "isInCombat()");
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p.first() == Some(&opcodes::AUTO_ATTACK_START)),
        "AutoAttackStart on the first blow"
    );
    // `setRunning()` resends the NpcInfo with the ChangeMoveType.
    let run = packets
        .iter()
        .position(|p| p.first() == Some(&opcodes::CHANGE_MOVE_TYPE));
    let info = packets
        .iter()
        .position(|p| p.first() == Some(&opcodes::NPC_INFO));
    assert!(matches!((run, info), (Some(r), Some(i)) if r < i));
}

/// `if (!me.isCoreAIDisabled())`: a struck mob with its core AI off takes
/// the hate but no ATTACK intention.
#[test]
fn a_struck_mob_with_its_core_ai_off_does_not_attack() {
    let (mut world, _rx) = world_with_mob();
    world.objects.add_components(&MOB, CoreAiDisabled);

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 10.0, combat::DamageHit::default());

    assert_ne!(intention(&world, MOB), NpcIntention::Attack);
    assert!(
        world
            .objects
            .get_component::<AggroList>(&MOB)
            .is_some_and(|a| a.0.contains_key(&PLAYER))
    );
}

/// `thinkActive` still runs with the core AI off: a mob far from its spawn
/// with nothing to fight walks home (`returnHome`: MOVE_TO the spawn).
#[test]
fn a_mob_with_its_core_ai_off_still_walks_home() {
    let (mut world, _rx) = world_with_mob();
    world.objects.add_components(&MOB, CoreAiDisabled);
    world.comp_mut::<data::model::npc::Npc>(MOB).spawn_loc = (3000, 0, 0);
    world.tick = npc::ai::NPC_THINK_PERIOD;

    npc::ai::npc_ai_tick(&mut world);

    assert_eq!(intention(&world, MOB), NpcIntention::MoveTo);
}

/// `Monster.isAggressive()` is false under PASSIVE, so the `[A]` mark drops.
#[test]
fn a_pacified_monster_loses_its_aggressive_mark() {
    let mut t = data::npc_data::default_template(99_342);
    t.type_name = "Monster".into();
    t.level = 20;
    t.is_aggressive = true;
    let mut cfg = data::config::NpcConfig::default();
    cfg.show_npc_aggression = true;
    assert_eq!(
        network::server_packets::npc_title(&t, "", &cfg, None, false),
        "[A]"
    );
    assert_eq!(
        network::server_packets::npc_title(&t, "", &cfg, None, true),
        ""
    );
}

/// `Doppelganger.getTeam()` reads the summoner's team when asked, not a copy
/// taken at the summon.
#[test]
fn a_clone_shows_its_summoners_current_team() {
    use super::doppelganger_tests::{OWNER, clone_attack, world};
    let (mut world, _owner, _stranger) = world();
    let clones = clone_attack(&mut world);
    let clone = clones[0];
    if let Some(p) = world.objects.get_component_mut::<Player>(&OWNER) {
        p.team = 2;
    }
    let view = data::model::npc::NpcView::of(&world.objects, clone).unwrap();
    assert_eq!(view.team, 2);
}

/// `Defender.addDamageHate` takes nothing from another `Defender`.
#[test]
fn a_defender_takes_no_hate_from_a_defender() {
    let (mut world, ..) = combat_test_world();
    add_test_npc(&mut world, 9343, 99_343, "Defender", 60, 0, 0, 0);
    add_test_npc(&mut world, 9344, 99_344, "Defender", 60, 50, 0, 0);
    assert!(crate::game_loop::siege::defender_refuses_hate(
        &world, 9343, 9344, 100.0, 50.0
    ));
    add_test_npc(&mut world, 9345, 99_345, "Monster", 60, 80, 0, 0);
    assert!(!crate::game_loop::siege::defender_refuses_hate(
        &world, 9343, 9345, 100.0, 50.0
    ));
}

/// `Npc.onDecay` → `stopQuestTimers`: a quest timer bound to an NPC that
/// has gone does not fire, and its name is free again.
#[test]
fn a_quest_timer_dies_with_its_npc() {
    let (mut world, _rx) = world_with_mob();
    crate::game_loop::quests::timers::start_quest_timer(
        &mut world,
        "Q00192_SevenSignsSeriesOfDoubt",
        "back",
        32_000,
        MOB,
        PLAYER,
        false,
    );
    assert_eq!(world.quest_timers.len(), 1);
    npc::death::despawn_npc_by_oid(&mut world, MOB);

    assert_eq!(world.quest_timers.len(), 0);
}

/// An NPC archer (`<attack type="BOW">`, a bow in its template's right hand)
/// never waits out a reload: Java's reload gate sits under `weaponItem !=
/// null`, and `Npc.getActiveWeaponItem()` is null. Past its swing it swings
/// again.
#[test]
fn an_npc_archer_never_waits_out_a_reload() {
    const ARCHER_NPC: i32 = 92_701;
    const BOW: i32 = 92_711;
    let (mut world, _db, _l) = cast_test_world();
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW, data::item_data::kinds::WeaponType::Bow);
    let _out = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, MOB, ARCHER_NPC, "Monster", 5, 100, 0, 0);
    let mut t = world.data.npc_data.get(ARCHER_NPC).unwrap().clone();
    t.rhand = BOW;
    t.base_attack_type = "BOW".into();
    world.data.npc_data.insert_for_test(t);

    combat::do_auto_attack(&mut world, MOB, PLAYER);
    assert!(
        !world.objects.has_component::<RangedReload>(&MOB),
        "no weapon item, no reload armed"
    );
    let swing_end = world.comp::<AttackState>(MOB).attack_end_tick;

    world.tick = swing_end;
    combat::do_auto_attack(&mut world, MOB, PLAYER);
    assert!(
        world.comp::<AttackState>(MOB).attack_end_tick > swing_end,
        "the next swing starts at once"
    );
}

/// `stopTransformation`'s `notifyAction(THINK)` for a summon: it thinks at
/// once — here its follow leg toward an owner who walked off starts on the
/// untransform itself, not on the next AI tick.
#[test]
fn an_untransformed_summon_thinks_at_once() {
    use data::model::components::summons::{ServitorOf, SummonTransform};
    const PET: i32 = 27_401;
    const SUMMON_NPC: i32 = 92_702;
    let (mut world, ..) = test_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let _rx = ingame_player(&mut world, 1, PLAYER, 1000, 1000, 0);
    // A test template of the AI subtree the think entry serves.
    add_test_npc(&mut world, PET, SUMMON_NPC, "Monster", 5, 1050, 1000, 0);
    world.set_summon_owner(
        PET,
        ServitorOf {
            following: true,
            ..servitor_of(PLAYER)
        },
    );
    crate::game_loop::admin::transforms::apply_transform_state(&mut world, PET, 111, true);
    assert!(world.objects.has_component::<SummonTransform>(&PET));
    // The owner walks 700 away while the summon stands.
    world.position_mut(PLAYER).x = 1750;
    assert!(!world.objects.has_component::<Movement>(&PET));

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, PET);

    assert!(!world.objects.has_component::<SummonTransform>(&PET));
    assert!(
        world.objects.has_component::<Movement>(&PET),
        "the think ran: the summon heads for its owner"
    );
}

/// `setTarget(healTarget)` ahead of `doCast`: a mob healing itself holds
/// itself as its AI target until the next `thinkAttack`.
#[test]
fn the_heal_rung_points_the_ai_target_at_the_healed() {
    use data::model::skill::effects::SkillEffect;
    use data::model::skill::target::TargetType;
    let mut heal = super::npc_cast_tests::nuke();
    heal.id = 92_721;
    heal.name = "Mob Heal".into();
    heal.effects = vec![SkillEffect::Heal { power: 100.0 }];
    heal.effect_point = 100;
    heal.is_debuff = false;
    heal.target_type = TargetType::Self_;
    heal.cast_range = -1;
    let (mut world, _db, _l) = super::npc_cast_tests::mob_world(&[heal]);
    let _out = ingame_caster(
        &mut world,
        super::npc_cast_tests::CID,
        super::npc_cast_tests::PLAYER,
        0,
        0,
    );
    let mob = super::npc_cast_tests::engage(&mut world);
    world.comp_mut::<NpcAi>(mob).target = super::npc_cast_tests::PLAYER;
    {
        let v = world.vitals_mut(mob);
        v.cur_hp = v.max_hp as f64 * 0.1;
    }

    // At 10 % HP the heal chance is 135 %: certain.
    assert!(crate::game_loop::npc::cast::try_cast(
        &mut world,
        mob,
        super::npc_cast_tests::PLAYER
    ));
    assert_eq!(world.comp::<NpcAi>(mob).target, mob);
}

fn hate_count(world: &World, oid: i32) -> usize {
    world
        .objects
        .get_component::<AggroList>(&oid)
        .map_or(0, |a| a.0.len())
}

/// A wounded monster at `x` fighting `PLAYER`, spawned at the origin: past the
/// 1500 leash once `x` is.
fn dragged_mob(world: &mut World, x: i32) {
    add_test_npc(world, MOB, 92_801, "Monster", 20, x, 0, 0);
    world.comp_mut::<data::model::npc::Npc>(MOB).spawn_loc = (0, 0, 0);
    world.vitals_mut(MOB).cur_hp = 10.0;
    add_hate(world, MOB, PLAYER, 100.0, 100.0);
    let tick = world.tick;
    let ai = world.comp_mut::<NpcAi>(MOB);
    ai.intention = NpcIntention::Attack;
    ai.global_aggro = 0;
    ai.attack_timeout_tick = tick + 10_000;
}

/// `AttackableAI.thinkAttack`'s leash: `setIntention(MOVE_TO, spawn)`. The
/// mob walks the whole way (no teleport), the 1 s think leaves it alone on
/// the way, and the arrival (`onEvtArrived`) sets ACTIVE on the spawn point.
#[test]
fn a_leashed_mob_walks_to_its_spawn_and_arrives_active() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 1700, 0);
    dragged_mob(&mut world, 1600);
    drain(&mut rx);

    ai::npc_ai_tick(&mut world);
    assert_eq!(intention(&world, MOB), NpcIntention::MoveTo);
    assert_eq!(hate_count(&world, MOB), 0);
    let hp = world.vitals(MOB);
    assert_eq!(hp.cur_hp, hp.max_hp as f64, "restored once, when it fires");

    let mut halfway = None;
    for _ in 0..600 {
        advance_world(&mut world, 1);
        let x = crate::game_loop::space::position::pos_of(&world, MOB)
            .unwrap()
            .0;
        if halfway.is_none() && x < 800 {
            halfway = Some(intention(&world, MOB));
        }
        if intention(&world, MOB) != NpcIntention::MoveTo {
            break;
        }
    }
    assert_eq!(
        halfway,
        Some(NpcIntention::MoveTo),
        "still walking home halfway there"
    );
    let (x, y, _) = crate::game_loop::space::position::pos_of(&world, MOB).unwrap();
    assert!(
        x.abs() <= 1 && y.abs() <= 1,
        "arrived on its spawn point, at ({x}, {y})"
    );
    assert_ne!(intention(&world, MOB), NpcIntention::MoveTo);
}

/// On the way home the mob still answers a hit: `onActionAttacked` sets
/// ATTACK whatever the intention was.
#[test]
fn a_hit_on_the_way_home_turns_the_mob_back() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 1700, 0);
    dragged_mob(&mut world, 1600);
    drain(&mut rx);
    ai::npc_ai_tick(&mut world);
    assert_eq!(intention(&world, MOB), NpcIntention::MoveTo);
    // Struck past the leash range, `onEvtAttacked`'s think would only send it
    // home again (Java's `thinkAttack` leash runs first); let it walk back
    // inside the range, then strike.
    for _ in 0..600 {
        if world
            .objects
            .get_component::<Position>(&MOB)
            .is_some_and(|p| p.x < 1400)
        {
            break;
        }
        advance_world(&mut world, 1);
    }
    assert_eq!(
        intention(&world, MOB),
        NpcIntention::MoveTo,
        "still on the way"
    );

    combat::npc_receive_damage(&mut world, MOB, PLAYER, 1.0, combat::DamageHit::default());

    assert_eq!(intention(&world, MOB), NpcIntention::Attack);
    assert!(hate_count(&world, MOB) > 0, "the attacker is hated again");
}
