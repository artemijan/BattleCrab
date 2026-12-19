//! Lindvior above the Altar of Sacrifice, Kato Sicanus who lets a raid in, the
//! herald of Rune and the whirlwinds — port of
//! `dist/game/data/scripts/ai/bosses/Lindvior/`, a grand boss of the open
//! world. The raid turns on four generators, charges the cannons from them
//! while Lindvior's brood comes for them, and brings him down; he takes to the
//! air at 80% and at 50% of his health, and lands at 70% and for good at 25%.
//!
//! F239. Java hung everything that happens at 75, 60, 40, 35 and 20% behind a
//! test for "80% or less" that always came first, so the great whirlwind and
//! the small ones never came. He changed his form only between two marks, so a
//! raid that brought him down faster killed him on the ground, and nothing
//! followed. Each form began his brood anew and left the last one coming, and
//! his death ended one of the five. Any monster that came into the place
//! called off the end of a fight that was lost or left. The calls to protect
//! the generators were begun once for each player and never ended. Of his
//! blows, the body slam and the tail swipe could not be reached; the binding
//! as he takes off had no target. The flight over the place was shown from an
//! NPC already gone. One whirlwind's end stopped all the others, they threw
//! people in one of a few directions only, and the great one healed whoever
//! had less left than it leaves. A second raid was let in while the first was
//! at the generators.

use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{instance_of, is_dead, send_to_player};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::abnormal::is_blocked_from_actions;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::zones::{broadcast_to_zone, players_in_zone};
use crate::geo::distance::within_3d;
use crate::model::components::combat::{Casting, Intent};
use crate::model::components::stats::{PlayerVitals, Vitals};
use crate::model::skill::effects::FlyTiming;
use crate::network::{enter_world, server_packets as sp};
use crate::world::World;

/// The last of his forms, the one whose death counts.
pub const LINDVIOR: i32 = 29240;
const ON_THE_GROUND: i32 = 25899;
const IN_THE_AIR: i32 = 19424;
/// What is seen of him while the cannons are charged.
const IMAGE: i32 = 19423;
const CAMERA: i32 = 19428;
const GENERATOR: i32 = 19477;
const GUARD: i32 = 19479;
const RAIDER_1: i32 = 25895;
const RAIDER_2: i32 = 25896;
const RAIDER_3: i32 = 25897;
const LYN_DRACO_1: i32 = 29241;
const LYN_DRACO_2: i32 = 29242;
const LYN_DRACO_3: i32 = 29243;
const CYCLONE: i32 = 25898;
const GIANT_CYCLONE: i32 = 19427;
const LIONEL: i32 = 33886;
const KATO: i32 = 33881;

const SERVITORS: [i32; 6] = [
    RAIDER_1,
    RAIDER_2,
    RAIDER_3,
    LYN_DRACO_2,
    LYN_DRACO_1,
    LYN_DRACO_3,
];
/// Everything the fight brings: what its end takes away.
const BROOD: [i32; 16] = [
    LINDVIOR,
    ON_THE_GROUND,
    IN_THE_AIR,
    IMAGE,
    CAMERA,
    GENERATOR,
    GUARD,
    RAIDER_1,
    RAIDER_2,
    RAIDER_3,
    LYN_DRACO_1,
    LYN_DRACO_2,
    LYN_DRACO_3,
    CYCLONE,
    GIANT_CYCLONE,
    LIONEL,
];

/// `Lindvior Boss`.
pub const LAIR: i32 = 12107;
const CENTER: (i32, i32, i32) = (46_424, -26_200, -1400);
const ENTRANCE: (i32, i32, i32) = (46_929, -28_807, -1400);
const CAMERA_PLACE: (i32, i32, i32, i32) = (45_259, -27_115, -638, 41_325);
const LIONEL_PLACE: (i32, i32, i32, i32) = (42_630, -48_231, -792, 855);

const RECHARGE_POSSIBLE: (i32, i32) = (15605, 1);
const RECHARGE: (i32, i32) = (15606, 1);
const RECHARGE_RANGE: i32 = 900;
const REFLECT: (i32, i32) = (15592, 1);
const MASS_HELL_BINDING: (i32, i32) = (11052, 6);
const MIGHTY_WIND_STRIKE: (i32, i32) = (15274, 1);
/// His blows on the ground, in the air and at the last, each with the highest
/// roll that brings it. Lindvior's Attack (15600) is left out, as in Java,
/// where it could not be reached: its power in the data, 334255, would kill
/// anyone.
const GROUND_BLOWS: [((i32, i32), i32); 4] = [
    ((15271, 1), 2), // Body Slam
    ((15591, 1), 4), // Wind Pull
    ((15273, 1), 5), // Tail Swipe
    ((15430, 1), 7), // Lindvior's Jump
];
const AIR_BLOWS: [((i32, i32), i32); 1] = [((15279, 1), 8)]; // Soar
const LAST_BLOWS: [((i32, i32), i32); 4] = [
    ((15272, 1), 3), // Wind Breath
    ((15591, 1), 4), // Wind Pull
    ((15273, 1), 5), // Tail Swipe
    ((15275, 1), 6), // Tornado
];

const SCALE: i32 = 37495;
const SCALE_CHANCE: f64 = 0.015;

const FIRST_STAGE: i32 = 21_170_112;
const SHIELD: i32 = 21_170_100;
const CANNONS_CONNECTED: i32 = 21_170_110;
const RED_ZONE: i32 = 21_170_120;
const GENERATOR_LIGHTS: [[i32; 2]; 4] = [
    [21_170_102, 21_170_103],
    [21_170_104, 21_170_105],
    [21_170_106, 21_170_107],
    [21_170_108, 21_170_109],
];

