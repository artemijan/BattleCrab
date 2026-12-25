//! Antharas (`ai/bosses/Antharas`) — the minion escalation.
//!
//! Antharas's pressure comes from adds that arrive every five minutes in
//! **growing waves**, capped so the lair cannot be flooded without bound. He
//! also heals himself harder the lower his health (`SET_REGEN`) and resets the
//! whole fight if left alone for fifteen minutes (`CHECK_ATTACK`).
//!
//! After a Terror (4108 / 5092) he walks into the middle of the nest and calls
//! a sandstorm of Dragon Bombers (`TID_USED_FEAR` and the fear-move timers),
//! which run for the walls and blow up on whoever they meet.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::hp_pair;
use crate::game_loop::helpers::in_zone;
use crate::game_loop::npc::bosses::common::players_in_lair_oids;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::game_loop::world::World;
use data::model::components::combat::CoreAiDisabled;

pub const ANTHARAS: i32 = 29068;
pub(crate) const BEHEMOTH: i32 = 29069;
const TERASQUE: i32 = 29190;

/// The four `SET_REGEN` skills, weakest first — Antharas casts the one for his
/// current HP band (`≥75%` → 4125, then 4239 / 4240 / 4241 as he weakens).
const REGEN_SKILLS: [i32; 4] = [4125, 4239, 4240, 4241];
/// The `SET_REGEN` / `CHECK_ATTACK` beats (Java 60 s).
const MINUTE_TICKS: u64 = 600;
/// `_lastAttack + 900000` — 15 idle minutes reset the fight.
const RESET_IDLE_TICKS: u64 = 9_000;
/// Where the reset parks Antharas (Java's `teleToLocation(185708, …)`), also
/// his `CLEAR_STATUS` respawn point.
pub(crate) const ANTHARAS_HOME: (i32, i32, i32) = (185_708, 114_298, -8_221);
/// Where `onAttack` dumps someone striking Antharas in invalid conditions.
const INVALID_ATTACK_EXIT: (i32, i32, i32) = (80_464, 152_294, -3_534);

/// The four-state ladder (Java `GrandBossManager` statuses for Antharas).
pub const DORMANT: i32 = 0;
pub const WAITING: i32 = 1;
pub const IN_FIGHT: i32 = 2;
pub const DEAD: i32 = 3;

/// Where an admitted player lands: `(179700+rnd(700), 113800+rnd(2100), -7709)`.
const ENTRY_POINT: (i32, i32, i32) = (179700, 113800, -7709);
/// `SPAWN_ANTHARAS`: the boss teleports to the fight platform.
const FIGHT_POINT: (i32, i32, i32, i32) = (181323, 114850, -7623, 32542);
/// `teleportOut`: `(79800+rnd(600), 151200+rnd(1100), -3534)` — Giran side.
const EXIT_POINT: (i32, i32, i32) = (79800, 151200, -3534);

/// `startQuestTimer("SPAWN_MINION", 300000, …)` — a wave every five minutes.
const WAVE_INTERVAL_SECS: u64 = 300;
/// The multiplier grows to at most 4, so waves top out at 8 adds.
const MAX_MULTIPLIER: i32 = 4;
/// `getRandom(100) > 10` — the multiplier grows on ~89% of waves.
const GROWTH_ROLL_ABOVE: i32 = 10;

/// Antharas's minion bookkeeping (Java's `_minionCount` / `minionMultipler`
/// statics — per-boss here rather than global, since two Antharas instances
/// sharing one counter is a bug waiting to happen).
///
/// Both start at 0 (`resetFightState`): the first two waves are a single pair
/// each, since only a multiplier above 1 buys a bigger wave.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default)]
pub struct AntharasMinions {
    pub count: i32,
    pub multiplier: i32,
}

/// The tick the current wave chain was armed on. Java cancels the
/// `SPAWN_MINION` quest timer when a fight ends; the port's scheduler has no
/// cancel, so each beat carries its chain's tick and a restarted fight's new
/// chain leaves the old beat (still pending after an admin abort) inert.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct AntharasWaveChain(pub u64);

/// A scheduled wave beat: only the current chain's runs.
pub(crate) fn handle_wave_beat(world: &mut World, antharas_oid: i32, armed: u64) {
    let current = world
        .objects
        .get_component::<AntharasWaveChain>(&antharas_oid)
        .map(|c| c.0);
    if current.is_none_or(|c| c == armed) {
        handle_wave(world, antharas_oid);
    }
}

/// Arm the first wave.
pub(crate) fn begin_waves(world: &mut World, antharas_oid: i32) {
    if world
        .objects
        .get_component::<AntharasMinions>(&antharas_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&antharas_oid, AntharasMinions::default());
    }
    let armed = world.tick;
    world
        .objects
        .add_components(&antharas_oid, AntharasWaveChain(armed));
    world.scheduler.schedule(
        world.tick + WAVE_INTERVAL_SECS * TICKS_PER_SECOND,
        ScheduledTask::AntharasMinionWave {
            antharas_oid,
            armed,
        },
    );
}

/// One wave.
///
/// The ladder is cap-aware, and the steps are **not** interchangeable:
///
/// 1. Room for a full wave (`count < 100 - multiplier*2`) → `multiplier` pairs.
/// 2. Else room for a pair (`count < 98`) → one pair.
/// 3. Else room for one (`count < 99`) → a **single, randomly chosen** dragon.
/// 4. Else nothing.
///
/// Step 3 is the interesting one: at 98 minions Antharas adds one more of a
/// random type rather than skipping the wave, so the lair fills to exactly 99
/// rather than stalling at an even number. Collapsing the ladder to "spawn a
/// pair if there is room for two" would lose that and cap the fight two adds
/// early.
pub(crate) fn handle_wave(world: &mut World, antharas_oid: i32) {
    // `cancelQuestTimer(SPAWN_MINION)` on his death; the idle reset removes
    // the wave state, which stops the beat the same way.
    if crate::game_loop::helpers::is_dead(world, antharas_oid) {
        return;
    }
    let Some(state) = world
        .objects
        .get_component::<AntharasMinions>(&antharas_oid)
        .copied()
    else {
        return;
    };
    let mut spawned: Vec<i32> = Vec::new();

    if state.multiplier > 1 && state.count < 100 - (state.multiplier * 2) {
        for _ in 0..state.multiplier {
            spawned.push(BEHEMOTH);
            spawned.push(TERASQUE);
        }
    } else if state.count < 98 {
        spawned.push(BEHEMOTH);
        spawned.push(TERASQUE);
    } else if state.count < 99 {
        spawned.push(if world.roll(2) == 0 {
            BEHEMOTH
        } else {
            TERASQUE
        });
    }

    // `addSpawn(id, npc, true)` is the `isSummonSpawn` overload: the adds
    // stand exactly where he does, facing his way — no random offset.
    let pos = maybe_position(world, antharas_oid);
    if let Some(p) = pos {
        for npc_id in &spawned {
            crate::game_loop::npc::spawn::spawn_npc_at(world, *npc_id, p.x, p.y, p.z, p.heading);
        }
    }

    // `getRandom(100) > 10 && multiplier < 4` — the waves grow, but stop at 4.
    let grow = world.roll(100) > GROWTH_ROLL_ABOVE;
    if let Some(s) = world
        .objects
        .get_component_mut::<AntharasMinions>(&antharas_oid)
    {
        s.count += spawned.len() as i32;
        if grow && s.multiplier < MAX_MULTIPLIER {
            s.multiplier += 1;
        }
    }

    let armed = world
        .objects
        .get_component::<AntharasWaveChain>(&antharas_oid)
        .map_or(0, |c| c.0);
    world.scheduler.schedule(
        world.tick + WAVE_INTERVAL_SECS * TICKS_PER_SECOND,
        ScheduledTask::AntharasMinionWave {
            antharas_oid,
            armed,
        },
    );
}

