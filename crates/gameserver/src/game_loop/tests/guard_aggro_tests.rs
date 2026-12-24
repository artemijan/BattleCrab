//! Town-guard PK aggro and faction help calls (G21 slice 2).

use super::*;

use crate::model::npc::{NpcAi, NpcIntention};

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const GUARD_ID: i32 = 41100;
const ORC_A_ID: i32 = 41101;
const ORC_B_ID: i32 = 41102;
const LONER_ID: i32 = 41103;
const GUARD_OID: i32 = NPC_OID;
const MATE_OID: i32 = NPC_OID + 1;

/// A `Guard` template, mirroring the real datapack: every one of the 186 stock
/// guards carries `isAggressive="true"` with `aggroRange="450"`. That combination
/// is the whole point of the fixture — it is what the generic aggro scan would
/// pick up if it weren't gated on `is_monster()`, which is how guards ended up
/// killing lawful players. Guard aggro must come *only* from the PK rule.
fn guard_template() -> crate::data::npc_data::NpcTemplate {
    let mut t = crate::data::npc_data::default_template(GUARD_ID);
    t.type_name = "Guard".into();
    t.name = "Town Guard".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.is_aggressive = true;
    t.aggro_range = 450;
    t.collision_radius = 10.0;
    t
}

fn clan_template(id: i32, clans: &[&str]) -> crate::data::npc_data::NpcTemplate {
    let mut t = crate::data::npc_data::default_template(id);
    t.type_name = "Monster".into();
    t.name = format!("Clan Mob {id}");
    t.level = 10;
    t.base_hp_max = 200.0;
    t.clan_help_range = 300;
    t.collision_radius = 10.0;
    t.clans = clans.iter().map(|s| s.to_string()).collect();
    t
}

fn guard_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    world.data.npc_data.insert_for_test(guard_template());
    world
        .data
        .npc_data
        .insert_for_test(clan_template(ORC_A_ID, &["ORC"]));
    world
        .data
        .npc_data
        .insert_for_test(clan_template(ORC_B_ID, &["ORC"]));
    world
        .data
        .npc_data
        .insert_for_test(clan_template(LONER_ID, &["LIZARDMAN"]));
    (world, db, l)
}

/// Skip the spawn calm (`_globalAggro` −10), which every scan waits out.
fn calm_over(world: &mut World, oid: i32) {
    world
        .objects
        .get_component_mut::<NpcAi>(&oid)
        .unwrap()
        .global_aggro = 0;
}

fn set_reputation(world: &mut World, oid: i32, rep: i32) {
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .reputation = rep;
}

// ---------------------------------------------------------------------------
// Guard aggro.

#[test]
fn guard_aggros_a_pk_in_range() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    set_reputation(&mut world, PLAYER, -500);
    calm_over(&mut world, GUARD_OID);

    advance_world(&mut world, 20);

    assert!(
        hate_on(&world, GUARD_OID, PLAYER) > 0.0,
        "a guard must aggro a PK standing 300 units away"
    );
}

/// Round 7: the guard scan sits inside `if (_globalAggro >= 0)` like the
/// rest of `thinkActive`'s scan — a guard fresh from its spawn lets a PK pass.
#[test]
fn a_freshly_spawned_guard_waits_out_its_calm() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    set_reputation(&mut world, PLAYER, -500);

    ai::npc_ai_tick(&mut world);

    assert_eq!(hate_on(&world, GUARD_OID, PLAYER), 0.0);
}

/// Round 7: a PK a guard takes also gets 10 hate from every other guard
/// within 500 (`guard.addDamageHate(t, 0, 10)`).
#[test]
fn a_pk_puts_ten_hate_on_the_guards_around() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    add_test_npc(&mut world, MATE_OID, GUARD_ID, "Guard", 20, 400, 0, 0);
    set_reputation(&mut world, PLAYER, -500);
    // Only the first guard is past its calm, so only it scans.
    calm_over(&mut world, GUARD_OID);

    ai::npc_ai_tick(&mut world);

    assert_eq!(
        hate_on(&world, GUARD_OID, PLAYER),
        1.0,
        "the scanner seeds 1"
    );
    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        10.0,
        "its neighbour takes 10"
    );
}

/// Round 7: `isAggressiveTowards` draws a guard onto any player a guard
/// within 500 is swinging at, lawful or not (10 hate).
#[test]
fn a_guard_joins_a_guard_swinging_at_a_player() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    add_test_npc(&mut world, MATE_OID, GUARD_ID, "Guard", 20, 200, 0, 0);
    set_reputation(&mut world, PLAYER, 0);
    calm_over(&mut world, GUARD_OID);
    add_hate(&mut world, MATE_OID, PLAYER, 50.0, 0.0);
    let swing_until = world.tick + 10;
    world.objects.add_components(
        &MATE_OID,
        crate::model::components::combat::AttackState {
            attack_end_tick: swing_until,
            ..Default::default()
        },
    );

    ai::npc_ai_tick(&mut world);

    assert!(
        hate_on(&world, GUARD_OID, PLAYER) >= 10.0,
        "the guard joins its swinging neighbour"
    );
}