/// `Movie.SC_LIND_OPENING`.
const OPENING: i32 = 76;

/// 1802359 to 1802366: what the guards say.
const THE_GENERATOR_IS_CONNECTED_TO_THE_CANNON: i32 = 1_802_359;
const HOLD_ONTO_THE_GENERATOR: i32 = 1_802_360;
const PROTECT_THE_GENERATOR: i32 = 1_802_362;
const WE_WILL_HOLD_OFF_LINDVIOR_S_MINIONS: i32 = 1_802_364;
const ACTIVATE_THE_GENERATOR_HURRY: i32 = 1_802_365;
const ALL_4_GENERATORS_MUST_BE_ACTIVATED: i32 = 1_802_366;
/// 1802378: Lionel Hunter, in Rune.
const WE_JUST_LOCATED_LINDVIOR: i32 = 1_802_378;
/// 14211701 to 14211711: the announcements.
const YOU_MUST_ACTIVATE_THE_4_GENERATORS: i32 = 14_211_701;
const S1_HAS_CHARGED_THE_CANNON: i32 = 14_211_703;
const CHARGE_THE_CANNON_USING_THE_GENERATOR: i32 = 14_211_704;
const A_FEARSOME_POWER_EMANATES_FROM_LINDVIOR: i32 = 14_211_705;
const A_GIGANTIC_WHIRLWIND_HAS_APPEARED: i32 = 14_211_706;
const LINDVIOR_HAS_FALLEN_FROM_THE_SKY: i32 = 14_211_708;
const LINDVIOR_HAS_LANDED: i32 = 14_211_709;
const THE_GENERATOR_HAS_BEEN_DESTROYED: i32 = 14_211_711;
/// 16211701.
const CHARGING: i32 = 16_211_701;
/// `ExSendUIEvent.TYPE_NORNIL`.
const CHARGE_BAR: i32 = 5;

/// `grandboss_data`'s statuses: at the generators, and Lindvior himself.
const WAITING: i32 = 1;
const FIGHTING: i32 = 2;

const GENERATOR_PLACES: [(i32, i32, i32, i32); 4] = [
    (45_288, -30_360, -1432, 0),
    (48_486, -27_175, -1432, 0),
    (45_272, -23_976, -1432, 0),
    (42_088, -27_160, -1432, 0),
];
const GUARD_PLACES: [(i32, i32, i32, i32); 8] = [
    (48_440, -26_824, -1438, 0),
    (48_392, -27_448, -1438, 0),
    (42_136, -27_480, -1438, 0),
    (42_136, -26_840, -1438, 0),
    (44_936, -24_024, -1438, 0),
    (45_592, -24_008, -1438, 0),
    (45_608, -30_312, -1438, 0),
    (44_984, -30_360, -1438, 0),
];
const RAIDER_PLACES: [(i32, i32, i32, i32); 8] = [
    (44_863, -24_272, -1413, 33_713),
    (45_675, -24_272, -1413, 33_713),
    (45_675, -30_057, -1413, 64_987),
    (44_863, -30_057, -1413, 64_987),
    (42_350, -27_563, -1413, 46_871),
    (42_350, -26_809, -1413, 46_871),
    (48_220, -26_809, -1413, 16_383),
    (48_220, -27_563, -1413, 16_383),
];
const LYN_DRACO_PLACES: [(i32, i32, i32, i32); 4] = [
    (45_300, -28_402, -1400, 48_845),
    (46_379, -27_178, -1400, 1154),
    (45_292, -26_043, -1400, 13_027),
    (44_215, -27_172, -1400, 33_966),
];
const CYCLONE_PLACES: [(i32, i32, i32, i32); 5] = [
    (46_256, -30_159, -1430, 57_430),
    (45_155, -29_987, -1430, 14_860),
    (46_219, -27_704, -1430, 1744),
    (46_135, -28_995, -1430, 43_626),
    (47_854, -24_735, -1430, 14_438),
];

/// The fight's stages. From [`FALLEN`] on each is a form of his.
const GATHERING: i32 = 0;
const ACTIVATING: i32 = 1;
const CHARGING_UP: i32 = 2;
const FALLEN: i32 = 3;
const AIRBORNE: i32 = 4;
const GROUNDED: i32 = 5;
const AIRBORNE_AGAIN: i32 = 6;
const LANDED: i32 = 7;
/// A generator is gone; the raid is about to be put out.
const LOST: i32 = 8;

/// His forms, each with the share of his health it begins at.
const FORMS: [(i32, f64); 5] = [
    (ON_THE_GROUND, 1.0),
    (IN_THE_AIR, 0.80),
    (ON_THE_GROUND, 0.70),
    (IN_THE_AIR, 0.50),
    (LINDVIOR, 0.25),
];
/// What is done once on the way down, whatever his form.
const MARKS: [f64; 6] = [0.80, 0.75, 0.60, 0.40, 0.35, 0.20];
const MARK_RED_ZONE: usize = 0;
const MARK_GREAT_WHIRLWIND: usize = 1;
const MARK_WHIRLWINDS: usize = 4;
const MARK_CALM: usize = 5;

const CHARGES: i32 = 6;
/// What one player's recharge adds, and a GM's.
const CHARGE: i32 = 2;
const GM_CHARGE: i32 = 9;

/// How long the place may stand empty.
const EMPTY_SECONDS: u64 = 900;
const WATCH_SECONDS: u64 = 10;

