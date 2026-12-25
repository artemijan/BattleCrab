//! The think state machine: intention dispatch, `thinkActive`
//! (aggro-range scan / most-hated pick / drift home / random walk) and
//! `thinkAttack` (chase, swing, cast ladder), plus mob-group control.

use super::NPC_BOW_RANGE;
use super::RANDOM_WALK_RATE;
use super::ai_type_of;
use super::archer_backs_off;
use super::chase;
use super::check_hate;
use super::check_target;
use super::get_hating;
use super::guard_aggro_scan;
use super::move_npc_to;
use super::notices_target;
use super::npc_leash_return_home;
use super::players_in_range_los;
use super::raid_target_chaos;
use super::set_hate_for;
use super::shuffle_off_a_stacked_mob;
use super::stop_npc;
use super::summons_in_range_los;
use super::target_reconsider;
use crate::game_loop;
use crate::game_loop::{helpers, npc};
use data::model::components;
use data::npc_data::AiType;

use crate::game_loop::combat::ATTACK_TIMEOUT_TICKS;

use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;

use crate::game_loop::world::World;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::model::npc::NpcIntention;
use network::server_packets;
/// `thinkAttack`: a mob that cannot see its target walks towards it only from
/// closer than this (3D).
const CHASE_UNSEEN_RANGE: f64 = 6000.0;

/// `thinkActive`: `Rnd.get(500) == 0` — the idle mob's chance to forget who
/// attacked it.
const FORGET_ATTACKERS_RATE: i32 = 500;

/// `onActionThink`'s `_thinking` flag around the think body.
pub(super) fn think(world: &mut World, npc_oid: i32) {
    let was_thinking = set_thinking(world, npc_oid, true);
    think_body(world, npc_oid);
    if !was_thinking {
        set_thinking(world, npc_oid, false);
    }
}

/// Sets `NpcAi::thinking`, returning the old value.
pub(super) fn set_thinking(world: &mut World, npc_oid: i32, value: bool) -> bool {
    world
        .objects
        .get_component_mut::<NpcAi>(&npc_oid)
        .is_some_and(|ai| std::mem::replace(&mut ai.thinking, value))
}

fn think_body(world: &mut World, npc_oid: i32) {
    let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_oid) else {
        return;
    };
    if helpers::is_dead(world, npc_oid) {
        return;
    }
    // `disableCoreAI(true)`: `AttackableAI.onActionThink` still runs. Its
    // `thinkActive` scans, forgets, walks home, follows the leader and wanders
    // and only skips the attack order; its `thinkAttack` still runs the leash.
    // The friendly and summon AIs are not walked here: they stay off.
    let core_ai_off = core_ai_disabled(world, npc_oid);
    // A stunned/asleep/paralyzed mob does nothing at all — Java's `isDisabled()`
    // short-circuits `AttackableAI.onEvtThink`. A *rooted* one still thinks
    // (it can attack an adjacent target); the movement primitives refuse the
    // chase leg on their own.
    if game_loop::skills::abnormal::is_blocked_from_actions(world, npc_oid) {
        return;
    }
    // `FriendlyNpc` runs `FriendlyNpcAI`, not this one.
    if npc.friendly_ai(&world.data) {
        if core_ai_off {
            return;
        }
        super::friendly::think(world, npc_oid);
        return;
    }
    // Only the Attackable subtree has this AI; the slice narrows to monsters —
    // plus town `Guard`s (Java `Guard extends Attackable`, so they run this same
    // AI; they're what hunts PKs) and stationed siege guards (`Defender`) while
    // their castle's siege runs, which use the same scan/attack/chase to defend
    // against attackers. Both facts are memoized on the `Npc` core — no
    // template lookup on the every-NPC-every-second path.
    // A summon (`Servitor`/`Pet` templates, outside the Attackable subtree)
    // runs its own `SummonAI` below, so it passes this gate too: without it a
    // real summon never followed, fetched, walked up to an ordered skill or
    // dropped a dead target (only the tests' Monster-typed summons did).
    let summon = world
        .objects
        .has_component::<components::summons::ServitorOf>(&npc_oid);
    if !summon
        && !npc.attackable_ai(&world.data)
        && !(npc.is_defender(&world.data)
            && game_loop::siege::active_siege_guard_residence(world, npc_oid).is_some())
    {
        return;
    }
    // A servitor runs `SummonAI`, not `AttackableAI`: it trails its owner
    // instead of scanning for prey, and only fights what its owner points it
    // at. Once ordered, the ordinary attack think below drives it — "attack the
    // most-hated" is the right behaviour once the order has seeded the list.
    if summon {
        if core_ai_off {
            return;
        }
        // A fetch errand outranks trailing the owner, so it thinks first and
        // suppresses the follow while it is running.
        if game_loop::servitor::pet_pickup_think(world, npc_oid) {
            return;
        }
        // `SummonAI.thinkCast`: an ordered skill it is still walking up to
        // cast outranks both the follow and the attack.
        if game_loop::servitor::summon_cast_think(world, npc_oid) {
            return;
        }
        game_loop::servitor::servitor_follow_tick(world, npc_oid);
        if world
            .objects
            .get_component::<NpcAi>(&npc_oid)
            .is_some_and(|ai| ai.intention == NpcIntention::Attack)
        {
            think_attack(world, npc_oid);
        }
        return;
    }
    let Some(ai) = world.objects.get_component::<NpcAi>(&npc_oid) else {
        return;
    };
    match ai.intention {
        NpcIntention::Active => think_active(world, npc_oid),
        NpcIntention::Attack => think_attack(world, npc_oid),
        // `AttackableAI.onEvtThink`'s switch has no `AI_INTENTION_MOVE_TO`
        // case: a mob committed to a destination walk (today, a feared one)
        // thinks about nothing until it arrives. Without this arm the very
        // next think tick would re-issue a chase and cancel the flight.
        NpcIntention::MoveTo => {}
    }
}

