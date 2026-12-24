//! Balok's prison (instance 167) — port of
//! `dist/game/data/scripts/ai/bosses/Balok/BalokWarzone.java`: a party
//! between 97 and 99, two films, and then Balok. At half his health nothing
//! hurts him until the eight wardens of his cells are dead; he calls them up
//! one at a time and feeds on whoever has come.
//!
//! F238. Balok, the wardens and the one on its way were one set for every
//! party inside, so two fights at once drew on each other. The wardens'
//! coming was put off by every blow, and a warden's death called the next
//! through a timer nobody answered: a raid that kept striking saw none of
//! them and could not hurt him. A warden not killed at once was replaced by
//! another, and its death then counted for nothing. Whoever he meant to lock
//! up was taken even if the spell was never cast, and out of wherever they
//! had gone. No day of return was ever set, so he could be fought again at
//! once. The prison keys of an earlier visit were taken from whoever asked,
//! let in or not, and from no one else.

use crate::game_loop::helpers::instance_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use crate::model::movement::{Position as Side, get_position};

const TEMPLATE: i32 = 167;
const ENTRANCE_PORTAL: i32 = 33523;
pub(crate) const BALOK: i32 = 29218;
const WARDEN: i32 = 23123;
const DISCIPLE: i32 = 29219;
const HELLS_GATE: i32 = 19040;
/// The eye that sees the party come; Baylor's prison has one too.
const EYE: i32 = 29106;
const PRISON_KEY: i32 = 10015;

const DARKNESS_DRAIN: (i32, i32) = (14367, 1);
const REAR_DESTROY: (i32, i32) = (14576, 1);
const EARTH_DEMOLITION: (i32, i32) = (14246, 1);
const IMPRISON: (i32, i32) = (5226, 1);
const INVINCIBILITY: (i32, i32) = (14190, 1);

const SI_BARLOG_OPENING: i32 = 105;
const SI_BARLOG_STORY: i32 = 106;
const S1_LOCKED_AWAY_IN_THE_PRISON: i32 = 1811176;

const BALOKS_PLACE: (i32, i32, i32, i32) = (153_573, 142_071, -12_738, 16_565);
const WARDENS: [(i32, i32, i32, i32); 8] = [
    (154_592, 141_488, -12_738, 26_941),
    (154_759, 142_073, -12_738, 32_333),
    (154_158, 143_112, -12_738, 43_737),
    (152_963, 143_102, -12_738, 53_988),
    (152_360, 142_067, -12_740, 0),
    (152_530, 141_457, -12_740, 7_246),
    (153_571, 140_878, -12_738, 16_756),
    (154_174, 141_057, -12_738, 22_165),
];
const CELLS: [(i32, i32, i32); 8] = [
    (154_428, 140_551, -12_712),
    (155_061, 141_204, -12_704),
    (155_268, 142_097, -12_712),
    (154_438, 143_581, -12_712),
    (152_695, 143_560, -12_704),
    (151_819, 142_063, -12_712),
    (152_055, 141_231, -12_712),
    (153_608, 140_371, -12_712),
];
/// How near to him a warden has come when he feeds on it.
const REACH: f64 = 335.0;
const DISCIPLE_MS: u64 = 600_000;

const STORY: &str = "stage_1_start";
const OPENING: &str = "stage_1_balok_intro";
const COME: &str = "stage_1_spawn_balok";
const CALL: &str = "stage_last_send_minions";
const WALK: &str = "stage_last_minion_walk";
const DISCIPLES: &str = "stage_spawn_apostols";
const LOCK_UP: &str = "imprission_minions";

/// The warden he has called, kept with the instance.
const CALLED: &str = "called";
/// `world.removeNpcs()` after the kill, named by the instance.
const REMOVE_NPCS: &str = "removeNpcs ";

/// Instance statuses: he is there; his wardens are too.
const FIGHTING: i32 = 1;
const GUARDED: i32 = 2;

fn balok(ctx: &QuestCtx, world: i32) -> Option<i32> {
    ctx.instance_alive_npcs(world, BALOK).first().copied()
}

/// The warden he has called, while it lives.
fn called(ctx: &QuestCtx, world: i32) -> Option<i32> {
    let warden = ctx.instance_param(world, CALLED) as i32;
    ctx.instance_alive_npcs(world, WARDEN)
        .contains(&warden)
        .then_some(warden)
}