// ---------------------------------------------------------------------------
// The entry cinematic
// ---------------------------------------------------------------------------

/// `SocialAction` ids Antharas plays during the sequence.
const SOCIAL_ROAR: i32 = 1;
const SOCIAL_SECOND: i32 = 2;

/// One beat: the camera args, the delay to the **next** beat, and any social
/// action played alongside.
struct Beat {
    camera: [i32; 11],
    next_delay_ms: u64,
    social: Option<i32>,
}

/// Antharas's five camera beats.
///
/// **Antharas chains; Valakas does not.** Valakas arms all ten of its beats up
/// front from the start of the sequence; Antharas has each step schedule the
/// next with a *relative* delay, and one step (`CAMERA_3`) forks a second timer
/// for a later social action. The two scripts genuinely differ, so this is
/// ported as a chain rather than reshaped to match the Valakas table — reusing
/// that shape here would have quietly changed the timing model.
const BEATS: [Beat; 5] = [
    Beat {
        camera: [700, 13, -19, 0, 10000, 20000, 0, 0, 0, 0, 0],
        next_delay_ms: 3_000,
        social: None,
    },
    Beat {
        camera: [700, 13, 0, 6000, 10000, 20000, 0, 0, 0, 0, 0],
        next_delay_ms: 10_000,
        social: None,
    },
    // `CAMERA_3` roars, schedules `CAMERA_4` at +200 **and** a second social at
    // +5200 — the only beat that forks.
    Beat {
        camera: [3700, 0, -3, 0, 10000, 10000, 0, 0, 0, 0, 0],
        next_delay_ms: 200,
        social: Some(SOCIAL_ROAR),
    },
    Beat {
        camera: [1100, 0, -3, 22000, 10000, 30000, 0, 0, 0, 0, 0],
        next_delay_ms: 10_800,
        social: None,
    },
    Beat {
        camera: [1100, 0, -3, 300, 10000, 7000, 0, 0, 0, 0, 0],
        next_delay_ms: 1_900,
        social: None,
    },
];

/// `CAMERA_3` forks this at +5200 ms.
const SECOND_SOCIAL_DELAY_MS: u64 = 5_200;

/// Where Antharas walks once the cinematic ends.
const MOVE_TO: (i32, i32, i32) = (179_011, 114_871, -7_704);

/// Start the entry sequence — `startQuestTimer("CAMERA_1", 23, …)`.
pub(crate) fn begin_cinematic(world: &mut World, antharas_oid: i32) {
    schedule_beat(world, antharas_oid, 0, 23);
}

fn schedule_beat(world: &mut World, antharas_oid: i32, step: u8, delay_ms: u64) {
    world.scheduler.schedule(
        world.tick + (delay_ms * TICKS_PER_SECOND / 1000).max(1),
        ScheduledTask::AntharasCinematic { antharas_oid, step },
    );
}

/// One beat of the chain. Step 5 is the tail: Antharas starts moving and the
/// fight proper begins.
pub(crate) fn handle_cinematic_step(world: &mut World, antharas_oid: i32, step: u8) {
    // Step 5 = `START_MOVE`, past the end of the camera table.
    let Some(beat) = BEATS.get(step as usize) else {
        start_move(world, antharas_oid);
        return;
    };

    let pkt = network::server_packets::special_camera(
        antharas_oid,
        beat.camera[0],
        beat.camera[1],
        beat.camera[2],
        beat.camera[3],
        beat.camera[4],
        beat.camera[5],
        beat.camera[6],
        beat.camera[7],
        beat.camera[8],
        beat.camera[9],
        beat.camera[10],
    );
    broadcast_to_lair(world, &pkt);

    if let Some(action) = beat.social {
        let social = network::server_packets::social_action(antharas_oid, action);
        broadcast_to_lair(world, &social);
        // The fork: a second social lands 5.2 s later, independent of the
        // camera chain.
        world.scheduler.schedule(
            world.tick + SECOND_SOCIAL_DELAY_MS * TICKS_PER_SECOND / 1000,
            ScheduledTask::AntharasSocial { antharas_oid },
        );
    }

    schedule_beat(world, antharas_oid, step + 1, beat.next_delay_ms);
}

/// The forked second social action.
pub(crate) fn handle_social(world: &mut World, antharas_oid: i32) {
    let pkt = network::server_packets::social_action(antharas_oid, SOCIAL_SECOND);
    broadcast_to_lair(world, &pkt);
}

/// `S1_YOU_CANNOT_HOPE_TO_DEFEAT_ME_WITH_YOUR_MEAGER_STRENGTH`.
const HERO_GREETING: i32 = 1_000_520;
/// `getVisibleObjectsInRange(npc, Player.class, 4000)` — who he looks for a
/// hero among.
const HERO_RANGE: i64 = 4_000;

/// `START_MOVE` — the cinematic is over: Antharas takes his AI back, names a
/// hero standing within 4000 to the lair, and walks into the lair.
fn start_move(world: &mut World, antharas_oid: i32) {
    // `disableCoreAI(false)`.
    world
        .objects
        .remove_component::<CoreAiDisabled>(&antharas_oid);
    if world.cfg.grand_boss.antharas_recognize_hero
        && let Some(me) = maybe_position(world, antharas_oid)
    {
        let near: Vec<i32> = world
            .in_game_player_oids()
            .filter(|&p| {
                maybe_position(world, p).is_some_and(|q| {
                    let (dx, dy, dz) = (
                        (q.x - me.x) as i64,
                        (q.y - me.y) as i64,
                        (q.z - me.z) as i64,
                    );
                    dx * dx + dy * dy + dz * dz <= HERO_RANGE * HERO_RANGE
                })
            })
            .collect();
        if let Some(hero) = super::common::first_hero_name(world, &near) {
            let pkt = network::server_packets::ex_show_screen_message_npc_string(
                HERO_GREETING,
                2,
                4000,
                &[&hero],
            );
            broadcast_to_lair(world, &pkt);
        }
    }
    crate::game_loop::npc::ai::move_npc_to(world, antharas_oid, MOVE_TO.0, MOVE_TO.1, MOVE_TO.2);
    // The waves only start once he is actually fighting.
    begin_waves(world, antharas_oid);
    // The inactivity beat starts with the fight (Java arms CHECK_ATTACK at
    // START_MOVE; SET_REGEN runs from his spawn, see `arm_regen`).
    world.objects.add_components(
        &antharas_oid,
        super::combat::BossCombat {
            last_attack_tick: world.tick,
            ..Default::default()
        },
    );
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasCheckAttack { antharas_oid },
    );
}

/// The cinematic is shown to the lair, not the surrounding region — the same
/// rule as Valakas's. (This used to broadcast to every player on the server:
/// the zone filter was never written.)
fn broadcast_to_lair(world: &World, pkt: &[u8]) {
    crate::game_loop::space::zones::broadcast_to_zone(world, LAIR_ZONE_ID, pkt);
}