const WATCH_TIMER: &str = "WATCH";
const GENERATORS: &str = "GENERATORS";
const RAIDERS: &str = "RAIDERS";
const ACTIVATE_CALL: &str = "ACTIVATE_CALL";
const SHOUT: &str = "NPC_SHOUT";
const SHIELD_UP: &str = "show_shield_animation";
const MOVIE: &str = "show_movie";
const SHOW_IMAGE: &str = "spawnDummyLindvior";
const PROTECT_CALL: &str = "PROTECT_CALL";
const CHARGE_CALL: &str = "CHARGE_CALL";
const CHARGE_UP: &str = "start_charge";
const LYN_DRACOS: &str = "LYN_DRACOS";
const ATTACK_GENERATOR: &str = "attack_generator";
const BROOD_COMES: &str = "BROOD_COMES";
const REFLECTION: &str = "REFLECTION";
const RED_ZONE_OFF: &str = "stop_red_zone";
const WHIRLWINDS: &str = "WHIRLWINDS";
const OUT: &str = "OUT";
/// What the fight has going on, but for the watch over it.
const TASKS: [&str; 16] = [
    GENERATORS,
    RAIDERS,
    ACTIVATE_CALL,
    SHIELD_UP,
    MOVIE,
    SHOW_IMAGE,
    PROTECT_CALL,
    CHARGE_CALL,
    CHARGE_UP,
    LYN_DRACOS,
    BROOD_COMES,
    REFLECTION,
    RED_ZONE_OFF,
    WHIRLWINDS,
    OUT,
    SHOUT,
];

/// The fight going on at the altar.
#[derive(Debug, Clone, Default)]
pub struct Fight {
    stage: i32,
    /// In the order of [`GENERATOR_PLACES`].
    generators: Vec<i32>,
    active: [bool; 4],
    charge: [i32; 4],
    /// Lindvior, in the form he has now.
    dragon: i32,
    /// How many of [`MARKS`] are behind him.
    marks: usize,
    /// How long nobody has been there.
    empty: u64,
}

fn stage(ctx: &QuestCtx) -> Option<i32> {
    ctx.world.lindvior.as_ref().map(|f| f.stage)
}

/// Everybody at the altar.
pub fn raid(world: &World) -> Vec<i32> {
    let mut players = players_in_zone(world, LAIR);
    players.retain(|&p| instance_of(world, p) == 0);
    players
}

fn living(world: &World, npc_id: i32) -> Vec<i32> {
    let mut all = world.npcs_with_id(npc_id).to_vec();
    all.retain(|&oid| instance_of(world, oid) == 0 && !is_dead(world, oid));
    all
}

fn announce(ctx: &QuestCtx, message: i32, ms: i32, params: &[&str]) {
    let pkt = sp::ex_show_screen_message_npc_string_effect(message, 2, ms, true, params);
    broadcast_to_zone(ctx.world, LAIR, &pkt);
}

fn light(world: &World, emitter: i32, on: bool) {
    broadcast_to_zone(world, LAIR, &enter_world::event_trigger(emitter, on));
}

fn spawn_all(ctx: &mut QuestCtx, npc_id: i32, places: &[(i32, i32, i32, i32)]) -> Vec<i32> {
    places
        .iter()
        .filter_map(|&place| ctx.add_spawn(npc_id, place, true, 0, 0))
        .collect()
}

/// `spawnServitor`: so many of these, all near one spot near him.
fn spawn_brood(ctx: &mut QuestCtx, count: i32, radius: i32, npc_ids: &[i32]) {
    let dragon = ctx.world.lindvior.as_ref().map_or(0, |f| f.dragon);
    let Some((x, y, z, heading)) = ctx.npc_location(dragon) else {
        return;
    };
    let x = x + ctx.roll(radius * 2 + 1) - radius;
    let y = y + ctx.roll(radius * 2 + 1) - radius;
    for _ in 0..count {
        let npc_id = npc_ids[ctx.roll(npc_ids.len() as i32) as usize];
        ctx.add_spawn(npc_id, (x, y, z, heading), true, 0, 0);
    }
}

fn say_all(ctx: &mut QuestCtx, lines: &[i32]) {
    for guard in living(ctx.world, GUARD) {
        let line = lines[ctx.roll(lines.len() as i32) as usize];
        ctx.npc_say_of(guard, line);
    }
}

/// The party, or channel, is in: the fight begins.
fn begin(ctx: &mut QuestCtx) {
    ctx.world.lindvior = Some(Fight::default());
    grand_boss::set_status(ctx.world, LINDVIOR, WAITING);
    for (event, seconds, repeating) in [(WATCH_TIMER, WATCH_SECONDS, true), (GENERATORS, 3, false)]
    {
        crate::game_loop::quests::timers::add(
            ctx.world,
            SCRIPT,
            event,
            seconds * 1000,
            0,
            0,
            repeating,
        );
    }
}

/// What the fight brought goes, and what it had begun ends.
fn clean(world: &mut World, but: i32) {
    for task in TASKS {
        world.script_timers.cancel(SCRIPT, task);
    }
    for npc_id in BROOD {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if oid != but && instance_of(world, oid) == 0 {
                crate::game_loop::npc::on_decay(world, oid);
            }
        }
    }
}

/// Nobody won: out with everyone, and he may be challenged again.
fn fail(world: &mut World) {
    clean(world, 0);
    world.lindvior = None;
    let lights = [FIRST_STAGE, SHIELD, CANNONS_CONNECTED, RED_ZONE];
    for emitter in lights.into_iter().chain(GENERATOR_LIGHTS.concat()) {
        light(world, emitter, false);
    }
    for player in raid(world) {
        let pick = world.roll(i32::MAX) as usize;
        crate::game_loop::combat::death::teleport_to_town(world, player, pick);
    }
    grand_boss::set_status(world, LINDVIOR, grand_boss::ALIVE);
}