/// `creature.isBehind(npc)`.
fn is_behind(ctx: &QuestCtx, creature: i32, npc: i32) -> bool {
    let (Some(from), Some(to)) = (pos_of(ctx.world, creature), ctx.npc_location(npc)) else {
        return false;
    };
    get_position(from.0, from.1, to.0, to.1, to.3) == Side::Back
}

fn make_invincible(ctx: &mut QuestCtx, npc: i32) {
    ctx.apply_skill_effects(INVINCIBILITY.0, INVINCIBILITY.1, npc, npc);
}

/// One of the wardens left sets out for him.
fn call_warden(ctx: &mut QuestCtx, world: i32) {
    let left = ctx.instance_alive_npcs(world, WARDEN);
    if left.is_empty() || called(ctx, world).is_some() {
        return;
    }
    let warden = left[ctx.roll(left.len() as i32) as usize];
    ctx.set_instance_param(world, CALLED, i64::from(warden));
    ctx.npc_disable_core_ai(warden);
    ctx.npc_set_running(warden);
    ctx.add_timer(WALK, 2000, warden, 0);
}

/// Every two seconds: a step nearer, or he feeds on the warden before him.
///
/// He feeds once, as in Java: the walk ends with the drain. Round 18: the port
/// had kept the walk going after it, so a warden let live was drained again
/// every time the skill's ten-second reuse ran out. A drain that does not
/// start (he is busy casting) is tried again two seconds later.
fn walk(ctx: &mut QuestCtx, world: i32) {
    let warden = ctx.npc;
    let Some(balok) = balok(ctx, world) else {
        return;
    };
    let (Some(at), Some(to)) = (ctx.npc_location(warden), ctx.npc_location(balok)) else {
        return;
    };
    if f64::from(at.0 - to.0).hypot(f64::from(at.1 - to.1)) > REACH {
        ctx.npc_move_to(warden, (to.0 + 100, to.1 + 50, to.2));
    } else {
        ctx.stop_skill_effects(warden, INVINCIBILITY.0);
        ctx.npc_enable_core_ai(warden);
        if ctx.npc_do_cast(balok, balok, DARKNESS_DRAIN) {
            return;
        }
    }
    ctx.add_timer(WALK, 2000, warden, 0);
}

/// Three in a hundred for each of those beside him: the cells. Java
/// (`forEachVisibleObjectInRange(npc, Player.class, 300, …)`) rolls for every
/// player within 300, the dead too, and casts at each one rolled; the cast
/// decides who is taken (F238: only on a cast that starts).
fn imprison(ctx: &mut QuestCtx, world: i32) {
    let balok = ctx.npc;
    for player in ctx.instance_players(world) {
        if !ctx.in_range_of_npc(player, 300, true) || ctx.roll(100) > 2 {
            continue;
        }
        if ctx.npc_do_cast(balok, player, IMPRISON) {
            ctx.add_timer(LOCK_UP, 4000, balok, player);
        }
    }
}

pub struct BalokWarzone;