/// `isCoreAIDisabled()`.
fn core_ai_disabled(world: &World, npc_oid: i32) -> bool {
    world
        .objects
        .has_component::<components::combat::CoreAiDisabled>(&npc_oid)
}

/// Make the mob attack `target`: seed dominant hate and enter the attack loop
/// (reuses `think_attack`, so chase + swing are the wild AI's).
pub(crate) fn seed_attack(world: &mut World, npc_oid: i32, target: i32) {
    let target_alive = world
        .objects
        .get_component::<components::stats::Vitals>(&target)
        .is_some_and(|v| !v.dead);
    if !target_alive {
        stop_npc(world, npc_oid);
        return;
    }
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
        aggro.0.entry(target).or_default().hate = 1_000_000.0;
    }
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.intention = NpcIntention::Attack;
        ai.attack_timeout_tick = u64::MAX; // commanded attacks don't time out
    }
    think_attack(world, npc_oid);
}

/// `AttackableAI.thinkActive`: tick `_globalAggro` toward 0, scan the aggro
/// range, pick the most hated, or drift back home.
pub(super) fn think_active(world: &mut World, npc_oid: i32) {
    let (aggressive, aggro_range) = {
        let npc_id = world
            .objects
            .get_component::<npc::Npc>(&npc_oid)
            .expect("caller checked")
            .npc_id;
        let ai = world
            .objects
            .get_component_mut::<NpcAi>(&npc_oid)
            .expect("caller checked");
        if ai.global_aggro != 0 {
            ai.global_aggro += if ai.global_aggro < 0 { 1 } else { -1 };
        }
        let t = world.data.npc_data.get(npc_id);
        // Java `npc.isAggressive()`: the explicit flag, not aggroRange —
        // nearly every passive mob in the datapack has an aggroRange too.
        //
        // `is_monster()` is the other half of the gate and it is load-bearing.
        // Java runs this scan for `isAggressive() || instanceof Guard`, but every
        // candidate then has to clear `isAggressiveTowards` → `isAutoAttackable`,
        // and `Player.isAutoAttackable` only returns true for an NPC attacker via
        // `attacker.isMonster()` — a `Guard` is an `Attackable`, not a `Monster`,
        // so it falls through the playable branches and returns false. The only
        // thing that makes a guard aggro a player is the `reputation < 0`
        // early-return in `isAggressiveTowards`, handled by `guard_aggro_scan`.
        // Town guards *are* `isAggressive="true"` in the datapack (all 186 of
        // them), so without this check every guard seeds hate on every lawful
        // player inside its 450-unit aggroRange and murders them.
        // `AttackableAI.autoAttackCondition`'s last gate before the
        // auto-attackable/line-of-sight test: `if (me.isChampion() &&
        // Config.CHAMPION_PASSIVE) return false`. With `ChampionPassive = True`
        // on this dist, a champion never seeds hate from the scan — it stands
        // where it spawned until something hits it, which is what stops a 10×-HP
        // mob from ambushing a passer-by.
        let champion_passive = world.cfg.champion.enable
            && world.cfg.champion.passive
            && world
                .objects
                .get_component::<npc::Npc>(&npc_oid)
                .is_some_and(|n| n.champion);
        (
            t.map(|t| t.is_monster() && t.is_aggressive && t.aggro_range > 0)
                .unwrap_or(false)
                && !champion_passive
                // Java `Monster.isAggressive()`'s second term: a monster under
                // the `PASSIVE` flag (Veil 106, Requiem 1049) stops aggroing
                // whatever its template says (G34 S3).
                && !game_loop::skills::abnormal::is_pacified(world, npc_oid),
            t.map(|t| t.aggro_range).unwrap_or(0),
        )
    };
    let Some(region) = position::region_cell_of(world, npc_oid) else {
        return;
    };

    // `thinkActive` reads `_globalAggro` once, after the tick above, and wraps
    // *both* the aggro scan and the most-hated/attack decision in the same
    // `if (_globalAggro >= 0)`. While the counter is negative the mob is calm:
    // it neither seeds hate from proximity nor acts on hate it already carries
    // — the latter matters because hate can arrive without ever clearing the
    // counter (a faction call, a minion's master relaying, a script seeding the
    // list), and with only the scan gated a mob holding >10 hate would charge
    // straight out of its calm window. Java's `return` also sits *inside* that
    // block, so a calm mob falls through to the idle branches below and keeps
    // drifting/random-walking home rather than standing frozen over its list.
    let global_aggro = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .map(|ai| ai.global_aggro)
        .unwrap_or(0);

    // `if (npc.isFakePlayer() && npc.isAggressive())`: a fake player picks its
    // own fights, and none of the scans below run for it.
    let fake_aggressive = game_loop::npc::fake_player::is_fake(world, npc_oid)
        && world
            .objects
            .get_component::<npc::Npc>(&npc_oid)
            .and_then(|n| n.template(&world.data))
            .is_some_and(|t| t.is_monster() && t.is_aggressive)
        && !game_loop::skills::abnormal::is_pacified(world, npc_oid);
    // With a drop list (`FakePlayerCanPickup`) it goes after its loot instead.
    if fake_aggressive
        && global_aggro >= 0
        && !game_loop::npc::fake_player::think_pickup(world, npc_oid)
    {
        game_loop::npc::fake_player::pick_target(world, npc_oid, aggro_range);
    }

    // Aggro-range scan (`isAggressiveTowards` narrowed: alive, in range,
    // geodata-visible; invisibility/silent-move/GM states don't exist).
    if aggressive && !fake_aggressive && global_aggro >= 0 {
        let (nx, ny, nz) = {
            let pos = position::position(world, npc_oid);
            (pos.x, pos.y, pos.z)
        };
        let mut in_range =
            players_in_range_los(world, npc_oid, region, nx, ny, nz, aggro_range as f64);
        // Stealth / fake death (`isAggressiveTowards`).
        in_range.retain(|&pid| notices_target(world, npc_oid, pid));
        // `ON_NPC_HATE`: a script may refuse a player before the hate lands
        // (the Prison Guards ignore anyone without the race timer).
        let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
        in_range.retain(|&pid| {
            game_loop::quests::dispatch::notify_npc_hate(world, npc_oid, npc_id, pid)
        });
        let mut newly_seen: Vec<i32> = Vec::new();
        if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
            for player_oid in in_range {
                // `addDamageHate(t, 0, 0)` → first sight seeds 1 hate.
                let entry = aggro.0.entry(player_oid).or_default();
                if entry.hate == 0.0 {
                    entry.hate = 1.0;
                    newly_seen.push(player_oid);
                }
            }
        }
        // `onAggroRangeEnter` for the scripts that registered this monster
        // (the Primeval Isle Tyrannosaurus's curiosity pause).
        if !newly_seen.is_empty() {
            let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
            for player_oid in newly_seen {
                game_loop::quests::notify_aggro_range_enter(world, npc_oid, npc_id, player_oid);
                game_loop::npc::bosses::queen_ant::on_aggro_range_enter(
                    world, npc_oid, npc_id, player_oid,
                );
            }
        }
        // The scan takes every `Playable` in range, so an owned summon is
        // noticed on its own. Its first sight seeds 1 hate (`addDamageHate(t,
        // 0, 0)` with no player behind it) and raises no `onAggroRangeEnter`;
        // `ON_NPC_HATE` is asked about the owner, the player Java means.
        let mut summons = summons_in_range_los(world, npc_oid, region, (nx, ny, nz), aggro_range);
        summons.retain(|&summon| {
            let owner = game_loop::servitor::owner_of(world, summon).unwrap_or(0);
            game_loop::quests::dispatch::notify_npc_hate(world, npc_oid, npc_id, owner)
        });
        set_hate_for(world, npc_oid, summons);
        // …and every fake player it may attack.
        game_loop::npc::fake_player::notice_fake_players(world, npc_oid, f64::from(aggro_range));
    }

    // Town guards hunt PKs (`isAggressiveTowards`, the `me instanceof Guard`
    // branch): a guard aggros a player with **negative reputation** inside a
    // *hardcoded* 500 units — Java uses the literal, not the template's
    // `aggroRange` (which is 450 on the stock guards), and does it regardless of
    // the `isAggressive` flag. A lawful player is ignored, which is what makes
    // this a PK-hunting rule rather than general aggression — and it is the
    // *only* way a guard aggros a player, since the generic scan above is
    // monster-only (see the `is_monster()` note there).
    // Like every other scan it waits out the calm window (`_globalAggro >= 0`).
    if global_aggro >= 0
        && !fake_aggressive
        && world
            .objects
            .get_component::<npc::Npc>(&npc_oid)
            .is_some_and(|n| n.is_guard(&world.data))
    {
        guard_aggro_scan(world, npc_oid, region);
        // With `GuardAttackAggroMob`, the aggressive monsters around it too.
        super::perception::guard_mob_scan(world, npc_oid, region);
        // The guard's scan takes fake players too, within its 500.
        game_loop::npc::fake_player::notice_fake_players(world, npc_oid, 500.0);
    }

    // Siege guards (`Defender`) defend the castle: they aggro their employer's
    // enemies within aggro range regardless of the `isAggressive` flag (Java
    // `SiegeGuardAI` — the guard's own aggro scan). Reuses the hate → attack →
    // chase machinery below. `aggro_range` comes from the template (1000 for the
    // stock guards); the enemy filter (anyone but a defender of this castle) is
    // `attackable_siege_guard`.
    if aggro_range > 0
        && let Some(_castle) = game_loop::siege::active_siege_guard_residence(world, npc_oid)
    {
        let (nx, ny, nz) = {
            let pos = position::position(world, npc_oid);
            (pos.x, pos.y, pos.z)
        };
        let mut in_range =
            players_in_range_los(world, npc_oid, region, nx, ny, nz, aggro_range as f64);
        // Keep only actual enemies (attackers / non-defenders).
        in_range.retain(|&pid| game_loop::siege::attackable_siege_guard(world, npc_oid, pid));
        in_range.retain(|&pid| notices_target(world, npc_oid, pid));
        set_hate_for(world, npc_oid, in_range);
    }

    // Chose a target from the aggro list (`getMostHated`, after the
    // per-entry `checkHate` liveness/region test). Inside the calm gate, as in
    // Java — `return` included.
    if global_aggro >= 0 {
        check_hate(world, npc_oid);
        let hated = world
            .objects
            .get_component::<AggroList>(&npc_oid)
            .and_then(AggroList::most_hated);
        // `if ((hated != null) && !npc.isCoreAIDisabled())`: with the core
        // AI off, a hated target is no reason to stop; the idle branches run.
        if let Some(target) = hated.filter(|_| !core_ai_disabled(world, npc_oid)) {
            // `getHating(hated)`: strikes a hidden, invulnerable or
            // spawn-protected player off the list on the way.
            let aggro = get_hating(world, npc_oid, target);
            if aggro + global_aggro as f64 > 0.0 {
                if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
                    ai.intention = NpcIntention::Attack;
                    ai.attack_timeout_tick = world.tick + ATTACK_TIMEOUT_TICKS;
                }
                super::set_running(world, npc_oid);
            }
            return;
        }
    }

    // "Chance to forget attackers after some time": at full HP and MP, a mob
    // that someone has attacked (`getAttackByList()`, the damage tally here)
    // drops its whole list on a 1-in-500 roll.
    let full = world
        .objects
        .get_component::<components::stats::Vitals>(&npc_oid)
        .is_some_and(|v| v.cur_hp >= f64::from(v.max_hp) && v.cur_mp >= f64::from(v.max_mp));
    let attacked = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .is_some_and(|a| a.0.values().any(|i| i.damage > 0.0));
    if full && attacked && world.roll(FORGET_ATTACKERS_RATE) == 0 {
        super::clear_aggro(world, npc_oid);
    }

    // `if (!npc.canReturnToSpawnPoint()) return;` — ahead of walking home, the
    // minion follow and the random walk alike.
    if !npc::spawn_scripts::returns_home(world, npc_oid) {
        return;
    }

    // `getTarget().isPlayer() && getTarget().asPlayer().isAlikeDead()`: the
    // AI's target (`NpcAi.target`, which a kill leaves on the corpse) is a
    // dead or feigning player. "Do not leave dead player": such a mob stays
    // put — after the walk home below, which a corpse only stops with
    // `AttackablesCampPlayerCorpses` (False on the dist) — and neither follows
    // its leader nor wanders.
    let target = world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .map_or(0, |ai| ai.target);
    let dead_player_target = target != 0
        && world.objects.has_component::<data::model::Player>(&target)
        && helpers::is_alike_dead(world, target);

    // A minion has no spawn of its own (`MinionList.initializeNpc` never sets
    // one), so it neither walks home nor wanders: it keeps to its leader while
    // the leader lives, and otherwise stands.
    if let Some(&npc::minions::MinionOf(leader)) = world
        .objects
        .get_component::<npc::minions::MinionOf>(&npc_oid)
    {
        let leader_alive = world
            .objects
            .get_component::<components::stats::Vitals>(&leader)
            .is_some_and(|v| !v.dead)
            && !helpers::is_alike_dead(world, leader);
        if leader_alive && !dead_player_target {
            follow_leader(world, npc_oid, leader);
        }
        return;
    }

    // No target: either return to the spawn anchor when drifted too far
    // (`Config.MAX_DRIFT_RANGE`), or — while inside that radius — take an
    // occasional random walk (`AttackableAI.thinkActive`'s two idle branches).
    let max_drift = world.cfg.npc.max_drift_range as f64;
    let (x, y, z, spawn, moving, can_move, random_walk) = {
        let npc = &world
            .objects
            .get_component::<npc::Npc>(&npc_oid)
            .expect("npc");
        let pos = world
            .objects
            .get_component::<components::space::Position>(&npc_oid)
            .expect("caller checked");
        let t = npc.template(&world.data);
        let can_move = t.map(|t| t.can_move).unwrap_or(false);
        // Java `isRandomWalkingEnabled()`: the template flag (minions/walking-
        // route targets that clear it at runtime aren't in the monster slice).
        //
        // `RaidBoss.onSpawn` turns it off after `Npc.onSpawn` has set it from
        // the template, so a raid boss never wanders. `GrandBoss.onSpawn`
        // turns it off *before* `super.onSpawn()`, which sets it back from
        // the template: Java's grand bosses wander though the code means them
        // not to (J, fixed: neither does).
        let random_walk = t.map(|t| t.random_walk && !t.is_raid()).unwrap_or(false);
        // `ai/others/Spawns/NoRandomActivity` can clear it per NPC.
        let random_walk = npc::spawn_scripts::random_walk_enabled(world, npc_oid, random_walk);
        (
            pos.x,
            pos.y,
            pos.z,
            npc.spawn_loc,
            world
                .objects
                .has_component::<components::space::Movement>(&npc_oid),
            can_move,
            random_walk,
        )
    };
    if !can_move || moving {
        return;
    }
    let dist_sq = ((spawn.0 - x) as f64).powi(2) + ((spawn.1 - y) as f64).powi(2);
    // The walk home's target legs: `getTarget() == null ||
    // getTarget().isInvisible() || (getTarget().isPlayer() &&
    // !ATTACKABLES_CAMP_PLAYER_CORPSES && getTarget().asPlayer().isAlikeDead())`.
    // Any other target — a player it gave up on at the attack timeout, the
    // creature it last buffed, a corpse with the key on — keeps the mob where
    // it is. (An id no longer in the world is no target: Java's forget would
    // have cleared it.)
    let invisible = |t: i32| {
        world
            .objects
            .get_component::<data::model::components::player::AdminFlags>(&t)
            .is_some_and(|f| f.hidden)
            || world
                .objects
                .has_component::<components::space::HiddenNpc>(&t)
    };
    let holds_target = target != 0
        && crate::game_loop::space::position::region_cell_of(world, target).is_some()
        && !invisible(target)
        && !(dead_player_target && !world.cfg.npc.attackables_camp_player_corpses);
    if dist_sq > max_drift * max_drift && !holds_target {
        // `!npc.isWalker()`: a route NPC's way home is its route. And
        // `onIntentionMoveTo` refuses a caster.
        if world
            .objects
            .has_component::<npc::walkers::WalkState>(&npc_oid)
            || world
                .objects
                .has_component::<components::combat::Casting>(&npc_oid)
        {
            return;
        }
        // Drifted out of range with no target held: `npc.setWalking();
        // npc.returnHome()` — `Attackable.returnHome` clears the aggro list
        // and sets `MOVE_TO` the spawn, which nothing re-thinks until the
        // walk ends.
        super::set_walking(world, npc_oid);
        super::clear_aggro(world, npc_oid);
        super::set_move_to_intention(world, npc_oid, spawn.0, spawn.1, spawn.2);
    } else if dead_player_target {
        // "Do not leave dead player".
    } else if random_walk && world.roll(RANDOM_WALK_RATE) == 0 {
        // The random-walk roll first offers the mob its buffs; one that finds
        // a target ends the think.
        if npc::cast::try_idle_buff(world, npc_oid, false) {
            return;
        }
        random_walk_move(world, npc_oid, (x, y, z), spawn);
    }
}