/// The four generators and their guards.
fn bring_generators(ctx: &mut QuestCtx) {
    light(ctx.world, FIRST_STAGE, true);
    let mut generators = Vec::new();
    for place in GENERATOR_PLACES {
        let Some(generator) = ctx.add_spawn(GENERATOR, place, false, 0, 0) else {
            continue;
        };
        ctx.npc_disable_core_ai(generator);
        ctx.npc_set_display_effect(generator, 1);
        ctx.npc_stay_put(generator);
        ctx.npc_set_invul(generator, true);
        generators.push(generator);
    }
    for place in GUARD_PLACES {
        if let Some(guard) = ctx.add_spawn(GUARD, place, false, 0, 0) {
            ctx.npc_stay_put(guard);
            ctx.npc_set_invul(guard, true);
        }
    }
    if let Some(fight) = &mut ctx.world.lindvior {
        fight.stage = ACTIVATING;
        fight.generators = generators;
    }
    ctx.add_timer(RAIDERS, 30_000, 0, 0);
    ctx.add_timer(ACTIVATE_CALL, 10_000, 0, 0);
    let seconds = 10 + ctx.roll(5) as u64;
    ctx.add_timer(SHOUT, seconds * 1000, 0, 0);
}

/// Four of them run: he is shown, and they can be charged, and hurt.
fn all_active(ctx: &mut QuestCtx) {
    let Some(fight) = &mut ctx.world.lindvior else {
        return;
    };
    fight.stage = CHARGING_UP;
    let generators = fight.generators.clone();
    ctx.cancel_timer(ACTIVATE_CALL, 0, 0);
    ctx.cancel_timer(SHOUT, 0, 0);
    for generator in generators {
        ctx.npc_set_display_effect(generator, 1);
        ctx.npc_set_invul(generator, false);
        ctx.npc_broadcast_info(generator);
    }
    light(ctx.world, FIRST_STAGE, false);
    say_all(ctx, &[ALL_4_GENERATORS_MUST_BE_ACTIVATED]);
    if let Some(camera) = ctx.add_spawn(CAMERA, CAMERA_PLACE, false, 0, 0) {
        let pkt = sp::special_camera(camera, 3300, 200, 20, 11_000, 0, 10_500, 0, 8, 1, 0, 0);
        broadcast_to_zone(ctx.world, LAIR, &pkt);
    }
    ctx.add_timer(SHIELD_UP, 2000, 0, 0);
    ctx.add_timer(PROTECT_CALL, 10_000, 0, 0);
    ctx.add_timer(MOVIE, 13_000, 0, 0);
    ctx.add_timer(CHARGE_UP, 45_000, 0, 0);
    ctx.add_timer(LYN_DRACOS, 55_000, 0, 0);
}

/// Every twenty seconds: whoever stands by a generator that is ready charges
/// it.
fn charge_up(ctx: &mut QuestCtx) {
    let Some(fight) = &ctx.world.lindvior else {
        return;
    };
    let waiting: Vec<i32> = (0..fight.generators.len())
        .filter(|&i| fight.charge[i] < CHARGES)
        .map(|i| fight.generators[i])
        .collect();
    for generator in waiting {
        if is_casting(ctx.world, generator)
            || ctx.is_affected_by_skill(generator, RECHARGE_POSSIBLE.0)
        {
            continue;
        }
        ctx.npc_do_cast(generator, generator, RECHARGE_POSSIBLE);
        for player in ctx.visible_players(generator, RECHARGE_RANGE) {
            recharge(ctx, player, generator);
        }
        for guard in living(ctx.world, GUARD) {
            if !within_3d(ctx.world, guard, generator, f64::from(RECHARGE_RANGE)) {
                continue;
            }
            ctx.npc_set_invul(guard, false);
            ctx.npc_do_cast(guard, generator, RECHARGE);
            let lines = [
                HOLD_ONTO_THE_GENERATOR,
                THE_GENERATOR_IS_CONNECTED_TO_THE_CANNON,
            ];
            let line = lines[ctx.roll(2) as usize];
            ctx.npc_say_of(guard, line);
        }
    }
}

/// `p.getAI().setIntention(IDLE); p.setTarget(generator); p.doCast(RECHARGE)`.
fn recharge(ctx: &mut QuestCtx, player: i32, generator: i32) {
    let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) else {
        return;
    };
    if is_dead(ctx.world, player)
        || is_casting(ctx.world, player)
        || is_blocked_from_actions(ctx.world, player)
    {
        return;
    }
    let Some(skill) = ctx
        .world
        .data
        .skill_data
        .get(RECHARGE.0, RECHARGE.1)
        .cloned()
    else {
        return;
    };
    crate::game_loop::combat::abort_attack(ctx.world, player);
    ctx.world.objects.remove_component::<Intent>(&player);
    ctx.retarget(player);
    ctx.set_player_target(generator);
    crate::game_loop::skills::cast::start_casting(ctx.world, client, player, &skill, generator);
}

/// The cannons have done their work, and he is down.
fn bring_down(ctx: &mut QuestCtx) {
    light(ctx.world, CANNONS_CONNECTED, true);
    clean(ctx.world, 0);
    grand_boss::set_status(ctx.world, LINDVIOR, FIGHTING);
    ctx.add_spawn(LIONEL, LIONEL_PLACE, false, 0, 0);
    let (x, y, z) = CENTER;
    take_form(ctx, FALLEN, (x, y, z, 0), 0);
    announce(ctx, LINDVIOR_HAS_FALLEN_FROM_THE_SKY, 7000, &[]);
}