// ---------------------------------------------------------------------------
// The entry gate (Heart of Warding)
// ---------------------------------------------------------------------------

/// `MAX_PEOPLE` — the lair holds 200.
const MAX_PEOPLE: usize = 200;
/// `member.isInsideRadius3D(npc, 1000)` — only members gathered at the Heart
/// come along.
const GATHER_RANGE: f64 = 1000.0;
/// `STONE` — Portal Stone, the entry ticket.
pub const PORTAL_STONE: i32 = 3865;
/// `antaras_no_restart` (`no_restart.xml`) — Java's `getZoneById(70050,
/// NoRestartZone.class)`, the "Antharas Nest" the script broadcasts to and
/// counts occupancy against. (The old `12016` was a Talking Island script zone;
/// it read as empty, so occupancy silently failed open.)
const LAIR_ZONE_ID: i32 = 70050;

/// Why the Heart of Warding did or didn't let someone in. Each maps to one of
/// Java's html pages, and keeping them as an enum means the ladder can be
/// tested without the html plumbing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryVerdict {
    /// `13001-01` — Antharas is dead; nothing to fight.
    BossDead,
    /// `13001-02` — the fight is already underway; entry is locked.
    AlreadyFighting,
    /// `13001-04` — the lair is full, **or** the group would overfill it.
    LairFull,
    /// `13001-05` — only the party (or command-channel) leader may enter a
    /// group.
    NotLeader,
    /// `13001-03` — no Portal Stone.
    NoStone,
    /// Entry granted; the listed players are teleported in.
    Admitted(Vec<i32>),
}

/// `"enter"` on the Heart of Warding.
///
/// The ladder's order is Java's, and two rungs are easy to lose:
///
/// - **Only the leader may bring a group in**, and for a command channel it is
///   the *channel* leader, not the party leader — so a party leader inside a CC
///   is refused.
/// - **The whole group must fit**: `members > MAX_PEOPLE - inside` refuses
///   rather than admitting as many as will fit, so a raid is never split in
///   half by the doorway.
///
/// `heart_oid` is the Heart of Warding spoken to: a group's members come along
/// only from within 1000 of it (3D), the leader included.
pub(crate) fn try_enter(world: &mut World, player_oid: i32, heart_oid: i32) -> EntryVerdict {
    let inside = players_in_lair(world);
    try_enter_with_occupancy(world, player_oid, heart_oid, inside)
}

/// The ladder, with the lair's occupancy passed in.
///
/// Split out so the "the group would overfill the lair" rung is reachable from
/// a test: filling a 200-player lair for real is impractical, and a test that
/// cannot reach a branch is not testing it.
pub(crate) fn try_enter_with_occupancy(
    world: &mut World,
    player_oid: i32,
    heart_oid: i32,
    inside: usize,
) -> EntryVerdict {
    match crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) {
        Some(3) => return EntryVerdict::BossDead,
        Some(2) => return EntryVerdict::AlreadyFighting,
        _ => {}
    }
    if inside >= MAX_PEOPLE {
        return EntryVerdict::LairFull;
    }

    // `isInCC ? cc.getMembers() : party.getMembers()`, and the leader to
    // match: the channel's for a party in one.
    use crate::game_loop::party::command_channel as cc;
    let group = cc::party_id_of(world, player_oid)
        .and_then(|pid| cc::cc_id_of_party(world, pid))
        .and_then(|cc_id| {
            let leader = world.command_channels.get(&cc_id)?.leader;
            Some((leader, cc::cc_members(world, cc_id)))
        })
        .or_else(|| crate::game_loop::party::leader_and_members(world, player_oid));
    if let Some((leader, members)) = group {
        if leader != player_oid {
            return EntryVerdict::NotLeader;
        }
        if inventory::count_of(world, player_oid, PORTAL_STONE) == 0 {
            return EntryVerdict::NoStone;
        }
        if members.len() > MAX_PEOPLE - inside {
            return EntryVerdict::LairFull;
        }
        // Only members actually gathered at the Heart come along — measured
        // from the Heart in 3D, not from the leader.
        let near: Vec<i32> = members
            .into_iter()
            .filter(|m| {
                crate::game_loop::space::distance::within_3d(world, heart_oid, *m, GATHER_RANGE)
            })
            .collect();
        return EntryVerdict::Admitted(near);
    }

    if inventory::count_of(world, player_oid, PORTAL_STONE) == 0 {
        return EntryVerdict::NoStone;
    }
    EntryVerdict::Admitted(vec![player_oid])
}

fn players_in_lair(world: &World) -> usize {
    let Some(zone) = world.data.zone_data.by_id(LAIR_ZONE_ID) else {
        return 0;
    };
    world
        .clients
        .values()
        .filter(|cs| matches!(cs, crate::game_loop::session::ClientSession::InGame(_)))
        .filter_map(|cs| match cs {
            crate::game_loop::session::ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        })
        .filter(|oid| in_zone(world, *oid, zone))
        .count()
}

// ---------------------------------------------------------------------------
// Skill selection (`manageSkills`)
// ---------------------------------------------------------------------------

/// Antharas's ten skills.
const ANTH_JUMP: i32 = 4106;
const ANTH_TAIL: i32 = 4107;
const ANTH_FEAR: i32 = 4108;
const ANTH_DEBUFF: i32 = 4109;
const ANTH_MOUTH: i32 = 4110;
const ANTH_BREATH: i32 = 4111;
const ANTH_NORM_ATTACK: i32 = 4112;
const ANTH_NORM_ATTACK_EX: i32 = 4113;
const ANTH_FEAR_SHORT: i32 = 5092;
const ANTH_METEOR: i32 = 5093;

/// A chosen skill and whether it is cast on the target or on Antharas himself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub skill_id: i32,
    /// Java's `castOnTarget == false` — the skill is cast **with Antharas as
    /// its own target**, because the tail sweep, the curse and the stomp are
    /// areas centred on him rather than on the player who drew them.
    pub on_self: bool,
    /// The skill level: 1 for all but the Breath Attack.
    pub level: i32,
}

const fn choice(skill_id: i32, on_self: bool) -> Choice {
    Choice {
        skill_id,
        on_self,
        level: 1,
    }
}
const fn on_target(skill_id: i32) -> Choice {
    choice(skill_id, false)
}
const fn on_self(skill_id: i32) -> Choice {
    choice(skill_id, true)
}
/// `ANTHARAS_MOUTH_ATTACK = new SkillHolder(4110, 2)` — the Breath Attack is
/// the one skill he casts at level 2 (twice the reach of level 1).
const MOUTH_ATTACK: Choice = Choice {
    skill_id: ANTH_MOUTH,
    on_self: false,
    level: 2,
};

/// `Util.calculateAngleFrom` — the angle from `a` to `b` in degrees, `0..360`.
fn angle_between(ax: i32, ay: i32, bx: i32, by: i32) -> f64 {
    let deg = ((by - ay) as f64).atan2((bx - ax) as f64).to_degrees();
    if deg < 0.0 { deg + 360.0 } else { deg }
}