/// `thinkActive`'s "Minions following leader": keep within 200 of the leader
/// (500 for a raid boss's escort), in step with its gait; past that, head for
/// Java's odd point near it (`x1 = Rnd(60, 2·offset)`, `y1 = √(Rnd(x1,
/// 2·offset)² − x1²)`, each folded back by `offset` or `minRadius` 30), and
/// within it try the buffs on the 1-in-30 roll.
fn follow_leader(world: &mut World, npc_oid: i32, leader: i32) {
    const MIN_RADIUS: i32 = 30;
    let offset = if npc::minions::is_raid_minion(world, npc_oid) {
        500
    } else {
        200
    };
    let leader_running = world
        .objects
        .get_component::<components::stats::Speeds>(&leader)
        .is_some_and(|s| s.running);
    if leader_running {
        super::set_running(world, npc_oid);
    } else {
        super::set_walking(world, npc_oid);
    }
    let (Some(me), Some(lead)) = (
        maybe_position(world, npc_oid),
        maybe_position(world, leader),
    ) else {
        return;
    };
    let dist_sq = f64::from(lead.x - me.x).powi(2) + f64::from(lead.y - me.y).powi(2);
    if dist_sq > f64::from(offset * offset) {
        // `Rnd.get(min, max)` is inclusive of `max`.
        let x1 = MIN_RADIUS * 2 + world.roll(offset * 2 - MIN_RADIUS * 2 + 1);
        let y1 = x1 + world.roll(offset * 2 - x1 + 1);
        let y1 = (f64::from(y1).powi(2) - f64::from(x1).powi(2)).sqrt() as i32;
        let fold = |base: i32, d: i32| {
            if d > offset + MIN_RADIUS {
                base + d - offset
            } else {
                base - d + MIN_RADIUS
            }
        };
        let (tx, ty) = (fold(lead.x, x1), fold(lead.y, y1));
        move_npc_to(world, npc_oid, tx, ty, lead.z);
    } else if world.roll(RANDOM_WALK_RATE) == 0 {
        // No `return` in Java's minion loop: every buff that finds a target.
        npc::cast::try_idle_buff(world, npc_oid, true);
    }
}