#[test]
fn guard_ignores_a_lawful_player_at_the_same_distance() {
    // The distinguishing case: same guard, same spot, clean reputation.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 300, 0, 0);
    set_reputation(&mut world, PLAYER, 0);
    calm_over(&mut world, GUARD_OID);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, GUARD_OID, PLAYER),
        0.0,
        "a lawful player walks past a guard untouched"
    );
}

#[test]
fn guard_ignores_a_pk_beyond_500_units() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    // 700 away: outside the hardcoded 500 guard range.
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 700, 0, 0);
    set_reputation(&mut world, PLAYER, -500);
    calm_over(&mut world, GUARD_OID);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, GUARD_OID, PLAYER),
        0.0,
        "the guard range is 500, not the template aggroRange"
    );
}

#[test]
fn guard_ignores_a_lawful_player_standing_point_blank() {
    // Regression: guards carry `isAggressive="true"`/`aggroRange="450"`, so the
    // generic aggro scan used to seed hate on anyone who walked up to one and
    // the guard would then beat a lawful player to death. Java never reaches
    // that scan's target filter for a guard — `Player.isAutoAttackable` is only
    // true for a `Monster` attacker — so proximity alone must mean nothing.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 40, 0, 0);
    set_reputation(&mut world, PLAYER, 0);
    // `global_aggro` starts at -10 and only climbs one step per think, so the
    // generic aggro scan is suppressed for the first ten thinks. Clear it, or
    // the guard sits inert for the whole test and it proves nothing.
    world
        .objects
        .get_component_mut::<NpcAi>(&GUARD_OID)
        .unwrap()
        .global_aggro = 0;

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, GUARD_OID, PLAYER),
        0.0,
        "a guard must not aggro a lawful player standing next to it"
    );
}

#[test]
fn a_plain_monster_does_not_inherit_the_pk_rule() {
    // Only `Guard` templates hunt PKs; a passive monster stays passive.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, LONER_ID, "Monster", 10, 300, 0, 0);
    set_reputation(&mut world, PLAYER, -500);
    calm_over(&mut world, GUARD_OID);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, GUARD_OID, PLAYER),
        0.0,
        "a non-Guard monster ignores reputation"
    );
}

// ---------------------------------------------------------------------------
// Faction calls.

/// Put an engaged mob (`ORC_A`) next to a clan-mate. `damage` seeds the aggro
/// entry — the "is the attacker on my attack-by list" gate.
fn engaged_pair(world: &mut World, mate_npc_id: i32, mate_x: i32, damage: f64) {
    add_test_npc(world, GUARD_OID, ORC_A_ID, "Monster", 10, 100, 0, 0);
    add_test_npc(world, MATE_OID, mate_npc_id, "Monster", 10, mate_x, 0, 0);
    add_hate(world, GUARD_OID, PLAYER, 50.0, damage);
    ai_intention_test(world, GUARD_OID, NpcIntention::Attack);
}

/// `attacker` lands a blow on `ORC_A`: the call goes out from
/// `onActionAttacked`, not from a think.
fn strike(world: &mut World, attacker: i32) {
    combat::npc_receive_damage(world, GUARD_OID, attacker, 1.0, combat::DamageHit::SKILL);
}

#[test]
fn attacked_mob_pulls_its_clan_mate_in() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert!(
        hate_on(&world, MATE_OID, PLAYER) > 0.0,
        "an ORC clan-mate 100 units away should join the fight"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MATE_OID)
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "the recruit switches to the attack loop"
    );
}

/// `AttackableAI.onEvtAggression` sets the recruit **running** before it
/// switches intention (`if (!me.isRunning()) me.setRunning();`).
///
/// The port seeded hate and set the intention directly, skipping the flip
/// `thinkActive` does when it promotes a target of its own — so a mob that
/// answered a call for help chased at walk speed. On the stock templates that
/// is ~30 against a run speed of ~170: the pack "aggros" and then dawdles in
/// one at a time, which is the opposite of what group aggro is for.
#[test]
fn a_recruited_clan_mate_runs_rather_than_walks() {
    let (mut world, _db, _l) = guard_world();
    let mut out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    assert!(
        !world
            .objects
            .get_component::<Speeds>(&MATE_OID)
            .unwrap()
            .running,
        "an idle mob starts out walking"
    );
    drain(&mut out);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert!(
        world
            .objects
            .get_component::<Speeds>(&MATE_OID)
            .unwrap()
            .running,
        "the recruit must be running"
    );
    // The flip only counts if the client hears about it: the move type rides
    // its own packet, not the periodic position stream.
    let packets = drain(&mut out);
    assert!(
        packets.iter().any(|p| {
            p.first() == Some(&server_packets::opcodes::CHANGE_MOVE_TYPE)
                && p.get(1..5) == Some(&MATE_OID.to_le_bytes()[..])
        }),
        "ChangeMoveType must reach the client or the recruit still animates as walking"
    );
}