/// **The tail sweep and curse are gated on an absolute world angle, not on
/// where Antharas is facing.**
///
/// Java computes `npc.calculateDirectionTo(c2)`, which is
/// `atan2(targetY - npcY, targetX - npcX)` — the direction from Antharas to his
/// target **in world coordinates**. His `heading` never enters the comparison.
/// So "within 8° of 180" does not mean *behind him*; it means the target is
/// due **west** of him, whichever way he happens to be turned.
///
/// That reads like a bug — the windows are plainly shaped like a rear arc, and
/// every other cone check in the codebase (`Creature.isBehind`,
/// `Formulas.calcCastBreak`) subtracts `convertHeadingToDegree(getHeading())`
/// first. But the datapack is the specification, and a "fix" here would change
/// how often the tail lands, so it is ported exactly as written and pinned by a
/// test that puts the target due west while Antharas faces east.
fn in_arc(dist: f64, angle: f64, near: (f64, f64, f64), far: (f64, f64, f64)) -> bool {
    let (d1, lo1, hi1) = near;
    let (d2, lo2, hi2) = far;
    (dist < d1 && angle < hi1 && angle > lo1) || (dist < d2 && angle < hi2 && angle > lo2)
}

fn tail_arc(dist: f64, angle: f64) -> bool {
    in_arc(dist, angle, (1423.0, 172.0, 188.0), (802.0, 166.0, 194.0))
}

fn debuff_arc(dist: f64, angle: f64) -> bool {
    in_arc(dist, angle, (850.0, 150.0, 210.0), (425.0, 90.0, 270.0))
}

/// `manageSkills` — choose what Antharas does to his current top threat.
///
/// The ladder is **a chain of `else if`, not a weighted table**: each roll is
/// only taken when every roll above it has already failed, so the printed
/// percentages are conditional. `getRandomBoolean()` sitting two-thirds of the
/// way down means the options *below* it are reached less than half the time
/// they are eligible.
///
/// Four health bands, and the repertoire opens up as he is worn down. Only
/// below 25% does he use the Breath Attack at all — and he leads with it, at a
/// 30% chance, before anything else is considered.
pub(crate) fn choose_skill(
    world: &mut World,
    antharas_oid: i32,
    target_oid: i32,
) -> Option<Choice> {
    let (cur, max) = hp_pair(world, antharas_oid)?;
    let (dist, angle) = {
        let a = world
            .objects
            .get_component::<data::model::components::space::Position>(&antharas_oid)?;
        let b = world
            .objects
            .get_component::<data::model::components::space::Position>(&target_oid)?;
        (
            crate::game_loop::space::distance::dist3d_xyz(a.x, a.y, a.z, b.x, b.y, b.z),
            angle_between(a.x, a.y, b.x, b.y),
        )
    };

    let fear = |w: &mut World| {
        if w.roll(2) == 0 {
            on_target(ANTH_FEAR)
        } else {
            on_target(ANTH_FEAR_SHORT)
        }
    };

    if cur < max * 0.25 {
        if world.roll(100) < 30 {
            return Some(MOUTH_ATTACK);
        }
        if world.roll(100) < 80 && tail_arc(dist, angle) {
            return Some(on_self(ANTH_TAIL));
        }
        if world.roll(100) < 40 && debuff_arc(dist, angle) {
            return Some(on_self(ANTH_DEBUFF));
        }
        if world.roll(100) < 10 && dist < 1100.0 {
            return Some(on_self(ANTH_JUMP));
        }
        if world.roll(100) < 10 {
            return Some(on_target(ANTH_METEOR));
        }
        if world.roll(100) < 6 {
            return Some(on_target(ANTH_BREATH));
        }
        if world.roll(2) == 0 {
            return Some(on_target(ANTH_NORM_ATTACK_EX));
        }
        if world.roll(100) < 5 {
            return Some(fear(world));
        }
        return Some(on_target(ANTH_NORM_ATTACK));
    }

    if cur < max * 0.5 {
        if world.roll(100) < 80 && tail_arc(dist, angle) {
            return Some(on_self(ANTH_TAIL));
        }
        if world.roll(100) < 40 && debuff_arc(dist, angle) {
            return Some(on_self(ANTH_DEBUFF));
        }
        if world.roll(100) < 10 && dist < 1100.0 {
            return Some(on_self(ANTH_JUMP));
        }
        if world.roll(100) < 7 {
            return Some(on_target(ANTH_METEOR));
        }
        if world.roll(100) < 6 {
            return Some(on_target(ANTH_BREATH));
        }
        if world.roll(2) == 0 {
            return Some(on_target(ANTH_NORM_ATTACK_EX));
        }
        if world.roll(100) < 5 {
            return Some(fear(world));
        }
        return Some(on_target(ANTH_NORM_ATTACK));
    }

    if cur < max * 0.75 {
        // The curse drops out of this band — above half health Antharas never
        // casts it, so a party that burns him past 50% has *seen* it appear.
        if world.roll(100) < 80 && tail_arc(dist, angle) {
            return Some(on_self(ANTH_TAIL));
        }
        if world.roll(100) < 10 && dist < 1100.0 {
            return Some(on_self(ANTH_JUMP));
        }
        if world.roll(100) < 5 {
            return Some(on_target(ANTH_METEOR));
        }
        if world.roll(100) < 6 {
            return Some(on_target(ANTH_BREATH));
        }
        if world.roll(2) == 0 {
            return Some(on_target(ANTH_NORM_ATTACK_EX));
        }
        if world.roll(100) < 5 {
            return Some(fear(world));
        }
        return Some(on_target(ANTH_NORM_ATTACK));
    }

    // Above 75%: the stomp goes too, leaving the tail, meteor, breath and the
    // two ordinary attacks.
    if world.roll(100) < 80 && tail_arc(dist, angle) {
        return Some(on_self(ANTH_TAIL));
    }
    if world.roll(100) < 3 {
        return Some(on_target(ANTH_METEOR));
    }
    if world.roll(100) < 6 {
        return Some(on_target(ANTH_BREATH));
    }
    if world.roll(2) == 0 {
        return Some(on_target(ANTH_NORM_ATTACK_EX));
    }
    if world.roll(100) < 5 {
        return Some(fear(world));
    }
    Some(on_target(ANTH_NORM_ATTACK))
}

/// `manageSkills`' guard and body: skip while already casting, while his AI
/// is off (the cinematic, the sandstorm walk) or out of combat; take the top
/// threat, choose, cast.
pub(crate) fn manage_and_cast(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, antharas_oid)
        || world
            .objects
            .has_component::<data::model::components::combat::Casting>(&antharas_oid)
        || world.objects.has_component::<CoreAiDisabled>(&antharas_oid)
        || !super::common::in_combat(world, antharas_oid)
    {
        return;
    }
    let Some(target) = super::boss_threat::take_top_threat_by(world, antharas_oid, top_threat_slot)
    else {
        return;
    };
    let Some(choice) = choose_skill(world, antharas_oid, target) else {
        return;
    };
    let target = if choice.on_self { antharas_oid } else { target };
    crate::game_loop::npc::cast::cast_skill(
        world,
        antharas_oid,
        target,
        choice.skill_id,
        choice.level,
    );
}