fn take_form(
    ctx: &mut QuestCtx,
    stage: i32,
    place: (i32, i32, i32, i32),
    attacker: i32,
) -> Option<()> {
    let (npc_id, share) = FORMS[(stage - FALLEN) as usize];
    let dragon = ctx.add_spawn(npc_id, place, false, 0, 0)?;
    if let Some(v) = ctx.world.objects.get_component_mut::<Vitals>(&dragon) {
        v.cur_hp = f64::from(v.max_hp) * share;
    }
    crate::game_loop::skills::instant::broadcast_hp_bar(ctx.world, dragon);
    let fight = ctx.world.lindvior.as_mut()?;
    fight.stage = stage;
    fight.dragon = dragon;
    ctx.npc_social_action(dragon, 1);
    if npc_id == IN_THE_AIR && attacker != 0 {
        ctx.npc_do_cast(dragon, attacker, MASS_HELL_BINDING);
    }
    ctx.add_timer(BROOD_COMES, 60_000, 0, 0);
    Some(())
}

/// Beaten below the next mark, he flies up or lands.
fn change_form(ctx: &mut QuestCtx, stage: i32) {
    let (dragon, attacker) = (ctx.npc, ctx.player);
    let Some(place) = ctx.npc_location(dragon) else {
        return;
    };
    if !ctx.is_oid_dead(dragon) {
        ctx.delete_npc_of(dragon);
    }
    take_form(ctx, stage, place, attacker);
    match stage {
        AIRBORNE => {
            spawn_all(ctx, CYCLONE, &CYCLONE_PLACES);
            spawn_all(ctx, RAIDER_1, &CYCLONE_PLACES);
        }
        GROUNDED => {
            spawn_brood(ctx, 5, 2000, &SERVITORS);
            spawn_all(ctx, RAIDER_3, &CYCLONE_PLACES);
            ctx.add_timer(REFLECTION, 5000, 0, 0);
        }
        LANDED => {
            announce(ctx, LINDVIOR_HAS_LANDED, 5000, &[]);
            spawn_brood(ctx, 1, 300, &[GIANT_CYCLONE]);
            for npc_id in [CYCLONE, LYN_DRACO_1, LYN_DRACO_2] {
                spawn_all(ctx, npc_id, &CYCLONE_PLACES);
            }
        }
        _ => {}
    }
}

/// One of [`MARKS`] is behind him.
fn pass_mark(ctx: &mut QuestCtx, mark: usize) {
    let dragon = ctx.npc;
    ctx.npc_social_action(dragon, 1);
    match mark {
        MARK_RED_ZONE => {
            light(ctx.world, RED_ZONE, true);
            announce(ctx, A_FEARSOME_POWER_EMANATES_FROM_LINDVIOR, 2000, &[]);
            ctx.add_timer(RED_ZONE_OFF, 10_000, 0, 0);
        }
        MARK_GREAT_WHIRLWIND => {
            spawn_brood(ctx, 1, 300, &[GIANT_CYCLONE]);
            spawn_all(ctx, RAIDER_2, &CYCLONE_PLACES);
            announce(ctx, A_GIGANTIC_WHIRLWIND_HAS_APPEARED, 2000, &[]);
        }
        MARK_WHIRLWINDS => ctx.add_timer(WHIRLWINDS, 20_000, 0, 0),
        MARK_CALM => ctx.cancel_timer(WHIRLWINDS, 0, 0),
        _ => {}
    }
}

/// Is anybody still there?
fn watch(ctx: &mut QuestCtx) {
    let empty = raid(ctx.world).is_empty();
    let Some(fight) = &mut ctx.world.lindvior else {
        ctx.cancel_timer(WATCH_TIMER, 0, 0);
        return;
    };
    fight.empty = if empty {
        fight.empty + WATCH_SECONDS
    } else {
        0
    };
    if fight.empty >= EMPTY_SECONDS {
        fail(ctx.world);
    }
}

fn is_casting(world: &World, oid: i32) -> bool {
    world.objects.has_component::<Casting>(&oid)
}

fn blow(ctx: &mut QuestCtx) {
    let (dragon, attacker) = (ctx.npc, ctx.player);
    if is_casting(ctx.world, dragon) || ctx.is_oid_dead(dragon) {
        return;
    }
    let blows: &[_] = match ctx.npc_id {
        ON_THE_GROUND => &GROUND_BLOWS,
        IN_THE_AIR => &AIR_BLOWS,
        _ => &LAST_BLOWS,
    };
    let roll = ctx.roll(100);
    let skill = blows
        .iter()
        .find(|(_, highest)| roll <= *highest)
        .map_or(MIGHTY_WIND_STRIKE, |(skill, _)| *skill);
    ctx.npc_do_cast(dragon, attacker, skill);
}

const SCRIPT: &str = "Lindvior";

pub struct Lindvior;