#[test]
fn a_different_faction_is_not_pulled_in() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, LONER_ID, 200, 100.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "LIZARDMAN doesn't answer an ORC's call"
    );
}

#[test]
fn no_call_when_the_target_never_attacked_this_mob() {
    // Hate but zero damage — e.g. seeded by an aggro-range scan. Java checks
    // `getAttackByList`, so this must NOT pull the camp.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 0.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "merely being noticed by a mob must not pull its whole faction"
    );
}

#[test]
fn clan_mate_beyond_the_help_range_is_not_pulled_in() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    // clanHelpRange 300 + collision 10 + 10 = 320; put the mate at 900.
    engaged_pair(&mut world, ORC_B_ID, 1000, 100.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "out of clanHelpRange"
    );
}

#[test]
fn an_ignored_npc_id_refuses_the_call() {
    let (mut world, _db, _l) = guard_world();
    {
        // ORC_B refuses calls from ORC_A specifically, despite sharing ORC.
        let mut t = world.data.npc_data.get(ORC_B_ID).unwrap().clone();
        t.ignore_clan_npc_ids.push(ORC_A_ID);
        world.data.npc_data.insert_for_test(t);
    }
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "ignoreNpcId beats a shared clan"
    );
}

/// `NpcTemplate.isClan` is asked of the *caller*: an `ALL` caller pulls a
/// neighbour of any faction.
#[test]
fn all_clan_caller_pulls_any_faction() {
    let (mut world, _db, _l) = guard_world();
    {
        let mut t = clan_template(ORC_A_ID, &["ALL"]);
        t.clan_help_range = 300;
        world.data.npc_data.insert_for_test(t);
    }
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, LONER_ID, 200, 100.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert!(
        hate_on(&world, MATE_OID, PLAYER) > 0.0,
        "an ALL-clan caller pulls a LIZARDMAN neighbour in"
    );
}

/// Round 13: the neighbour's `ALL` is not read — an `ALL` mob does not answer
/// an ORC's call (Java `isClan` checks only its own side for the generic id).
#[test]
fn all_clan_neighbour_ignores_another_factions_call() {
    let (mut world, _db, _l) = guard_world();
    {
        let mut t = clan_template(ORC_B_ID, &["ALL"]);
        t.clan_help_range = 300;
        world.data.npc_data.insert_for_test(t);
    }
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    strike(&mut world, PLAYER);

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "an ALL-clan neighbour does not answer an ORC caller"
    );
}

#[test]
fn a_clan_mate_already_fighting_is_left_alone() {
    // "Busy" has to be a *real* state: an Attack intention with no target
    // resolves straight back to Active on the next think, which would then
    // accept the call. So the mate is given its own live fight with the same
    // player, and the assertion is that the call adds no further hate on top.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    strike(&mut world, PLAYER);
    add_hate(&mut world, MATE_OID, PLAYER, 5.0, 10.0);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MATE_OID) {
        ai.intention = NpcIntention::Attack;
        ai.attack_timeout_tick = u64::MAX;
    }

    advance_world(&mut world, 20);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        5.0,
        "a clan-mate already in the fight must not have the call's hate stacked on top"
    );
}

/// Round 7: in this Java revision the faction block is in
/// `AttackableAI.onActionAttacked`, not `thinkAttack`. A mob that was hit
/// once and is now only chasing pulls nobody however long it thinks beside a
/// clan-mate; the next blow does.
#[test]
fn the_faction_is_called_on_a_blow_not_on_a_think() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);

    advance_world(&mut world, 30);
    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "thinking in the fight calls nobody"
    );

    strike(&mut world, PLAYER);
    assert!(
        hate_on(&world, MATE_OID, PLAYER) > 0.0,
        "the blow calls the clan-mate"
    );
}