/// Antharas reads his top threat off the table his own way, not as "the first
/// maximum": the secondary slot wins a tie with the primary
/// (`primary > secondary`, else the secondary if it holds anything), and the
/// tertiary must strictly beat whichever was taken.
pub(crate) fn top_threat_slot(t: &super::boss_threat::BossThreat) -> usize {
    let [(_, primary), (_, secondary), (_, tertiary)] = t.slots;
    let (mut slot, mut hate) = (0, 0);
    if primary > secondary {
        (slot, hate) = (0, primary);
    } else if secondary > 0 {
        (slot, hate) = (1, secondary);
    }
    if tertiary > hate {
        slot = 2;
    }
    slot
}

/// `onSpellFinished`: a Terror (either one) starts the sandstorm 7 s later,
/// and every spell has him choose the next one a second after.
pub(crate) fn on_spell_finished(world: &mut World, antharas_oid: i32, skill_id: i32) {
    if skill_id == ANTH_FEAR || skill_id == ANTH_FEAR_SHORT {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(FEAR_USED_DELAY_MS),
            ScheduledTask::AntharasUsedFear { antharas_oid },
        );
    }
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(MANAGE_SKILL_DELAY_MS),
        ScheduledTask::AntharasManageSkill { antharas_oid },
    );
}

/// `Antharas.onAttack` — the timer, the anti-exploit teleport, the strider
/// debuff, then the threat/skill halves, in Java's order.
pub(crate) fn on_antharas_damage(
    world: &mut World,
    antharas_oid: i32,
    attacker_oid: i32,
    damage: i32,
    is_melee: bool,
) {
    // `_lastAttack = now` — a hit resets the inactivity clock CHECK_ATTACK reads.
    super::combat::touch(world, antharas_oid);

    // Struck from outside the lair, or before the fight is live: dump the
    // attacker at the Giran gate (Java teleports and logs, then carries on).
    let in_fight =
        crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) == Some(IN_FIGHT);
    if !in_lair_zone(world, attacker_oid) || !in_fight {
        crate::game_loop::death::teleport_player(
            world,
            attacker_oid,
            INVALID_ATTACK_EXIT.0,
            INVALID_ATTACK_EXIT.1,
            INVALID_ATTACK_EXIT.2,
        );
    }

    // A strider-mounted attacker is hindered, once.
    super::combat::anti_strider(world, antharas_oid, attacker_oid);

    super::boss_threat::on_boss_damage(world, antharas_oid, attacker_oid, damage, is_melee);
    manage_and_cast(world, antharas_oid);
}

/// Is `oid` inside Antharas's lair zone? Falls open when the zone table isn't
/// loaded (minimal test worlds), so the anti-exploit teleport never misfires.
fn in_lair_zone(world: &World, oid: i32) -> bool {
    super::common::in_boss_zone(world, LAIR_ZONE_ID, oid)
}

// ---------------------------------------------------------------------------
// SET_REGEN — the escalating self-heal
// ---------------------------------------------------------------------------

/// `onSpawn`: `startQuestTimer(SET_REGEN, 60000)` — the beat runs for as long
/// as this Antharas lives, resting or fighting.
fn arm_regen(world: &mut World, antharas_oid: i32) {
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasSetRegen { antharas_oid },
    );
}

/// Java `SET_REGEN` (60 s): cast the regeneration skill for the current HP band,
/// unless it is already active, then re-arm. It runs from his spawn whatever
/// the fight's state; his death (or despawn) drops the beat.
///
/// Java also cancels it on the 15-minute idle reset and arms it again only in
/// `onSpawn`, so a reset Antharas would never regenerate again until the next
/// restart — a plain slip, since the reset is meant to make him whole for the
/// next raid. The port keeps the beat through the reset.
pub(crate) fn handle_set_regen(world: &mut World, antharas_oid: i32) {
    // `is_dead` is also true once he has left the world.
    if crate::game_loop::helpers::is_dead(world, antharas_oid) {
        return;
    }
    if let Some((cur, max)) = hp_pair(world, antharas_oid) {
        let skill_id = REGEN_SKILLS[regen_band(cur, max)];
        // Java `!isAffectedBySkill`, and don't stomp an in-progress cast.
        if !crate::game_loop::skills::abnormal::has_buff(world, antharas_oid, skill_id)
            && !world
                .objects
                .has_component::<data::model::components::combat::Casting>(&antharas_oid)
        {
            super::boss_threat::cast_boss_skill(world, antharas_oid, antharas_oid, skill_id, true);
        }
    }
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasSetRegen { antharas_oid },
    );
}

/// The `REGEN_SKILLS` index for the current health: 3 below 25%, 2 below 50%,
/// 1 below 75%, else 0.
fn regen_band(cur: f64, max: f64) -> usize {
    super::combat::hp_quarter(cur, max)
}

// ---------------------------------------------------------------------------
// CHECK_ATTACK — the 15-minute inactivity reset
// ---------------------------------------------------------------------------

/// Java `CHECK_ATTACK` (60 s): if nobody has struck Antharas in fifteen minutes,
/// abandon the fight — park him home, revert to ALIVE, despawn the adds and oust
/// the stragglers; otherwise decay the top-three hate a little and run
/// `manageSkills`, then re-arm.
pub(crate) fn handle_check_attack(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT) {
        return;
    }
    let idle = super::combat::idle_ticks(world, antharas_oid);

    if idle >= RESET_IDLE_TICKS {
        reset_fight(world, antharas_oid, false);
        return; // don't re-arm — the fight is abandoned
    }
    // `_primaryAttackerHate -= getRandom(10)` (and the other two), then
    // `manageSkills`.
    super::boss_threat::decay_threat(world, antharas_oid);
    manage_and_cast(world, antharas_oid);
    world.scheduler.schedule(
        world.tick + MINUTE_TICKS,
        ScheduledTask::AntharasCheckAttack { antharas_oid },
    );
}

/// The fight abandoned, by the idle reset or an administrator's
/// `ABORT_FIGHT`: park Antharas at his resting spot (`teleToLocation`) and
/// forget everyone; `resetFightState` zeroes the minion count, the multiplier
/// and the top-three threat, and the wave beat stops with them. Every other
/// NPC in the nest is deleted, the players are sent out (`ABORT_FIGHT` spares
/// the GMs), and he rests again (Java's ALIVE, 0).
fn reset_fight(world: &mut World, antharas_oid: i32, spare_gms: bool) {
    crate::game_loop::npc::relocate_npc(
        world,
        antharas_oid,
        ANTHARAS_HOME.0,
        ANTHARAS_HOME.1,
        ANTHARAS_HOME.2,
        0,
    );
    crate::game_loop::ai::clear_aggro(world, antharas_oid);
    world
        .objects
        .remove_component::<AntharasMinions>(&antharas_oid);
    world
        .objects
        .remove_component::<super::boss_threat::BossThreat>(&antharas_oid);
    // `_sandStormState = 0`, and the fear timers are cancelled: a walk in
    // progress hands his AI back.
    world.objects.remove_component::<Sandstorm>(&antharas_oid);
    world
        .objects
        .remove_component::<CoreAiDisabled>(&antharas_oid);
    // Every other NPC in the nest goes: the adds, the bombers, the
    // sandstorm's callers.
    for oid in super::common::npcs_in_zone(world, LAIR_ZONE_ID) {
        if oid != antharas_oid {
            crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        }
    }
    for player_oid in players_in_lair_oids(world, LAIR_ZONE_ID) {
        let gm = world
            .objects
            .get_component::<data::model::Player>(&player_oid)
            .is_some_and(|p| p.is_gm(&world.data));
        if spare_gms && gm {
            continue;
        }
        teleport_out(world, player_oid);
    }
    crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, DORMANT);
}