impl QuestScript for BalokWarzone {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "BalokWarzone"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Balok"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENTRANCE_PORTAL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENTRANCE_PORTAL]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[ENTRANCE_PORTAL]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[EYE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BALOK]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[BALOK]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[BALOK]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BALOK, WARDEN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_set_display_effect(ctx.npc, 1);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == ENTRANCE_PORTAL {
            ctx.enter_instance(TEMPLATE);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, _world: i32, _first_enter: bool) {
        ctx.take_items(PRISON_KEY, -1);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let is_player = ctx
            .world
            .objects
            .has_component::<crate::model::Player>(&creature);
        if ctx.instance_template(ctx.npc_instance()) == TEMPLATE
            && is_player
            && ctx.npc_script_value() == 0
        {
            ctx.set_npc_script_value(1);
            ctx.add_timer(STORY, 60_000, ctx.npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(world) = event.strip_prefix(REMOVE_NPCS) {
            let world: i32 = world.parse().unwrap_or(0);
            if ctx.instance_template(world) == TEMPLATE {
                ctx.remove_instance_npcs(world);
            }
            return;
        }
        let npc = ctx.npc;
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE || ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            STORY | OPENING => {
                let (movie, next, delay) = if event == STORY {
                    (SI_BARLOG_STORY, OPENING, 72_500)
                } else {
                    (SI_BARLOG_OPENING, COME, 21_300)
                };
                for player in ctx.instance_players(world) {
                    ctx.play_movie(player, movie);
                }
                ctx.add_timer(next, delay, npc, 0);
            }
            COME => {
                ctx.add_spawn(BALOK, BALOKS_PLACE, false, 0, world);
                ctx.set_instance_status(world, FIGHTING);
            }
            CALL => call_warden(ctx, world),
            WALK => walk(ctx, world),
            DISCIPLES => {
                let Some(place) = ctx.npc_location(npc) else {
                    return;
                };
                let player = ctx.player;
                for _ in 0..4 {
                    let disciple = ctx.add_spawn(DISCIPLE, place, true, DISCIPLE_MS, world);
                    if let Some(disciple) = disciple
                        && instance_of(ctx.world, player) == world
                    {
                        ctx.npc_attack_player_desire(disciple, player);
                    }
                }
            }
            // Java teleports the player whatever became of them, a player
            // dead by now too.
            LOCK_UP => {
                let player = ctx.player;
                if instance_of(ctx.world, player) != world {
                    return;
                }
                let (x, y, z) = CELLS[ctx.roll(CELLS.len() as i32) as usize];
                ctx.teleport_to(x, y, z);
                let name = ctx.player_name();
                ctx.instance_screen_message_npc_string(
                    world,
                    S1_LOCKED_AWAY_IN_THE_PRISON,
                    2,
                    5000,
                    false,
                    &[&name],
                );
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let balok = ctx.npc;
        let world = ctx.npc_instance();
        let health = ctx.npc_hp_ratio();
        if ctx.instance_template(world) != TEMPLATE || health <= 0.0 {
            return;
        }
        if health < 0.85 && ctx.instance_status(world) == FIGHTING {
            ctx.set_instance_status(world, GUARDED);
            for place in WARDENS {
                if let Some(warden) = ctx.add_spawn(WARDEN, place, false, 0, world) {
                    make_invincible(ctx, warden);
                }
            }
        }
        if health < 0.50 && ctx.instance_status(world) == GUARDED {
            if ctx.npc_script_value() == 0 {
                ctx.set_npc_script_value(1);
                make_invincible(ctx, balok);
                ctx.add_timer(CALL, 2000, balok, 0);
            }
            imprison(ctx, world);
        }
        if health < 0.25 && ctx.npc_script_value() == 1 {
            ctx.set_npc_script_value(2);
            let player = ctx.player;
            ctx.npc_do_cast(balok, player, EARTH_DEMOLITION);
            if let Some((x, y, z, heading)) = ctx.npc_location(balok) {
                ctx.add_spawn(HELLS_GATE, (x + 100, y + 50, z, heading), false, 0, world);
            }
            ctx.add_timer(DISCIPLES, 2000, balok, player);
        }
    }

    /// What the warden before him had is his, if it still lives.
    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE || skill_id != DARKNESS_DRAIN.0 {
            return;
        }
        if let Some(warden) = called(ctx, world) {
            let balok = ctx.npc;
            let share = ctx.npc_max_hp(warden) / ctx.npc_max_hp(balok);
            ctx.restore_hp_fraction(balok, share);
        }
    }

    /// Whoever uses a skill behind his back gets his answer, and may break
    /// what protects him.
    fn on_skill_see(&self, ctx: &mut QuestCtx, _skill_id: i32, _level: i32, _targets: &[i32]) {
        let (balok, caster) = (ctx.npc, ctx.player);
        if ctx.is_oid_dead(balok) || !is_behind(ctx, caster, balok) {
            return;
        }
        if ctx.is_affected_by_skill(balok, INVINCIBILITY.0) && ctx.roll(100) < 40 {
            ctx.stop_skill_effects(balok, INVINCIBILITY.0);
        }
        ctx.npc_do_cast(balok, caster, REAR_DESTROY);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if ctx.npc_id == BALOK {
            for npc_id in [WARDEN, DISCIPLE, HELLS_GATE] {
                for guard in ctx.instance_alive_npcs(world, npc_id) {
                    ctx.npc_do_die(guard, 0);
                }
            }
            // `world.removeNpcs()`: corpses, eye and gate vanish at once — on
            // the next tick, so that the drops and the quest credit, which
            // follow this hook, still find Balok.
            ctx.add_timer(&format!("{REMOVE_NPCS}{world}"), 0, 0, 0);
            ctx.instance_set_reenter_time(world);
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
            return;
        }
        let Some(balok) = balok(ctx, world) else {
            return;
        };
        if ctx.instance_alive_npcs(world, WARDEN).is_empty() {
            ctx.stop_skill_effects(balok, INVINCIBILITY.0);
        } else if called(ctx, world).is_none() {
            ctx.add_timer(CALL, 2000, balok, 0);
        }
    }
}