/// `AttackableAI.thinkActive`'s random-walk branch: pick a point within
/// `MAX_DRIFT_RANGE` of the spawn anchor, geo-clamp the straight line to it,
/// and walk there — but only if the clamped spot is still within drift range.
fn random_walk_move(world: &mut World, npc_oid: i32, cur: (i32, i32, i32), spawn: (i32, i32, i32)) {
    let drift = world.cfg.npc.max_drift_range;
    // `npc.isInsideRadius2D(spawn, MAX_DRIFT_RANGE)` (strictly inside). A mob
    // outside it — one whose live target kept it from walking home — heads
    // for the spawn point itself.
    let inside = f64::from(cur.0 - spawn.0).hypot(f64::from(cur.1 - spawn.1)) < f64::from(drift);
    let (x1, y1, z1) = if inside {
        // Java: deltaX ∈ [0, 2·drift); deltaY ∈ [deltaX, 2·drift]
        // (Rnd.get(min,max) is inclusive of max); then deltaY =
        // √(deltaY² − deltaX²) so the offset lands on a quarter arc of the
        // drift circle around the spawn point.
        let delta_x = world.roll(drift * 2);
        let delta_y = delta_x + world.roll(drift * 2 - delta_x + 1);
        let delta_y =
            (((delta_y as f64).powi(2) - (delta_x as f64).powi(2)).max(0.0)).sqrt() as i32;
        // Java uses the NPC's current z, not the spawn z.
        (
            (delta_x + spawn.0) - drift,
            (delta_y + spawn.1) - drift,
            cur.2,
        )
    } else {
        spawn
    };

    let (vx, vy, vz) = world
        .geo_of(npc_oid)
        .get_valid_location(cur.0, cur.1, cur.2, x1, y1, z1);
    // `Util.calculateDistance(spawn, moveLoc) <= MAX_DRIFT_RANGE`.
    let from_spawn_sq = ((vx - spawn.0) as f64).powi(2) + ((vy - spawn.1) as f64).powi(2);
    if from_spawn_sq <= (drift as f64) * (drift as f64) {
        move_npc_to(world, npc_oid, vx, vy, vz);
    }
}