// ---------------------------------------------------------------------------
// The administrator's page (`AdminGrandBoss` → `notifyEvent`)
// ---------------------------------------------------------------------------

/// `SKIP_WAITING`: the entry window ends now.
pub(crate) fn admin_skip_waiting(world: &mut World) -> &'static str {
    match crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) {
        Some(WAITING) => {
            // `cancelQuestTimer(SPAWN_ANTHARAS)`: the armed one finds him
            // IN_FIGHT and does nothing.
            handle_spawn_timer(world);
            "Antharas: Skipping waiting time ..."
        }
        _ => "Antharas: You can't skip waiting time right now!",
    }
}

/// `RESPAWN_ANTHARAS`: a dead Antharas comes back now (`CLEAR_STATUS`).
pub(crate) fn admin_respawn(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(DEAD) {
        return "Antharas: You can't respawn antharas while antharas is alive!";
    }
    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(world, ANTHARAS);
    "Antharas: Antharas has been respawned."
}

/// `DESPAWN_MINIONS`: the adds in the nest go, and the count starts over.
pub(crate) fn admin_despawn_minions(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT) {
        return "Antharas: You can't despawn minions right now!";
    }
    if let Some(antharas) = find_antharas(world)
        && let Some(s) = world
            .objects
            .get_component_mut::<AntharasMinions>(&antharas)
    {
        s.count = 0;
    }
    for oid in lair_minions(world) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
    "Antharas: All minions have been deleted!"
}

/// `ABORT_FIGHT`: as the idle reset, but the GMs in the nest stay.
pub(crate) fn admin_abort(world: &mut World) -> &'static str {
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT) {
        return "Antharas: You can't abort fight right now!";
    }
    match find_antharas(world) {
        Some(antharas) => reset_fight(world, antharas, true),
        None => crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, DORMANT),
    }
    "Antharas: Fight has been aborted!"
}

// ---------------------------------------------------------------------------
// The sandstorm (`TID_USED_FEAR` / `TID_FEAR_MOVE_TIMEOVER` /
// `TID_FEAR_COOLTIME`) and its Dragon Bombers
// ---------------------------------------------------------------------------

/// Dragon Bomber — runs for a point on the nest's rim and blows up.
pub(crate) const BOMBER: i32 = 29070;
/// `ANTHARAS_BOMBER_DISPEL` — NPC Dispel Bomb, the bomber's explosion.
const BOMBER_DISPEL: i32 = 5042;
/// `BOMBER_EXPLOSION_RANGE` — a blow from closer than this sets one off.
const BOMBER_EXPLOSION_RANGE: f64 = 230.0;
/// A bomber that reaches nothing is gone after 15 s.
const BOMBER_LIFETIME_MS: u64 = 15_000;
/// `onSpellFinished` → `MANAGE_SKILL` after 1 s.
const MANAGE_SKILL_DELAY_MS: u64 = 1_000;
/// `FEAR_USED_DELAY` — a Terror's sandstorm follows it by 7 s.
const FEAR_USED_DELAY_MS: u64 = 7_000;
/// `FEAR_COOLDOWN` — one sandstorm per five minutes.
const FEAR_COOLDOWN_MS: u64 = 300_000;
/// `FEAR_MOVE_FIRST_CHECK` / `FEAR_MOVE_RETRY_INTERVAL` /
/// `FEAR_MOVE_FORCE_DELAY` — when the walk is checked on.
const FEAR_MOVE_FIRST_CHECK_MS: u64 = 2_000;
const FEAR_MOVE_RETRY_MS: u64 = 5_000;
const FEAR_MOVE_FORCE_MS: u64 = 1_000;
/// `MAX_MOVE_RETRY_COUNT` — re-issued walks before he is put there.
const MAX_MOVE_RETRIES: i32 = 3;
/// `ANTHARAS_FEAR_MOVE_*` — the middle of the nest, where the storm rises.
const FEAR_POINT: (i32, i32, i32) = (177_648, 114_816, -7_735);

/// `INVISIBLE_NPC_SPAWN_LOCATIONS` — the eighteen `antaras_clear_npc_*`
/// points around the nest. Each sends six bombers at the six `suicide<n>_x/y`
/// targets its template carries.
const SANDSTORM_POINTS: [(i32, (i32, i32, i32)); 18] = [
    (29077, (177_229, 113_298, -7_735)),
    (29078, (176_707, 113_585, -7_735)),
    (29079, (176_385, 113_889, -7_735)),
    (29080, (176_082, 114_241, -7_735)),
    (29081, (176_066, 114_802, -7_735)),
    (29082, (176_095, 115_313, -7_735)),
    (29083, (176_425, 115_829, -7_735)),
    (29084, (176_949, 116_378, -7_735)),
    (29085, (177_655, 116_402, -7_735)),
    (29086, (178_248, 116_395, -7_735)),
    (29087, (178_706, 115_998, -7_735)),
    (29088, (179_208, 115_452, -7_735)),
    (29089, (179_191, 115_079, -7_735)),
    (29090, (179_221, 114_546, -7_735)),
    (29091, (178_916, 113_925, -7_735)),
    (29092, (178_782, 113_814, -7_735)),
    (29093, (178_419, 113_417, -7_735)),
    (29094, (177_855, 113_282, -7_735)),
];

/// `_sandStormState`: [`SANDSTORM_IDLE`] → [`SANDSTORM_WALKING`] (a Terror
/// sent him to the middle) → [`SANDSTORM_RAISED`] (he arrived and the bombers
/// came), back to idle on `TID_FEAR_COOLTIME` five minutes after it began.
/// With `_moveRetryCount`. Kept on the boss and dropped with the fight state.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sandstorm {
    pub state: u8,
    pub move_retries: i32,
}

pub const SANDSTORM_IDLE: u8 = 0;
pub const SANDSTORM_WALKING: u8 = 1;
pub const SANDSTORM_RAISED: u8 = 2;

fn sandstorm(world: &World, antharas_oid: i32) -> Sandstorm {
    world
        .objects
        .get_component::<Sandstorm>(&antharas_oid)
        .copied()
        .unwrap_or_default()
}

fn after_ms(world: &mut World, delay_ms: u64, task: ScheduledTask) {
    world
        .scheduler
        .schedule(world.tick + data::model::ticks::ms_to_ticks(delay_ms), task);
}

/// `TID_USED_FEAR`: unless a sandstorm is already under way, Antharas lets go
/// of the fight (`disableCoreAI(true)`) and walks to the middle of the nest.
/// The arrival check runs in 2 s, the cooldown in 5 minutes.
pub(crate) fn handle_used_fear(world: &mut World, antharas_oid: i32) {
    // The idle reset cancels this timer in Java; his death ends it.
    if crate::game_loop::helpers::is_dead(world, antharas_oid)
        || crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(IN_FIGHT)
    {
        return;
    }
    let mut storm = sandstorm(world, antharas_oid);
    if storm.state != SANDSTORM_IDLE {
        return;
    }
    storm.state = SANDSTORM_WALKING;
    world.objects.add_components(&antharas_oid, storm);
    world.objects.add_components(&antharas_oid, CoreAiDisabled);
    crate::game_loop::ai::move_npc_to(
        world,
        antharas_oid,
        FEAR_POINT.0,
        FEAR_POINT.1,
        FEAR_POINT.2,
    );
    after_ms(
        world,
        FEAR_MOVE_FIRST_CHECK_MS,
        ScheduledTask::AntharasFearMoveTimeover { antharas_oid },
    );
    after_ms(
        world,
        FEAR_COOLDOWN_MS,
        ScheduledTask::AntharasFearCooltime { antharas_oid },
    );
}