impl QuestScript for Lindvior {
    fn id(&self) -> i32 {
        // A raid, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Lindvior"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GENERATOR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GENERATOR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[GENERATOR]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ON_THE_GROUND, IN_THE_AIR, LINDVIOR]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[ON_THE_GROUND, IN_THE_AIR, LINDVIOR]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[ON_THE_GROUND, IN_THE_AIR, LINDVIOR, GENERATOR]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[GENERATOR]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let generator = ctx.npc;
        let idle = ctx.world.lindvior.as_ref().is_some_and(|f| {
            f.stage == ACTIVATING
                && (0..f.generators.len()).any(|i| f.generators[i] == generator && !f.active[i])
        });
        let page = if idle { "19477.html" } else { "19477-01.html" };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let generator = ctx.npc;
        if event != "stage_1_activate_generator" {
            return None;
        }
        let fight = ctx.world.lindvior.as_mut()?;
        let index = fight.generators.iter().position(|&g| g == generator)?;
        if fight.stage != ACTIVATING || fight.active[index] {
            return None;
        }
        fight.active[index] = true;
        let all = fight.active == [true; 4];
        ctx.npc_set_display_effect(generator, 2);
        for emitter in GENERATOR_LIGHTS[index] {
            light(ctx.world, emitter, true);
        }
        for player in raid(ctx.world) {
            if let Some((x, y, z)) = pos_of(ctx.world, player) {
                send_to_player(ctx.world, player, sp::earthquake(x, y, z, 20, 10));
            }
        }
        if all {
            all_active(ctx);
        }
        None
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        let (generator, caster) = (ctx.npc, ctx.player);
        if skill_id != RECHARGE.0 || !targets.contains(&generator) {
            return;
        }
        let charge = if crate::game_loop::helpers::is_gm(ctx.world, caster) {
            GM_CHARGE
        } else {
            CHARGE
        };
        let Some(fight) = &mut ctx.world.lindvior else {
            return;
        };
        let Some(index) = fight.generators.iter().position(|&g| g == generator) else {
            return;
        };
        if fight.stage != CHARGING_UP || fight.charge[index] >= CHARGES {
            return;
        }
        fight.charge[index] = (fight.charge[index] + charge).min(CHARGES);
        let now = fight.charge[index];
        let all = fight.charge == [CHARGES; 4];
        let name = ctx.player_name();
        let told = sp::ex_show_screen_message_npc_string_effect(
            S1_HAS_CHARGED_THE_CANNON,
            2,
            10_000,
            true,
            &[&name],
        );
        for player in ctx.visible_players(generator, 3000) {
            send_to_player(ctx.world, player, told.clone());
            let values = [-1, now, CHARGES, -1, -1];
            let bar = sp::ex_send_ui_event_of_type(player, CHARGE_BAR, values, CHARGING, &[]);
            send_to_player(ctx.world, player, bar);
        }
        if all {
            bring_down(ctx);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (dragon, attacker) = (ctx.npc, ctx.player);
        let Some(fight) = &ctx.world.lindvior else {
            blow(ctx);
            return;
        };
        if fight.dragon != dragon || ctx.is_oid_dead(dragon) {
            return;
        }
        let (stage, marks) = (fight.stage, fight.marks);
        if let Some(lair) = ctx.world.data.zone_data.by_id(LAIR) {
            let within = |oid| crate::game_loop::helpers::in_zone(ctx.world, oid, lair);
            let (attacker_in, dragon_in) = (within(attacker), within(dragon));
            if !attacker_in {
                tracing::warn!("Lindvior: {attacker} struck him from outside the zone");
                crate::game_loop::combat::death::player_do_die(ctx.world, attacker, 0);
            }
            if !dragon_in {
                ctx.npc_teleport(dragon, CENTER);
            }
        }
        let health = ctx.npc_hp_ratio();
        if marks < MARKS.len() && health <= MARKS[marks] {
            if let Some(fight) = &mut ctx.world.lindvior {
                fight.marks += 1;
            }
            pass_mark(ctx, marks);
        }
        if stage < LANDED && health < FORMS[(stage + 1 - FALLEN) as usize].1 {
            change_form(ctx, stage + 1);
            return;
        }
        blow(ctx);
    }

    /// A scale may fall for anybody there, more of them the further he is.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        _attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<f64> {
        let fight = ctx.world.lindvior.as_ref()?;
        let count = match (fight.stage, fight.marks) {
            (LANDED.., _) => return None,
            (_, n) if n > MARK_WHIRLWINDS => 4,
            (GROUNDED | AIRBORNE_AGAIN, _) => 3,
            (_, n) if n > MARK_GREAT_WHIRLWIND => 2,
            _ => 1,
        };
        let attacker = ctx.player;
        for player in raid(ctx.world) {
            ctx.retarget(player);
            ctx.give_item_randomly(SCALE, count, -1, SCALE_CHANCE, true);
        }
        ctx.retarget(attacker);
        None
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let npc = ctx.npc;
        let Some(fight) = &mut ctx.world.lindvior else {
            return;
        };
        if ctx.npc_id == GENERATOR {
            if fight.stage == CHARGING_UP && fight.generators.contains(&npc) {
                fight.stage = LOST;
                announce(ctx, THE_GENERATOR_HAS_BEEN_DESTROYED, 5000, &[]);
                clean(ctx.world, npc);
                ctx.add_timer(OUT, 20_000, 0, 0);
            }
            return;
        }
        if fight.dragon != npc {
            return;
        }
        let stage = fight.stage;
        if stage < LANDED {
            change_form(ctx, stage + 1);
            return;
        }
        // The world hears of it from Tersi's Herald.
        ctx.world.lindvior = None;
        ctx.cancel_timer(WATCH_TIMER, 0, 0);
        clean(ctx.world, npc);
        light(ctx.world, RED_ZONE, false);
        light(ctx.world, SHIELD, false);
        light(ctx.world, FIRST_STAGE, true);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(stage) = stage(ctx) else {
            return;
        };
        match event {
            WATCH_TIMER => watch(ctx),
            OUT => fail(ctx.world),
            GENERATORS if stage == GATHERING => bring_generators(ctx),
            RAIDERS => {
                for place in RAIDER_PLACES {
                    let npc_id = if ctx.roll(10) <= 5 {
                        RAIDER_3
                    } else {
                        RAIDER_1
                    };
                    if let Some(raider) = ctx.add_spawn(npc_id, place, true, 0, 0) {
                        set_on_generator(ctx, raider);
                    }
                }
                ctx.add_timer(RAIDERS, 80_000, 0, 0);
            }
            ACTIVATE_CALL => {
                announce(ctx, YOU_MUST_ACTIVATE_THE_4_GENERATORS, 7000, &[]);
                ctx.add_timer(ACTIVATE_CALL, 20_000, 0, 0);
            }
            SHOUT => {
                let lines = [
                    ACTIVATE_THE_GENERATOR_HURRY,
                    WE_WILL_HOLD_OFF_LINDVIOR_S_MINIONS,
                ];
                say_all(ctx, &lines);
                let seconds = 10 + ctx.roll(5) as u64;
                ctx.add_timer(SHOUT, seconds * 1000, 0, 0);
            }
            SHIELD_UP => {
                light(ctx.world, SHIELD, true);
                say_all(ctx, &[THE_GENERATOR_IS_CONNECTED_TO_THE_CANNON]);
            }
            MOVIE => {
                for camera in living(ctx.world, CAMERA) {
                    ctx.delete_npc_of(camera);
                }
                for player in raid(ctx.world) {
                    ctx.play_movie(player, OPENING);
                }
                ctx.add_timer(SHOW_IMAGE, 23_200, 0, 0);
            }
            SHOW_IMAGE => {
                let (x, y, z) = CENTER;
                if let Some(image) = ctx.add_spawn(IMAGE, (x, y, z, 0), false, 0, 0) {
                    ctx.npc_set_targetable(image, false);
                    ctx.npc_disable_core_ai(image);
                }
                ctx.add_timer(CHARGE_CALL, 40_000, 0, 0);
            }
            PROTECT_CALL => {
                announce(ctx, PROTECT_THE_GENERATOR, 7000, &[]);
                ctx.add_timer(PROTECT_CALL, 18_000, 0, 0);
            }
            CHARGE_CALL => {
                announce(ctx, CHARGE_THE_CANNON_USING_THE_GENERATOR, 7000, &[]);
                ctx.add_timer(CHARGE_CALL, 20_000, 0, 0);
            }
            CHARGE_UP => {
                charge_up(ctx);
                ctx.add_timer(CHARGE_UP, 20_000, 0, 0);
            }
            LYN_DRACOS => {
                for draco in spawn_all(ctx, LYN_DRACO_1, &LYN_DRACO_PLACES) {
                    ctx.npc_stay_put(draco);
                    ctx.add_repeating_timer(ATTACK_GENERATOR, 10_000, draco, 0);
                }
                ctx.add_timer(LYN_DRACOS, 60_000, 0, 0);
            }
            ATTACK_GENERATOR => attack_generator(ctx),
            BROOD_COMES => {
                spawn_brood(ctx, 2, 1000, &SERVITORS);
                ctx.add_timer(BROOD_COMES, 180_000, 0, 0);
            }
            REFLECTION => {
                let dragon = ctx.world.lindvior.as_ref().map_or(0, |f| f.dragon);
                ctx.npc_do_cast(dragon, dragon, REFLECT);
                ctx.add_timer(REFLECTION, 80_000, 0, 0);
            }
            RED_ZONE_OFF => light(ctx.world, RED_ZONE, false),
            WHIRLWINDS => {
                for place in CYCLONE_PLACES {
                    ctx.add_spawn(CYCLONE, place, true, 60_000, 0);
                    ctx.add_spawn(LYN_DRACO_2, place, true, 0, 0);
                }
                ctx.add_timer(WHIRLWINDS, 60_000, 0, 0);
            }
            _ => {}
        }
    }
}