/// `DistrustAI.thinkAttack`, which replaces the whole of `AttackableAI`'s
/// while a `Distrust` debuff holds: no hate, leash, faction call or cast. A
/// dead forced target sends the NPC back to ACTIVE; otherwise it closes to
/// its attack range plus the target's collision radius (3D), and swings once
/// it can see the target. The casting guard above still applies, standing in
/// for `doAutoAttack`'s own refusal mid-cast.
fn think_attack_distrusted(world: &mut World, npc_oid: i32, forced: i32) {
    let alive = world
        .objects
        .get_component::<components::stats::Vitals>(&forced)
        .is_some_and(|v| !v.dead);
    // `DistrustAI.thinkAttack`'s `setIntention(ACTIVE)`: the gait stays as
    // it was (only `Distrust.onExit` sets walking).
    if !alive {
        super::set_active_intention(world, npc_oid);
        return;
    }
    let (Some(attacker), Some(victim)) = (
        game_loop::combat::combatant(world, npc_oid),
        game_loop::combat::combatant(world, forced),
    ) else {
        super::set_active_intention(world, npc_oid);
        return;
    };
    let range = attacker.atk_range as f64 + victim.collision_radius;
    let (Some(npos), Some(tpos)) = (
        maybe_position(world, npc_oid),
        maybe_position(world, forced),
    ) else {
        return;
    };
    let dist = (f64::from(tpos.x - npos.x).powi(2)
        + f64::from(tpos.y - npos.y).powi(2)
        + f64::from(tpos.z - npos.z).powi(2))
    .sqrt();
    if dist > range {
        chase(world, npc_oid, forced, range);
        return;
    }
    if !crate::game_loop::space::position::can_see_object(world, npc_oid, &npos, forced, &tpos) {
        return;
    }
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&npc_oid)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    if mid_swing {
        return;
    }
    game_loop::combat::do_auto_attack(world, npc_oid, forced);
}