/// `TID_FEAR_COOLTIME`: another sandstorm may start.
pub(crate) fn handle_fear_cooltime(world: &mut World, antharas_oid: i32) {
    if let Some(storm) = world.objects.get_component_mut::<Sandstorm>(&antharas_oid) {
        storm.state = SANDSTORM_IDLE;
    }
}

/// `TID_FEAR_MOVE_TIMEOVER`: standing exactly on the point, he takes his AI
/// back and the storm rises; still on the way, the walk is re-issued (three
/// retries, 5 s apart), after which he is simply put there and checked once
/// more a second later.
pub(crate) fn handle_fear_move_timeover(world: &mut World, antharas_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, antharas_oid) {
        return;
    }
    let mut storm = sandstorm(world, antharas_oid);
    if storm.state != SANDSTORM_WALKING {
        return;
    }
    let Some(p) = maybe_position(world, antharas_oid) else {
        return;
    };
    if (p.x, p.y) == (FEAR_POINT.0, FEAR_POINT.1) {
        storm.state = SANDSTORM_RAISED;
        storm.move_retries = 0;
        world.objects.add_components(&antharas_oid, storm);
        world
            .objects
            .remove_component::<CoreAiDisabled>(&antharas_oid);
        raise_sandstorm(world);
    } else if storm.move_retries <= MAX_MOVE_RETRIES {
        storm.move_retries += 1;
        world.objects.add_components(&antharas_oid, storm);
        crate::game_loop::ai::move_npc_to(
            world,
            antharas_oid,
            FEAR_POINT.0,
            FEAR_POINT.1,
            FEAR_POINT.2,
        );
        after_ms(
            world,
            FEAR_MOVE_RETRY_MS,
            ScheduledTask::AntharasFearMoveTimeover { antharas_oid },
        );
    } else {
        crate::game_loop::npc::relocate_npc(
            world,
            antharas_oid,
            FEAR_POINT.0,
            FEAR_POINT.1,
            FEAR_POINT.2,
            p.heading,
        );
        after_ms(
            world,
            FEAR_MOVE_FORCE_MS,
            ScheduledTask::AntharasFearMoveTimeover { antharas_oid },
        );
    }
}

/// The eighteen invisible NPCs' `onSpawn`: each sends six bombers (spawned
/// around it, 15 s to live) running at its `suicide<n>` points, then leaves.
///
/// Java spawns each invisible NPC only for its `onSpawn` to read its template
/// parameters and delete it again; the port reads the template directly and
/// never places the NPC, which nobody could see or touch anyway.
fn raise_sandstorm(world: &mut World) {
    for (npc_id, (x, y, z)) in SANDSTORM_POINTS {
        let Some(targets) = world.data.npc_data.get(npc_id).map(|t| {
            (1..=6)
                .map(|i| {
                    (
                        t.ai_param_i32(&format!("suicide{i}_x"), 0),
                        t.ai_param_i32(&format!("suicide{i}_y"), 0),
                    )
                })
                .collect::<Vec<_>>()
        }) else {
            continue;
        };
        for (to_x, to_y) in targets {
            let (dx, dy) = crate::game_loop::npc::spawn::random_spawn_offset(world);
            let Some(bomber) =
                crate::game_loop::npc::spawn::spawn_npc_at(world, BOMBER, x + dx, y + dy, z, 0)
            else {
                continue;
            };
            crate::game_loop::npc::introduce_npc(world, bomber);
            after_ms(
                world,
                BOMBER_LIFETIME_MS,
                ScheduledTask::DespawnNpc { npc_oid: bomber },
            );
            crate::game_loop::ai::move_npc_to(world, bomber, to_x, to_y, z);
        }
    }
}

/// `doCast(ANTHARAS_BOMBER_DISPEL); doDie(killer)` — how every bomber's run
/// ends: on reaching its point (`onMoveFinished`, no killer), on a player
/// entering its aggro range, or on a blow from close by.
pub(crate) fn bomber_explode(world: &mut World, bomber_oid: i32, killer_oid: i32) {
    if crate::game_loop::helpers::is_dead(world, bomber_oid) {
        return;
    }
    crate::game_loop::npc::cast::cast_skill(world, bomber_oid, bomber_oid, BOMBER_DISPEL, 1);
    crate::game_loop::npc::death::npc_do_die(world, bomber_oid, killer_oid);
}

/// `onAttack(BOMBER)`: struck from closer than 230, it goes off on the striker.
pub(crate) fn on_bomber_attacked(world: &mut World, bomber_oid: i32, attacker_oid: i32) {
    if crate::game_loop::space::distance::distance_3d(world, bomber_oid, attacker_oid)
        .is_some_and(|d| d < BOMBER_EXPLOSION_RANGE)
    {
        bomber_explode(world, bomber_oid, attacker_oid);
    }
}

// ---------------------------------------------------------------------------
// The entry flow (Java `onEvent("enter")` / `SPAWN_ANTHARAS` /
// `teleportOut`), reached through `scripts::ai::bosses::antharas_heart`.
// ---------------------------------------------------------------------------

/// The live Antharas NPC, if one stands in the world.
pub(crate) fn find_antharas(world: &World) -> Option<i32> {
    crate::game_loop::npc::bosses::grand_boss::find_spawned(world, ANTHARAS)
}

/// The Heart of Warding's `enter` bypass: run the ladder, teleport the
/// admitted group in, and arm the `SPAWN_ANTHARAS` window on the first entry.
/// Returns the refusal html name, `None` when admitted (the teleport is the
/// reply, like Java's null htmltext).
pub(crate) fn heart_enter(
    world: &mut World,
    player_oid: i32,
    heart_oid: i32,
) -> Option<&'static str> {
    match try_enter(world, player_oid, heart_oid) {
        EntryVerdict::BossDead => Some("13001-01.html"),
        EntryVerdict::AlreadyFighting => Some("13001-02.html"),
        EntryVerdict::NoStone => Some("13001-03.html"),
        EntryVerdict::LairFull => Some("13001-04.html"),
        EntryVerdict::NotLeader => Some("13001-05.html"),
        EntryVerdict::Admitted(members) => {
            for member in members {
                let (dx, dy) = (world.roll(700), world.roll(2100));
                crate::game_loop::death::teleport_player(
                    world,
                    member,
                    ENTRY_POINT.0 + dx,
                    ENTRY_POINT.1 + dy,
                    ENTRY_POINT.2,
                );
            }
            // Only the FIRST admission arms the clock — a later party entering
            // during the window must not restart it (Java's
            // `if (getStatus() != WAITING)`).
            if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(WAITING) {
                crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, WAITING);
                let wait_secs = world.cfg.grand_boss.antharas_wait_minutes.max(1) as u64 * 60;
                world.scheduler.schedule(
                    world.tick + wait_secs * TICKS_PER_SECOND,
                    ScheduledTask::AntharasSpawn,
                );
            }
            None
        }
    }
}