/// One of those who come for the generators: the nearest one, and its guards.
fn set_on_generator(ctx: &mut QuestCtx, raider: i32) {
    for npc in ctx.visible_npcs(raider, Some(800)) {
        match crate::game_loop::npc::npc_id_of(ctx.world, npc) {
            Some(GUARD) => {
                ctx.npc_reduce_current_hp(raider, 1.0, npc);
                ctx.npc_reduce_current_hp(npc, 1.0, raider);
            }
            Some(GENERATOR) => ctx.npc_add_damage_hate(raider, npc, 500.0, 98.0),
            _ => {}
        }
    }
}

/// A Lyn Draco goes for the generator nearest to it, and strikes it from
/// beside it.
fn attack_generator(ctx: &mut QuestCtx) {
    let draco = ctx.npc;
    if ctx.is_oid_dead(draco) {
        return;
    }
    let Some((x, y, _)) = pos_of(ctx.world, draco) else {
        return;
    };
    let nearest = living(ctx.world, GENERATOR)
        .into_iter()
        .filter_map(|g| pos_of(ctx.world, g).map(|at| (g, at)))
        .min_by_key(|(_, at)| i64::from(at.0 - x).pow(2) + i64::from(at.1 - y).pow(2));
    let Some((generator, at)) = nearest else {
        return;
    };
    ctx.npc_move_to(draco, at);
    if within_3d(ctx.world, draco, generator, 500.0) {
        ctx.npc_reduce_current_hp(draco, 1.0, generator);
        ctx.npc_reduce_current_hp(generator, 1.0, draco);
    }
}

pub struct KatoSicanus;