/// Round 7: the attacker joins the attack-by list in `NpcStatus.reduceHp`,
/// after the blow has notified the AI, so the very first blow calls nobody
/// and the second does.
#[test]
fn the_first_blow_calls_nobody_the_second_does() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, GUARD_OID, ORC_A_ID, "Monster", 10, 100, 0, 0);
    add_test_npc(&mut world, MATE_OID, ORC_B_ID, "Monster", 10, 200, 0, 0);

    strike(&mut world, PLAYER);
    assert_eq!(hate_on(&world, MATE_OID, PLAYER), 0.0, "first blow");

    strike(&mut world, PLAYER);
    assert!(hate_on(&world, MATE_OID, PLAYER) > 0.0, "second blow");
}

/// Round 7: the call names the creature that struck, not the one the mob
/// hates most.
#[test]
fn the_call_names_the_striker_not_the_most_hated() {
    const OTHER: i32 = 2002;
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _out2 = ingame_caster(&mut world, 2, OTHER, 50, 0);
    engaged_pair(&mut world, ORC_B_ID, 200, 100.0);
    add_hate(&mut world, GUARD_OID, OTHER, 1.0, 10.0);

    strike(&mut world, OTHER);

    assert!(
        hate_on(&world, MATE_OID, OTHER) > 0.0,
        "the striker is called"
    );
    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "the most-hated player is not"
    );
}

// ---------------------------------------------------------------------------
// Faction calls on death (`Creature.doDie`'s "Clan help range aggro on kill").
//
// The distinguishing scenario for all of these: the mob is killed *outright*,
// with no think tick in between, so `thinkAttack`'s faction call cannot have
// run. That is what a high-level character farming low-level `[G]` mobs sees,
// and before this block existed such a pack never retaliated.

/// Place a mob and a clan-mate, then one-shot the mob through the real death
/// path. No `advance_world` — the victim never reaches a think.
fn one_shot_kill(world: &mut World, mate_npc_id: i32, mate_x: i32, killer: i32) {
    add_test_npc(world, GUARD_OID, ORC_A_ID, "Monster", 10, 100, 0, 0);
    add_test_npc(world, MATE_OID, mate_npc_id, "Monster", 10, mate_x, 0, 0);
    crate::game_loop::npc::npc_do_die(world, GUARD_OID, killer);
}

#[test]
fn a_one_shot_mob_still_calls_its_clan() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    one_shot_kill(&mut world, ORC_B_ID, 200, PLAYER);

    assert!(
        hate_on(&world, MATE_OID, PLAYER) > 0.0,
        "the clan-mate of a mob killed before its first think must still aggro the killer"
    );
    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MATE_OID)
            .unwrap()
            .intention,
        NpcIntention::Attack,
        "the recruit switches to the attack loop"
    );
}

#[test]
fn a_different_faction_ignores_a_death_call() {
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    one_shot_kill(&mut world, LONER_ID, 200, PLAYER);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "LIZARDMAN doesn't answer a dying ORC either"
    );
}

#[test]
fn a_death_call_does_not_reach_past_the_bare_help_range() {
    // Java's `doDie` block scans `getClanHelpRange()` flat — unlike
    // `thinkAttack`, it does *not* widen by the caller's collision radius. The
    // mate sits at 310 from the corpse: inside thinkAttack's 300 + 10 + 10, but
    // outside the death call's 300.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    one_shot_kill(&mut world, ORC_B_ID, 410, PLAYER);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "the on-death scan is the bare clanHelpRange"
    );
}

#[test]
fn a_gm_kill_calls_nobody() {
    // `!killer.getActingPlayer().isGM()` — a GM clearing a spawn must not leave
    // the whole camp aggroed behind them.
    let (mut world, _db, _l) = guard_world();
    world.data.admin = crate::data::AdminData::load_from(crate::data::DIST_GAME).into();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .access_level = 70;
    assert!(
        world
            .objects
            .get_component::<Player>(&PLAYER)
            .unwrap()
            .is_gm(&world.data),
        "fixture precondition: access level 70 is a GM"
    );

    one_shot_kill(&mut world, ORC_B_ID, 200, PLAYER);

    assert_eq!(
        hate_on(&world, MATE_OID, PLAYER),
        0.0,
        "a GM's kill calls no clan"
    );
}

#[test]
fn a_monster_killing_a_monster_calls_nobody() {
    // `killer.isPlayable()` — the killer here is another NPC (a summoned mob
    // finishing off a faction-mate, a scripted execution), which in Java calls
    // nobody.
    let (mut world, _db, _l) = guard_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID + 5, LONER_ID, "Monster", 10, 120, 0, 0);
    one_shot_kill(&mut world, ORC_B_ID, 200, NPC_OID + 5);

    assert_eq!(
        hate_on(&world, MATE_OID, NPC_OID + 5),
        0.0,
        "an NPC killer is not playable, so the faction is not called"
    );
}