/// `SPAWN_ANTHARAS`: the window elapsed — Antharas takes the platform, the
/// fight starts, the lair hears `BS02_A`, and the camera chain begins (its
/// tail starts the minion waves).
pub(crate) fn handle_spawn_timer(world: &mut World) {
    let Some(oid) = find_antharas(world) else {
        return;
    };
    // A GM could have killed him during the window; a dead boss stays down.
    if crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS) != Some(WAITING) {
        return;
    }
    crate::game_loop::npc::relocate_npc(
        world,
        oid,
        FIGHT_POINT.0,
        FIGHT_POINT.1,
        FIGHT_POINT.2,
        FIGHT_POINT.3,
    );
    // `disableCoreAI(true)` for the cinematic; `START_MOVE` hands it back.
    world.objects.add_components(&oid, CoreAiDisabled);
    crate::game_loop::npc::bosses::grand_boss::set_status(world, ANTHARAS, IN_FIGHT);
    broadcast_to_lair(world, &network::server_packets::play_sound("BS02_A"));
    begin_cinematic(world, oid);
}

/// The Teleportation Cubic's `teleportOut`.
pub(crate) fn teleport_out(world: &mut World, player_oid: i32) {
    let (dx, dy) = (world.roll(600), world.roll(1100));
    crate::game_loop::death::teleport_player(
        world,
        player_oid,
        EXIT_POINT.0 + dx,
        EXIT_POINT.1 + dy,
        EXIT_POINT.2,
    );
}

// ---------------------------------------------------------------------------
// The death tail (`onKill` + `CLEAR_ZONE`)
// ---------------------------------------------------------------------------

/// The Teleportation Cubic (`html/default/31859.htm`, wired to `teleportOut`).
const CUBE: i32 = 31859;
/// `addSpawn(CUBE, 177615, 114941, -7709, 0, …)` — where the exit cube stands
/// after the kill (distinct from the entry cube location).
const DEATH_CUBE: (i32, i32, i32) = (177615, 114941, -7709);
/// `startQuestTimer("CLEAR_ZONE", 900000)` — the lair empties 15 minutes after
/// the kill.
const CLEAR_ZONE_SECS: u64 = 900;

/// `onKill` for Antharas: despawn the adds, play the death cinematic, drop the
/// exit cube, and arm the 15-minute zone clear. The respawn window and the DEAD
/// status are already set by `grand_boss::on_grand_boss_killed`, which runs
/// first on the shared death path.
pub(crate) fn on_antharas_killed(world: &mut World, antharas_oid: i32) {
    // `DESPAWN_MINIONS`: delete every Behemoth/Terasque left in the lair.
    for oid in lair_minions(world) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }

    // Death cinematic + sound, to the lair.
    let cam = network::server_packets::special_camera(
        antharas_oid,
        1200,
        20,
        -10,
        0,
        10000,
        13000,
        0,
        0,
        0,
        0,
        0,
    );
    broadcast_to_lair(world, &cam);
    broadcast_to_lair(world, &network::server_packets::play_sound("BS01_D"));

    // The exit cube — `AntharasHeart` already routes its `teleportOut` talk.
    crate::game_loop::npc::spawn::spawn_npc_at(
        world,
        CUBE,
        DEATH_CUBE.0,
        DEATH_CUBE.1,
        DEATH_CUBE.2,
        0,
    );

    world.scheduler.schedule(
        world.tick + CLEAR_ZONE_SECS * TICKS_PER_SECOND,
        ScheduledTask::AntharasClearZone,
    );
}

/// `onKill(BEHEMOTH)` by a killer inside the nest: one fewer counted add, so
/// the waves can refill the room. (Java leaves Terasques counted.)
pub(crate) fn on_behemoth_killed(world: &mut World, killer_oid: i32) {
    let killer = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    if !super::common::in_boss_zone_strict(world, LAIR_ZONE_ID, killer) {
        return;
    }
    let Some(antharas) = find_antharas(world) else {
        return;
    };
    if let Some(s) = world
        .objects
        .get_component_mut::<AntharasMinions>(&antharas)
    {
        s.count -= 1;
    }
}

/// Brought back from the table (`spawn_from_record`): every state but
/// IN_FIGHT rests at the idle point (`resolve_at_boot` puts him there);
/// WAITING re-arms the entry clock and IN_FIGHT the fight's beats, as the
/// constructor does. A fresh respawn (`CLEAR_STATUS`) shakes the world.
pub(crate) fn on_spawned_from_record(
    world: &mut World,
    antharas_oid: i32,
    status: i32,
    fresh: bool,
) {
    // `onSpawn`: the regeneration beat, whatever the state.
    arm_regen(world, antharas_oid);
    if fresh {
        let pkt = network::server_packets::earthquake(
            ANTHARAS_HOME.0,
            ANTHARAS_HOME.1,
            ANTHARAS_HOME.2,
            20,
            10,
        );
        world.broadcast_to_all_online(&pkt);
        return;
    }
    match status {
        WAITING => {
            let wait_secs = world.cfg.grand_boss.antharas_wait_minutes.max(1) as u64 * 60;
            world.scheduler.schedule(
                world.tick + wait_secs * TICKS_PER_SECOND,
                ScheduledTask::AntharasSpawn,
            );
        }
        IN_FIGHT => {
            world.objects.add_components(
                &antharas_oid,
                super::combat::BossCombat {
                    last_attack_tick: world.tick,
                    ..Default::default()
                },
            );
            begin_waves(world, antharas_oid);
            world.scheduler.schedule(
                world.tick + MINUTE_TICKS,
                ScheduledTask::AntharasCheckAttack { antharas_oid },
            );
        }
        _ => {}
    }
}

/// `CLEAR_ZONE`: teleport every lingering player out, then despawn every NPC
/// still in the lair (the cube and any straggler minions).
///
/// J, fixed: Java's `RESPAWN_ANTHARAS` leaves the timer armed, so an
/// Antharas an administrator brought back within the quarter hour was
/// deleted by it with the cube. Only a dead Antharas' nest is cleared.
pub(crate) fn handle_clear_zone(world: &mut World) {
    if matches!(crate::game_loop::npc::bosses::grand_boss::status(world, ANTHARAS), Some(s) if s != DEAD)
    {
        return;
    }
    for player_oid in players_in_lair_oids(world, LAIR_ZONE_ID) {
        teleport_out(world, player_oid);
    }
    for oid in super::common::npcs_in_zone(world, LAIR_ZONE_ID) {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
}

/// Behemoth/Terasque adds and Dragon Bombers standing in the lair zone (Java's
/// `DESPAWN_MINIONS` set).
fn lair_minions(world: &World) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(LAIR_ZONE_ID) else {
        return Vec::new();
    };
    world
        .npc_regions
        .values()
        .flatten()
        .copied()
        .filter(|oid| {
            let is_minion = world
                .objects
                .get_component::<data::model::npc::Npc>(oid)
                .is_some_and(|n| [BEHEMOTH, TERASQUE, BOMBER].contains(&n.npc_id));
            is_minion && in_zone(world, *oid, zone)
        })
        .collect()
}