impl QuestScript for KatoSicanus {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "KatoSicanus"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Lindvior/KatoSicanus"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KATO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KATO]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KATO]
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33881.html".to_string())
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "teleport" || ctx.npc_id != KATO {
            return None;
        }
        let (x, y, z) = ENTRANCE;
        let status = grand_boss::status(ctx.world, LINDVIOR)?;
        if crate::game_loop::helpers::is_gm(ctx.world, ctx.player) {
            ctx.teleport_scattered(x, y, z);
            if status == grand_boss::ALIVE {
                begin(ctx);
            }
            return None;
        }
        if status == grand_boss::dead_status(LINDVIOR) {
            return Some("33881-2.html".to_string());
        }
        if status != grand_boss::ALIVE {
            return Some("33881-1.html".to_string());
        }
        if !ctx.leads_group() {
            return Some("33881-3.html".to_string());
        }
        let members = ctx.players_for_each(true, true);
        let cfg = &ctx.world.cfg.grand_boss;
        let (min, max) = (cfg.lindvior_min_players, cfg.lindvior_max_players);
        let min_level = cfg.lindvior_min_level;
        let range = ctx.world.cfg.character.alt_party_range;
        if !(min..=max).contains(&(members.len() as i32))
            || !members
                .iter()
                .all(|&member| ctx.in_range_of_npc(member, range, true))
        {
            return Some(
                ctx.get_htm("33881-4.html")
                    .replace("%min%", &min.to_string())
                    .replace("%max%", &max.to_string()),
            );
        }
        let leader = ctx.player;
        for &member in &members {
            ctx.retarget(member);
            if ctx.player_level() < min_level {
                ctx.retarget(leader);
                return Some(
                    ctx.get_htm("33881-5.html")
                        .replace("%minLevel%", &min_level.to_string()),
                );
            }
        }
        for member in members {
            ctx.retarget(member);
            ctx.teleport_scattered(x, y, z);
        }
        begin(ctx);
        None
    }
}

/// Lionel Hunter runs up and down Rune for as long as Lindvior is down.
pub struct LindviorHerald;

impl QuestScript for LindviorHerald {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LindviorHerald"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Lindvior"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[LIONEL]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let lionel = ctx.npc;
        let seconds = 10 + ctx.roll(5) as u64;
        ctx.add_timer(SHOUT, seconds * 1000, lionel, 0);
        ctx.npc_start_route(lionel, "Rune_Lionel");
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == SHOUT {
            let lionel = ctx.npc;
            ctx.npc_say_of(lionel, WE_JUST_LOCATED_LINDVIOR);
            let seconds = 10 + ctx.roll(5) as u64;
            ctx.add_timer(SHOUT, seconds * 1000, lionel, 0);
        }
    }
}

const THROW: &str = "rnd_small";
const DRAIN: &str = "rnd_big";
const SPENT: &str = "despawn";

/// The whirlwinds: a small one throws those near it, once; the great one
/// leaves them a fifth of their strength.
pub struct Vortex;

impl QuestScript for Vortex {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Vortex"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Lindvior"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[CYCLONE, GIANT_CYCLONE]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[CYCLONE, GIANT_CYCLONE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let vortex = ctx.npc;
        ctx.npc_set_running(vortex);
        if let Some(&player) = ctx.visible_players(vortex, 4000).first() {
            ctx.npc_attack_player_desire(vortex, player);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let vortex = ctx.npc;
        let (event, ms) = if ctx.npc_id == CYCLONE {
            (THROW, 5000)
        } else {
            (DRAIN, 10_000)
        };
        if !ctx.has_timer(event, vortex, 0) && !ctx.has_timer(SPENT, vortex, 0) {
            ctx.add_repeating_timer(event, ms, vortex, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let vortex = ctx.npc;
        if ctx.is_oid_dead(vortex) {
            return;
        }
        match event {
            THROW => {
                let mut caught = ctx.visible_players(vortex, 250);
                caught.retain(|&p| !is_dead(ctx.world, p));
                for &player in &caught {
                    throw(ctx.world, vortex, player);
                }
                if !caught.is_empty() {
                    ctx.cancel_timer(THROW, vortex, 0);
                    ctx.add_timer(SPENT, 5000, vortex, 0);
                }
            }
            DRAIN => {
                let mut caught = ctx.visible_players(vortex, 500);
                caught.retain(|&p| !is_dead(ctx.world, p));
                for &player in &caught {
                    if let Some(v) = ctx.world.objects.get_component_mut::<Vitals>(&player) {
                        v.cur_hp = v.cur_hp.min(f64::from(v.max_hp) * 0.2);
                        v.cur_mp = v.cur_mp.min(f64::from(v.max_mp) * 0.2);
                    }
                    if let Some(v) = ctx.world.objects.get_component_mut::<PlayerVitals>(&player) {
                        v.cur_cp = v.cur_cp.min(1.0);
                    }
                    crate::game_loop::skills::effects::broadcast_vitals(ctx.world, player);
                }
                if !caught.is_empty() && !ctx.has_timer(SPENT, vortex, 0) {
                    ctx.add_timer(SPENT, 60_000, vortex, 0);
                }
            }
            SPENT if ctx.npc_id == CYCLONE => ctx.npc_do_die(vortex, 0),
            SPENT => ctx.delete_npc_of(vortex),
            _ => {}
        }
    }
}

/// Six hundred away from the whirlwind, or as far as the ground allows.
fn throw(world: &mut World, vortex: i32, player: i32) {
    let (Some(from), Some(at)) = (pos_of(world, vortex), pos_of(world, player)) else {
        return;
    };
    let angle = f64::from(at.1 - from.1).atan2(f64::from(at.0 - from.0));
    let x = at.0 + (600.0 * angle.cos()) as i32;
    let y = at.1 + (600.0 * angle.sin()) as i32;
    let dest = world
        .geo_of(player)
        .get_valid_location(at.0, at.1, at.2, x, y, at.2);
    let timing = FlyTiming {
        speed: 800,
        delay: 800,
        animation_speed: 800,
    };
    crate::game_loop::skills::effects::control::fly_creature_to(
        world,
        player,
        dest,
        crate::enums::FlyType::ThrowUp,
        timing,
    );
}