/// `AttackableAI.thinkAttack`: validate the hated target, time out, chase,
/// swing.
pub(super) fn think_attack(world: &mut World, npc_oid: i32) {
    let now = world.tick;

    // `thinkAttack`'s very first line: `if ((npc == null) || npc.isCastingNow())
    // return;`. A mob mid-cast does nothing else — no faction call, no chase,
    // no swing — until the cast resolves. It went missing twice over, and each
    // time a different tail of the think ran anyway: the 1 s think landing
    // inside a 2 s cast fell through to the **swing** tail and the mob attacked
    // while casting, and it fell through to the **range** tail and re-issued
    // `chase()` every second, so the mob sprinted at its target with the cast
    // bar still up. Note `try_cast` above does refuse a second concurrent cast,
    // but it reports that as `false` = "no cast this think", which is exactly
    // what lets the caller carry on into both tails.
    if world
        .objects
        .has_component::<components::combat::Casting>(&npc_oid)
    {
        return;
    }

    if let Some(&components::combat::DistrustTarget(forced)) =
        world
            .objects
            .get_component::<components::combat::DistrustTarget>(&npc_oid)
    {
        think_attack_distrusted(world, npc_oid, forced);
        return;
    }

    // Chase leash (`AttackableAI.thinkAttack` `AGGRO_DISTANCE_CHECK`): a monster
    // dragged farther than the configured range from its spawn drops all aggro,
    // heals to full and walks home (MOVE_TO the spawn) with its escort. On (2000/4000 units) on
    // this dist. Guards/defenders, route walkers and grand bosses are exempt.
    if world.cfg.npc.aggro_distance_check_enabled && npc_leash_return_home(world, npc_oid) {
        return;
    }
    // `if (npc.isCoreAIDisabled()) return;` — after the leash.
    if core_ai_disabled(world, npc_oid) {
        return;
    }

    check_hate(world, npc_oid);
    let target = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .and_then(AggroList::most_hated);
    // `if (target == null) { setIntention(ACTIVE); return; }` — the gait
    // is left to `thinkActive` (its walk home sets walking; a random walk
    // keeps whatever gait the fight left).
    let Some(target_oid) = target else {
        super::set_active_intention(world, npc_oid);
        return;
    };

    // `if (getTarget() != target) setTarget(target)`: the AI's target is the
    // most-hated it acts on, which a blow taken compares against
    // (`onActionAttacked`'s re-think).
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&npc_oid) {
        ai.target = target_oid;
    }

    // Target dead or gone → stop hating it (next think re-evaluates).
    let target_alive = world
        .objects
        .get_component::<components::stats::Vitals>(&target_oid)
        .is_some_and(|v| !v.dead);
    if !target_alive {
        if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc_oid) {
            aggro.0.remove(&target_oid);
        }
        return;
    }

    // Attack timeout (`thinkAttack`): give up the hunt — back to the scan
    // loop at walking speed. Java does *not* clear the aggro list here (the
    // `checkHate` region test is what ultimately forgets a vanished target);
    // instead a monster still mid-combat — or one nobody is left watching —
    // teleports straight back to its spawn
    // (`npc.teleToLocation(npc.getSpawn(), false)`).
    if world
        .objects
        .get_component::<NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.attack_timeout_tick < now)
    {
        // `if (!_actor.isFakePlayer()) npc.setWalking()`.
        super::set_active_unless_fake(world, npc_oid);
        let Some(npc) = world.objects.get_component::<npc::Npc>(&npc_oid) else {
            return;
        };
        let spawn = npc.spawn_loc;
        let is_monster = npc.template(&world.data).is_some_and(|t| t.is_monster());
        // `npc.isInCombat()` = `AttackStanceTaskManager.hasAttackStanceTask`.
        // Being *attacked* re-arms the attack timeout, so at this point only
        // the mob's own recent swings can still hold the stance.
        let in_combat = game_loop::combat::has_attack_stance(world, npc_oid);
        let players_visible = {
            let Some(region) = position::region_cell_of(world, npc_oid) else {
                return;
            };
            // Index-derived (≤9 cells); like the sweep it replaced, unattended
            // shops count — a mob doesn't teleport home over an offline store.
            world.players_visible_from(region).next().is_some()
        };
        // `npc.getSpawn() != null`: a minion has no spawn of its own
        // (`MinionList.initializeNpc` never sets one), so it stays put.
        let has_spawn = !world
            .objects
            .has_component::<npc::minions::MinionOf>(&npc_oid);
        if is_monster
            && has_spawn
            && helpers::instance_of(world, npc_oid) == 0
            && (in_combat || !players_visible)
        {
            let heading = world
                .objects
                .get_component::<components::space::Position>(&npc_oid)
                .map(|p| p.heading)
                .unwrap_or(0);
            npc::relocate_npc(world, npc_oid, spawn.0, spawn.1, spawn.2, heading);
        }
        return;
    }

    // Mid-swing. In Java this is **not** a `thinkAttack` gate: the guard lives
    // in `Creature.doAutoAttack` (`isAttackDisabled()` = `isAttackingNow() ||
    // isDisabled()`), so a mob whose swing is still winding down keeps
    // thinking — it calls its faction, walks, and above all *casts*; only the
    // next swing is refused.
    //
    // Returning here instead cost the cast ladder most of its rolls. The AI
    // thinks once a second, plus once at each swing's end
    // (`ScheduledTask::NpcAttackReady`), but with this gate on top every
    // periodic think inside the swing window died before the ladder — leaving
    // exactly one `hasSkillChance()` roll per swing. At Porta's (20213) 253
    // atk. spd. that is one roll per ~2 s against Java's one per second, and
    // since the roll is only ~11 %, opportunities came ~18 s apart while its
    // Stun (4073) cooled down in 6 — so the SHORT_RANGE rung always had Stun
    // ready and the GENERAL rung that holds Summon (4161) was never reached.
    // Measured over 300 s of melee: 11 stuns, 0 summons.
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&npc_oid)
        .is_some_and(|st| st.attack_end_tick > now);

    // "Actor should be able to see target" (`thinkAttack`'s geodata gate): a
    // sight line cut by a wall or a tower floor means no faction call, no
    // cast, no swing and — crucially — no straight-line chase. Java issues
    // `moveTo(target)`, an ordinary geo-validated walk that clamps at the
    // last walkable cell and falls back to the path worker (the stairs
    // route), then returns. Without this gate a mob whose hated target
    // climbed to another level engages straight through the geometry.
    {
        let (Some(npos), Some(tpos)) = (
            maybe_position(world, npc_oid),
            maybe_position(world, target_oid),
        ) else {
            return;
        };
        if !crate::game_loop::space::position::can_see_object(
            world, npc_oid, &npos, target_oid, &tpos,
        ) {
            // `if (_actor.calculateDistance3D(target) < 6000) moveTo(target);`
            let dist_sq = f64::from(tpos.x - npos.x).powi(2)
                + f64::from(tpos.y - npos.y).powi(2)
                + f64::from(tpos.z - npos.z).powi(2);
            let can_move = npc::npc_template(world, npc_oid).is_some_and(|t| t.can_move);
            if can_move && dist_sq < CHASE_UNSEEN_RANGE * CHASE_UNSEEN_RANGE {
                move_npc_to(world, npc_oid, tpos.x, tpos.y, tpos.z);
            }
            return;
        }
    }

    // The SUICIDE block comes straight after the geodata gate. The faction call
    // is not here: in this Java revision it lives in `onActionAttacked`, so it
    // fires on the blow (`faction::faction_call_on_attacked`), not on every
    // think of the fight.
    if npc::cast::try_suicide(world, npc_oid, target_oid) {
        return;
    }

    // The three movement blocks Java runs between the SUICIDE block and the
    // cast ladder. Each one ends the think when it fires.
    if shuffle_off_a_stacked_mob(world, npc_oid, target_oid) {
        return;
    }
    if archer_backs_off(world, npc_oid, target_oid) {
        return;
    }
    // Raid/minion target chaos can swap the target out from under the rest of
    // this think, so it is re-read afterwards rather than reusing `target_oid`.
    if raid_target_chaos(world, npc_oid) {
        return;
    }

    // Cast before closing distance — Java's "Cast skills" block sits between
    // the target checks and the range/move tail, so a caster that launched a
    // spell this think neither chases nor swings.
    if npc::cast::try_cast(world, npc_oid, target_oid) {
        return;
    }

    let Some(attacker) = game_loop::combat::combatant(world, npc_oid) else {
        return;
    };
    let Some(victim) = game_loop::combat::combatant(world, target_oid) else {
        return;
    };
    // `int range = npc.getPhysicalAttackRange() + combinedCollision; if
    // (getAiType() == ARCHER) range = 850 + combinedCollision;` — an archer
    // mob's *engagement* range is the flat bow range, not its template
    // `<attack range>` (40 on most of them). Without the override all 220
    // ARCHER templates on this dist walked into melee before shooting.
    //
    // `if (npc.isMoving()) range *= 2;` comes first: a mob still on the move
    // engages at twice its reach, so a runner is struck as the chaser closes
    // rather than only once it has stopped beside them.
    let combined_collision = attacker.collision_radius + victim.collision_radius;
    let moving = world
        .objects
        .has_component::<components::space::Movement>(&npc_oid);
    let reach = if ai_type_of(world, npc_oid) == AiType::Archer {
        NPC_BOW_RANGE as f64 + combined_collision
    } else if moving {
        (attacker.atk_range as f64 + combined_collision) * 2.0
    } else {
        attacker.atk_range as f64 + combined_collision
    };
    let dist_sq =
        ((victim.x - attacker.x) as f64).powi(2) + ((victim.y - attacker.y) as f64).powi(2);

    let can_move = world
        .objects
        .get_component::<npc::Npc>(&npc_oid)
        .expect("npc")
        .template(&world.data)
        .map(|t| t.can_move)
        .unwrap_or(false);
    // Out of range: close, or — when the target has become unreachable — pick
    // another. `checkTarget` only fails for a dead target or an *immobilised*
    // mob that can't close (Java gates its range/LOS test on
    // `npc.isMovementDisabled()`), which is precisely the case that used to
    // leave a rooted mob standing still forever instead of switching to
    // whoever else was hitting it.
    //
    // Java then falls straight through to `doAutoAttack` with the new pick,
    // without re-testing the range — so does this.
    let mut target_oid = target_oid;
    if dist_sq > reach * reach {
        if can_move && check_target(world, npc_oid, target_oid) {
            chase(world, npc_oid, target_oid, reach);
            return;
        }
        match target_reconsider(world, npc_oid) {
            Some(t) => target_oid = t,
            None => return,
        }
    }

    // `Creature.doAutoAttack`'s `isAttackDisabled()` refusal — the swing that
    // is still running blocks the next one, and nothing else.
    if mid_swing {
        return;
    }

    // In reach: stop and swing.
    if world
        .objects
        .has_component::<components::space::Movement>(&npc_oid)
    {
        world
            .objects
            .remove_component::<components::space::Movement>(&npc_oid);
        let (Some(pos), Some(region)) = (
            maybe_position(world, npc_oid),
            position::region_cell_of(world, npc_oid),
        ) else {
            return;
        };
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::stop_move(npc_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    game_loop::combat::do_auto_attack(world, npc_oid, target_oid);
}
