//! Ice Queen's Castle, the fight with Freya (instance templates 139, easy,
//! and 144, hard) — port of
//! `dist/game/data/scripts/ai/bosses/Freya/IceQueensCastleBattle/`.
//!
//! Sirra opens the door; a minute later it closes behind the raid. Stage 1:
//! Freya on foot, with Ice Knights breaking out of the statues and Glaciers
//! that burst into Icy Breaths. At 2% she withdraws; stage 2 is ten knights,
//! then their captain Glakias (in six minutes on hard). Stage 3: Freya
//! again, in the ruined hall; below 20% Kegor and Jinia join in (stage 4).
//! After her fall Kegor deals the last blow, which is the end of
//! [`crate::scripts::quests::q10286_reunion_with_sirra`]'s fight.
//!
//! F208, against Java:
//! - only the quest of the player who spoke to Sirra, then to Kegor, moved
//!   on; it is everyone's inside;
//! - a Freya felled by Kegor or Jinia left the raid without an end, and one
//!   who fell in one blow from above 20% without Kegor;
//! - a player who left during Kegor's entrance stayed invulnerable;
//! - a Freya busy casting or running lost her blizzard, after its warning;
//! - she walked back to her throne whenever she was idle;
//! - a Glacier broken while another was on its way back never returned;
//! - `killFreya` and the stage events answered a hand-made bypass.

use crate::game_loop::npc::ai;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10286_reunion_with_sirra as q10286;
use commons::number::ToNumber;
use data::model::components::combat::Casting;
use data::model::components::player::AdminFlags;
use data::model::npc::Npc;

const FREYA_THRONE: i32 = 29177;
const FREYA_SPELLING: i32 = 29178;
const FREYA_STAND_EASY: i32 = 29179;
const FREYA_STAND_HARD: i32 = 29180;
const INVISIBLE_NPC: i32 = 18919;
const KNIGHT_EASY: i32 = 18855;
const KNIGHT_HARD: i32 = 18856;
const GLACIER: i32 = 18853;
const BREATH: i32 = 18854;
const GLAKIAS_EASY: i32 = 25699;
const GLAKIAS_HARD: i32 = 25700;
const SIRRA: i32 = 32762;
const JINIA: i32 = 32781;
const SUPP_JINIA: i32 = 18850;
const SUPP_KEGOR: i32 = 18851;
const MINIONS: [i32; 4] = [BREATH, GLACIER, KNIGHT_EASY, KNIGHT_HARD];

/// The skills, all of level 1.
const BLIZZARD_EASY: i32 = 6274;
const BLIZZARD_HARD: i32 = 6275;
const BLIZZARD_FORCE: i32 = 6697;
const BLIZZARD_BREATH: i32 = 6299;
const SUICIDE_BREATH: i32 = 6300;
const JINIA_SUPPORT: i32 = 6288;
const KEGOR_SUPPORT: i32 = 6289;
const ICE_STONE: i32 = 6301;
const CANCEL: i32 = 4618;
const POWER_STRIKE: i32 = 6293;
const POINT_TARGET: i32 = 6295;
const CYLINDER_THROW: i32 = 6297;
const SELF_RANGE_BUFF: i32 = 6294;
const LEADER_RUSH: i32 = 6296;
const ICE_BALL: i32 = 6278;
const SUMMON_ELEMENTAL: i32 = 6277;
const SELF_NOVA: i32 = 6279;
const REFLECT_MAGIC: i32 = 6282;
const FREYA_ANGER: i32 = 6285;
const FREYA_BUFF: i32 = 6284;

type Loc = (i32, i32, i32, i32);
const FREYA_SPAWN: Loc = (114_720, -117_085, -11088, 15956);
const FREYA_SPELLING_SPAWN: Loc = (114_723, -117_502, -10672, 15956);
const FREYA_CORPSE: (i32, i32, i32) = (114_767, -114_795, -11200);
const MIDDLE_POINT: (i32, i32, i32) = (114_730, -114_805, -11200);
const KEGOR_FINISH: (i32, i32, i32) = (114_659, -114_796, -11205);
const GLAKIAS_SPAWN: Loc = (114_707, -114_799, -11199, 15956);
const SUPP_JINIA_SPAWN: Loc = (114_751, -114_781, -11205, 0);
const SUPP_KEGOR_SPAWN: Loc = (114_659, -114_796, -11205, 0);
const BATTLE_PORT: (i32, i32, i32) = (114_694, -113_700, -11200);
const CONTROLLER_LOC: Loc = (114_394, -112_383, -11200, 0);
/// The statues round the floor: they let knights out from stage 1.
const LOWER_STATUES: [Loc; 8] = [
    (113_845, -116_091, -11168, 8264),
    (113_381, -115_622, -11168, 8264),
    (113_380, -113_978, -11168, -8224),
    (113_845, -113_518, -11168, -8224),
    (115_591, -113_516, -11168, -24504),
    (116_053, -113_981, -11168, -24504),
    (116_061, -115_611, -11168, 24804),
    (115_597, -116_080, -11168, 24804),
];
/// Those on the gallery, which join in with Glakias.
const UPPER_STATUES: [Loc; 8] = [
    (112_942, -115_480, -10960, 52),
    (112_940, -115_146, -10960, 52),
    (112_945, -114_453, -10960, 52),
    (112_945, -114_123, -10960, 52),
    (116_497, -114_117, -10960, 32724),
    (116_499, -114_454, -10960, 32724),
    (116_501, -115_145, -10960, 32724),
    (116_502, -115_473, -10960, 32724),
];
const KNIGHTS_LOC: [Loc; 3] = [
    (114_502, -115_315, -11205, 15451),
    (114_937, -115_323, -11205, 18106),
    (114_722, -115_185, -11205, 16437),
];

pub const TEMPLATE_EASY: i32 = 139;
pub const TEMPLATE_HARD: i32 = 144;
const DOOR_ID: i32 = 23_140_101;
const EMITTERS: [i32; 7] = [
    23_140_202, 23_140_204, 23_140_206, 23_140_208, 23_140_212, 23_140_214, 23_140_216,
];
/// `ExChangeClientEffectInfo.STATIC_FREYA_DEFAULT` and `…_DESTROYED`.
const HALL_WHOLE: i32 = 1;
const HALL_RUINED: i32 = 2;

/// `Movie` client ids.
const SC_BOSS_FREYA_OPENING: i32 = 15;
const SC_BOSS_FREYA_PHASECH_A: i32 = 16;
const SC_BOSS_FREYA_PHASECH_B: i32 = 17;
const SC_BOSS_KEGOR_INTRUSION: i32 = 18;
const SC_BOSS_FREYA_ENDING_A: i32 = 19;
const SC_BOSS_FREYA_ENDING_B: i32 = 20;
const SC_BOSS_FREYA_DEFEAT: i32 = 22;
const SC_ICE_HEAVYKNIGHT_SPAWN: i32 = 23;

const BEGIN_STAGE_1: i32 = 1_300_150;
const BEGIN_STAGE_2: i32 = 1_300_151;
const BEGIN_STAGE_3: i32 = 1_300_152;
const BEGIN_STAGE_4: i32 = 1_801_089;
const TIME_REMAINING_UNTIL_NEXT_BATTLE: i32 = 1_801_090;
const FREYA_HAS_STARTED_TO_MOVE: i32 = 1_801_097;
const BATTLE_END_LIMIT_TIME: i32 = 1_801_110;
const STRONG_MAGIC_POWER_CAN_BE_FELT_FROM_SOMEWHERE: i32 = 1_801_111;
const ARCHER_GIVE_YOUR_BREATH_FOR_THE_INTRUDER: i32 = 1_801_120;
const MY_KNIGHTS_SHOW_YOUR_LOYALTY: i32 = 1_801_121;
const I_CAN_TAKE_IT_NO_LONGER: i32 = 1_801_122;
const ARCHER_HEED_MY_CALL: i32 = 1_801_123;
const THE_SPACE_FEELS_LIKE_ITS_GRADUALLY_STARTING_TO_SHAKE: i32 = 1_801_124;
const MAGIC_POWER_SO_STRONG_THAT_IT_COULD_MAKE_YOU_LOSE_YOUR_MIND_CAN_BE_FELT_FROM_SOMEWHERE: i32 =
    1_801_189;

/// `ChatType.SHOUT`.
const SHOUT: i32 = 1;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

/// Hard mode's limit on stage 2.
const STAGE_2_LIMIT_MS: u64 = 360_000;

// The world's parameters.
const CONTROLLER: &str = "controller";
const FREYA: &str = "freya";
/// 1 between stages, when nothing new may appear (`canSpawnMobs` false).
const SPAWNS_OFF: &str = "spawnsOff";
/// 1 from Kegor's entrance to Freya's fall.
const SUPPORT: &str = "isSupportActive";
const FALLEN: &str = "fallen";
/// The tick stage 2 runs out on.
const STAGE_2_END: &str = "TIMER_END";
/// The controller's variables.
const FREYA_MOVE: &str = "FREYA_MOVE";
const KNIGHT_COUNT: &str = "KNIGHT_COUNT";
const MANA_BURN_USE: &str = "MANA_BURN_USE";
/// The blizzard Freya still has to cast.
const STORM: &str = "STORM";

const ATTACK_NPCS: &[i32] = &[
    FREYA_THRONE,
    FREYA_STAND_EASY,
    FREYA_STAND_HARD,
    GLAKIAS_EASY,
    GLAKIAS_HARD,
    GLACIER,
    BREATH,
    KNIGHT_EASY,
    KNIGHT_HARD,
];

pub struct IceQueensCastleBattle;

fn controller(ctx: &QuestCtx, world: i32) -> i32 {
    crate::scripts::object_id(ctx.instance_param(world, CONTROLLER))
}

fn freya(ctx: &QuestCtx, world: i32) -> i32 {
    crate::scripts::object_id(ctx.instance_param(world, FREYA))
}

fn is_hard(ctx: &QuestCtx, world: i32) -> bool {
    ctx.instance_template(world) == TEMPLATE_HARD
}

/// `getRandom(min, max) * 1000`.
fn seconds(ctx: &QuestCtx, min: i32, max: i32) -> u64 {
    (min + ctx.roll(max - min + 1)).to_u64() * 1000
}

/// `manageMovie`: `playMovie(getVisibleObjectsInRange(controller, Player,
/// 8000), movie)` — one movie shared by the raid, so half of them pressing Esc
/// ends it for all.
fn manage_movie(ctx: &mut QuestCtx, world: i32, movie: i32) {
    let players = ctx.visible_players(controller(ctx, world), 8000);
    ctx.play_movie_group(&players, movie);
}

fn screen_message(ctx: &mut QuestCtx, world: i32, npc_string_id: i32) {
    ctx.instance_screen_message_npc_string(world, npc_string_id, TOP_CENTER, 6000, false, &[]);
}

/// `npc.getSpawn().setLocation(loc)`: an idle NPC goes there, not to where
/// it appeared.
fn set_home(ctx: &mut QuestCtx, npc: i32, home: (i32, i32, i32)) {
    if let Some(n) = ctx.world.objects.get_component_mut::<Npc>(&npc) {
        n.spawn_loc = home;
    }
}

fn is_casting(ctx: &QuestCtx, npc: i32) -> bool {
    ctx.world.objects.has_component::<Casting>(&npc)
}

fn cast_on_self(ctx: &mut QuestCtx, npc: i32, skill: i32) -> bool {
    ctx.npc_cast(npc, npc, skill, 1)
}

/// A minion turns on a random living, visible player; with none it looks
/// again in ten seconds.
fn attack_random(ctx: &mut QuestCtx, world: i32, mob: i32) {
    let mut players = ctx.instance_players(world);
    players.retain(|p| {
        !ctx.is_oid_dead(*p)
            && !ctx
                .world
                .objects
                .get_component::<AdminFlags>(p)
                .is_some_and(|f| f.hidden)
    });
    if players.is_empty() {
        ctx.add_timer("FIND_TARGET", 10_000, mob, 0);
        return;
    }
    let target = *ctx.pick(&players);
    attack(ctx, mob, target);
}

fn attack(ctx: &mut QuestCtx, mob: i32, target: i32) {
    ctx.npc_add_damage_hate(mob, target, 0.0, 999.0);
    ctx.npc_set_running(mob);
    ai::set_attack_intention(ctx.world, mob);
}

/// Every minion falls, and none follows until the next stage.
fn despawn_minions(ctx: &mut QuestCtx, world: i32) {
    ctx.set_instance_param(world, SPAWNS_OFF, 1);
    for id in MINIONS {
        for mob in ctx.instance_alive_npcs(world, id) {
            ctx.npc_do_die(mob, 0);
        }
    }
}

/// Freya steps down to the middle of the hall, once a stage.
fn rouse_freya(ctx: &mut QuestCtx, world: i32, announce: bool) {
    let control = controller(ctx, world);
    if ctx.npc_var_int_of(control, FREYA_MOVE) != 0 {
        return;
    }
    ctx.set_npc_var_int_of(control, FREYA_MOVE, 1);
    let freya = freya(ctx, world);
    if ctx.npc_is_attacking(freya) {
        return;
    }
    if announce {
        screen_message(ctx, world, FREYA_HAS_STARTED_TO_MOVE);
    }
    ctx.npc_set_running(freya);
    ctx.npc_move_to(freya, MIDDLE_POINT);
}

/// The wave a stage opens with: a knight from each statue, three in the
/// middle, and as many Glaciers as the status.
fn start_spawn(ctx: &mut QuestCtx, world: i32) {
    ctx.set_instance_param(world, SPAWNS_OFF, 0);
    let control = controller(ctx, world);
    for statue in ctx.instance_alive_npcs(world, INVISIBLE_NPC) {
        if statue != control {
            spawn_knight(ctx, world, statue);
        }
    }
    for loc in KNIGHTS_LOC {
        if let Some(knight) = ctx.spawn_in_instance(world, knight_id(ctx, world), loc) {
            ctx.npc_disable_core_ai(knight);
            ctx.npc_set_display_effect(knight, 1);
            let delay = seconds(ctx, 2, 5);
            ctx.add_timer("ICE_RUPTURE", delay, knight, 0);
        }
    }
    for _ in 0..ctx.instance_status(world) {
        spawn_glacier(ctx, world);
    }
}

fn knight_id(ctx: &QuestCtx, world: i32) -> i32 {
    if is_hard(ctx, world) {
        KNIGHT_HARD
    } else {
        KNIGHT_EASY
    }
}

/// A point of the floor, up to 1000 from the middle each way.
fn somewhere(ctx: &QuestCtx) -> (i32, i32, i32) {
    (
        MIDDLE_POINT.0 - 1000 + ctx.roll(2001),
        MIDDLE_POINT.1 - 1000 + ctx.roll(2001),
        MIDDLE_POINT.2,
    )
}

/// A knight frozen in `statue`'s place.
fn spawn_knight(ctx: &mut QuestCtx, world: i32, statue: i32) {
    if ctx.instance_param(world, SPAWNS_OFF) != 0 {
        return;
    }
    let Some(at) = ctx.npc_location(statue) else {
        return;
    };
    let home = somewhere(ctx);
    let Some(knight) = ctx.spawn_in_instance(world, knight_id(ctx, world), at) else {
        return;
    };
    ctx.set_npc_var_int_of(knight, "SPAWNED_NPC", statue);
    ctx.npc_disable_core_ai(knight);
    ctx.npc_set_immobilized(knight, true);
    ctx.npc_set_display_effect(knight, 1);
    set_home(ctx, knight, home);
    let delay = if is_hard(ctx, world) {
        seconds(ctx, 5, 10)
    } else {
        seconds(ctx, 15, 20)
    };
    ctx.add_timer("ICE_RUPTURE", delay, knight, 0);
}

/// The ice round a knight breaks.
fn thaw(ctx: &mut QuestCtx, world: i32, knight: i32) {
    if ctx.npc_core_ai_disabled(knight) {
        ctx.npc_enable_core_ai(knight);
        ctx.npc_set_immobilized(knight, false);
        ctx.npc_set_display_effect(knight, 2);
        attack_random(ctx, world, knight);
    }
}

fn spawn_glacier(ctx: &mut QuestCtx, world: i32) {
    if ctx.instance_param(world, SPAWNS_OFF) != 0 {
        return;
    }
    let (x, y, z) = somewhere(ctx);
    if let Some(glacier) = ctx.spawn_in_instance(world, GLACIER, (x, y, z, 0)) {
        ctx.npc_set_display_effect(glacier, 1);
        ctx.npc_disable_core_ai(glacier);
        ctx.npc_set_immobilized(glacier, true);
        ctx.add_timer("CHANGE_STATE", 1400, glacier, 0);
    }
}

/// Freya casts [`STORM`] as soon as she is free to.
fn storm(ctx: &mut QuestCtx, world: i32) {
    let (control, freya) = (controller(ctx, world), freya(ctx, world));
    let skill = ctx.npc_var_int_of(control, STORM);
    if skill == 0 || ctx.is_oid_dead(freya) || ctx.instance_param(world, SPAWNS_OFF) != 0 {
        return;
    }
    if is_casting(ctx, freya) {
        ctx.add_timer("STORM", 500, control, 0);
        return;
    }
    ai::stop_npc(ctx.world, freya);
    if !cast_on_self(ctx, freya, skill) {
        ctx.add_timer("STORM", 500, control, 0);
        return;
    }
    ctx.set_npc_var_int_of(control, STORM, 0);
    if skill == BLIZZARD_FORCE {
        ctx.add_timer("MANA_BURN", 7000, control, 0);
    }
}

/// `npc` casts on `target`, which must be within the skill's range, both
/// bodies included: `npc_cast` leaves that test to the caller. This is
/// Java's own refusal in `SkillCaster.castSkill` (`getCastRange() > 0 &&
/// !checkIfInRange(castRange, caster, target, false)` returns null): a
/// `doCast` out of range does nothing, it does not walk the NPC closer.
fn cast_within_range(ctx: &mut QuestCtx, npc: i32, target: i32, skill: i32) {
    use crate::game_loop::combat::combatant;
    let range = ctx
        .world
        .data
        .skill_data
        .get(skill, 1)
        .map_or(0, |s| s.cast_range);
    let (Some(a), Some(b)) = (combatant(ctx.world, npc), combatant(ctx.world, target)) else {
        return;
    };
    let reach = f64::from(range) + a.collision_radius + b.collision_radius;
    if range <= 0 || f64::from(a.x - b.x).hypot(f64::from(a.y - b.y)) <= reach {
        ctx.npc_cast(npc, target, skill, 1);
    }
}

/// A fight move of `npc` on its attacker, by `attacker_first` in 10000, or
/// else on its most hated, if living; each within their own reach.
fn cast_on_enemy(
    ctx: &mut QuestCtx,
    npc: i32,
    skill: i32,
    attacker_first: i32,
    attacker_reach: i32,
    hated_reach: i32,
) {
    if ctx.roll(10_000) < attacker_first {
        let attacker = ctx.player;
        if ctx.in_range_of_npc(attacker, attacker_reach, true) {
            cast_within_range(ctx, npc, attacker, skill);
        }
    } else if let Some(hated) = ctx.npc_most_hated(npc)
        && !ctx.is_oid_dead(hated)
        && ctx.in_range_of_npc(hated, hated_reach, true)
    {
        cast_within_range(ctx, npc, hated, skill);
    }
}

/// Freya's answer to a hit.
fn freya_fights(ctx: &mut QuestCtx, elemental_chance: i32, reflects: bool) {
    let (npc, attacker) = (ctx.npc, ctx.player);
    crate::game_loop::npc::bosses::combat::anti_strider(ctx.world, npc, attacker);
    if ctx.roll(10_000) < 3333 {
        cast_on_enemy(ctx, npc, ICE_BALL, 5000, 800, 800);
    } else if ctx.roll(10_000) < elemental_chance {
        cast_on_enemy(ctx, npc, SUMMON_ELEMENTAL, 5000, 800, 800);
    } else if ctx.roll(10_000) < 1500 {
        cast_on_self(ctx, npc, SELF_NOVA);
    } else if reflects
        && ctx.roll(10_000) < 1333
        && !crate::game_loop::skills::abnormal::has_buff(ctx.world, npc, REFLECT_MAGIC)
    {
        cast_on_self(ctx, npc, REFLECT_MAGIC);
    }
}

/// Glakias' answer to a hit, five seconds after he has appeared.
#[expect(
    clippy::same_functions_in_if_condition,
    reason = "every `ctx.roll` is a new roll"
)]
fn glakias_fights(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    if ctx.npc_hp_ratio() < 0.02 {
        ctx.set_npc_var_int("OFF_SHOUT", 1);
        let attacker = ctx.player;
        ctx.npc_cast(npc, attacker, CANCEL, 1);
        return;
    }
    if ctx.npc_var_int("OFF_SHOUT") != 0 || ctx.npc_var_int("DELAY_VAL") != 1 {
        return;
    }
    if ctx.npc_var_int("TIMER_ON") == 0 {
        ctx.set_npc_var_int("TIMER_ON", 1);
        let delay = seconds(ctx, 5, 30);
        ctx.add_timer("LEADER_RANGEBUFF", delay, npc, 0);
        ctx.add_timer("LEADER_RANDOMIZE", 25_000, npc, 0);
        ctx.add_timer("LEADER_DASH", 5000, npc, 0);
        ctx.add_timer("LEADER_DESTROY", 60_000, npc, 0);
    }
    if ctx.roll(10_000) < 2500 {
        cast_on_enemy(ctx, npc, POWER_STRIKE, 2500, i32::MAX, 1000);
    } else if ctx.roll(10_000) < 1500 {
        cast_on_enemy(ctx, npc, POINT_TARGET, 5000, i32::MAX, 1000);
    } else if ctx.roll(10_000) < 1500 {
        cast_on_enemy(ctx, npc, CYLINDER_THROW, 5000, i32::MAX, 1000);
    }
}

/// Below 20%: the hall holds its breath while Kegor breaks in.
fn call_support(ctx: &mut QuestCtx, world: i32) {
    ctx.set_instance_param(world, SUPPORT, 1);
    let freya = freya(ctx, world);
    ctx.npc_set_invul(freya, true);
    ctx.npc_disable_core_ai(freya);
    for player in ctx.instance_players(world) {
        ctx.npc_set_invul(player, true);
        ctx.npc_abort_attack(player);
        // Each on their own clock, so that leaving does not keep it.
        ctx.add_timer("VULNERABLE", 27_000, 0, player);
    }
    manage_movie(ctx, world, SC_BOSS_KEGOR_INTRUSION);
    let control = controller(ctx, world);
    ctx.add_timer("SPAWN_SUPPORT", 27_000, control, 0);
}

fn spawn_support(ctx: &mut QuestCtx, world: i32) {
    let freya = freya(ctx, world);
    ctx.npc_set_invul(freya, false);
    ctx.npc_enable_core_ai(freya);
    screen_message(ctx, world, BEGIN_STAGE_4);
    for (id, loc) in [
        (SUPP_JINIA, SUPP_JINIA_SPAWN),
        (SUPP_KEGOR, SUPP_KEGOR_SPAWN),
    ] {
        if let Some(friend) = ctx.spawn_in_instance(world, id, loc) {
            ctx.npc_set_running(friend);
            ctx.npc_set_invul(friend, true);
            // `friend.reduceCurrentHp(1, freya, null); freya.reduceCurrentHp(1,
            // friend, null)`: a point of damage each way. The friend's is
            // blocked by its invul but leaves Freya's hate on it, so it goes
            // for her on its next think; Freya turns on it.
            ctx.npc_reduce_current_hp(friend, 1.0, freya);
            ctx.npc_reduce_current_hp(freya, 1.0, friend);
        }
    }
    let control = controller(ctx, world);
    ctx.add_timer("GIVE_SUPPORT", 1000, control, 0);
}

/// Freya is dead: her corpse and Kegor wait in the middle for the last blow.
fn freya_falls(ctx: &mut QuestCtx, world: i32) {
    let (control, freya) = (controller(ctx, world), freya(ctx, world));
    ctx.npc_teleport(freya, FREYA_CORPSE);
    ctx.npc_cancel_decay(freya);
    if let Some(jinia) = ctx.instance_npc(world, SUPP_JINIA) {
        ctx.delete_npc_of(jinia);
    }
    if let Some(kegor) = ctx.instance_npc(world, SUPP_KEGOR) {
        ctx.npc_teleport(kegor, KEGOR_FINISH);
    } else {
        let (x, y, z) = KEGOR_FINISH;
        ctx.spawn_in_instance(world, SUPP_KEGOR, (x, y, z, 0));
    }
    manage_movie(ctx, world, SC_BOSS_FREYA_ENDING_A);
    ctx.add_timer("FINISH_WORLD", 300_000, control, 0);
    let delay = ctx.world.cfg.general.instance_finish_time_min;
    ctx.finish_instance(world, delay);
}

/// 10286 goes from cond `from` to the next for everyone `who` lets through.
fn advance_quest(ctx: &mut QuestCtx, players: Vec<i32>, from: i32, memo: Option<i32>) {
    for player in players {
        ctx.with_player_quest(player, q10286::QUEST_NAME, |qs| {
            if qs.has_qs() && qs.is_started() && qs.is_cond(from) {
                if let Some(memo) = memo {
                    qs.set_memo_state(memo);
                }
                qs.set_cond(from + 1, true);
            }
        });
    }
}

impl QuestScript for IceQueensCastleBattle {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "IceQueensCastleBattle"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Freya/IceQueensCastleBattle"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIRRA, SUPP_KEGOR, SUPP_JINIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SIRRA, JINIA, SUPP_KEGOR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SUPP_KEGOR, SUPP_JINIA]
    }
    fn attack_npcs(&self) -> &[i32] {
        ATTACK_NPCS
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KNIGHT_EASY, KNIGHT_HARD, GLACIER]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[
            GLAKIAS_EASY,
            GLAKIAS_HARD,
            FREYA_STAND_EASY,
            FREYA_STAND_HARD,
        ]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[GLACIER, BREATH]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_EASY, TEMPLATE_HARD]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.npc_instance();
        match (event, ctx.npc_id) {
            ("enterEasy", JINIA) => {
                ctx.enter_instance(TEMPLATE_EASY);
            }
            ("enterHardcore", JINIA) => {
                ctx.enter_instance(TEMPLATE_HARD);
            }
            ("openDoor", SIRRA) if world != 0 && ctx.npc_script_value() == 0 => {
                ctx.set_npc_script_value(1);
                ctx.open_close_instance_door(world, DOOR_ID, true);
                let control = ctx.spawn_in_instance(world, INVISIBLE_NPC, CONTROLLER_LOC)?;
                ctx.set_instance_param(world, CONTROLLER, i64::from(control));
                for loc in LOWER_STATUES {
                    ctx.spawn_in_instance(world, INVISIBLE_NPC, loc);
                }
                if !is_hard(ctx, world) {
                    let mut living = ctx.instance_players(world);
                    living.retain(|p| !ctx.is_oid_dead(*p));
                    advance_quest(ctx, living, 5, None);
                }
                ctx.add_timer("STAGE_1_MOVIE", 60_000, control, 0);
            }
            // J, fixed: Java takes the bypass at any time; Sirra offers it
            // only once the fight has begun (`32762-*fight.html`).
            ("portInside", SIRRA) if world != 0 && ctx.instance_status(world) > 0 => {
                ctx.teleport_to(BATTLE_PORT.0, BATTLE_PORT.1, BATTLE_PORT.2);
            }
            ("killFreya", SUPP_KEGOR) if ctx.instance_param(world, FALLEN) == 1 => {
                let players = ctx.instance_players(world);
                advance_quest(ctx, players, 6, Some(10));
                let freya = freya(ctx, world);
                ctx.delete_npc();
                ctx.delete_npc_of(freya);
                manage_movie(ctx, world, SC_BOSS_FREYA_ENDING_B);
                let control = controller(ctx, world);
                ctx.add_timer("FINISH_WORLD", 58_500, control, 0);
            }
            ("18851-01.html", SUPP_KEGOR) => return Some(event.to_string()),
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        (ctx.npc_id == SUPP_KEGOR && ctx.instance_param(world, FALLEN) == 1)
            .then(|| "18851.html".to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "VULNERABLE" {
            let player = ctx.player;
            ctx.npc_set_invul(player, false);
            return;
        }
        let npc = ctx.npc;
        let world = ctx.npc_instance();
        if world == 0 || ctx.is_oid_dead(npc) {
            return;
        }
        let hard = is_hard(ctx, world);
        let (control, freya) = (controller(ctx, world), freya(ctx, world));
        match event {
            "STAGE_1_MOVIE" => {
                ctx.set_instance_status(world, 1);
                ctx.open_close_instance_door(world, DOOR_ID, false);
                manage_movie(ctx, world, SC_BOSS_FREYA_OPENING);
                ctx.add_timer("STAGE_1_START", 53_500, control, 0);
            }
            "STAGE_1_START" => {
                let Some(freya) = ctx.spawn_in_instance(world, FREYA_THRONE, FREYA_SPAWN) else {
                    return;
                };
                set_home(ctx, freya, MIDDLE_POINT);
                ctx.npc_set_undying(freya, true);
                ctx.set_instance_param(world, FREYA, i64::from(freya));
                screen_message(ctx, world, BEGIN_STAGE_1);
                ctx.add_timer("CAST_BLIZZARD", 50_000, control, 0);
                ctx.add_timer("START_SPAWN", 2000, control, 0);
            }
            // Not if she has withdrawn already.
            "START_SPAWN" if freya != 0 => start_spawn(ctx, world),
            "STAGE_1_PAUSE" => {
                if let Some(freya) =
                    ctx.spawn_in_instance(world, FREYA_SPELLING, FREYA_SPELLING_SPAWN)
                {
                    ctx.npc_set_invul(freya, true);
                    ctx.npc_disable_core_ai(freya);
                    ctx.set_instance_param(world, FREYA, i64::from(freya));
                }
                ctx.instance_countdown(world, 60, TIME_REMAINING_UNTIL_NEXT_BATTLE);
                ctx.set_instance_status(world, 2);
                ctx.add_timer("STAGE_2_START", 60_000, control, 0);
            }
            "STAGE_2_START" => {
                start_spawn(ctx, world);
                screen_message(ctx, world, BEGIN_STAGE_2);
                if hard {
                    ctx.add_timer("STAGE_2_FAILED", STAGE_2_LIMIT_MS, control, 0);
                    let limit = (STAGE_2_LIMIT_MS / 1000).to_i32();
                    ctx.instance_countdown(world, limit, BATTLE_END_LIMIT_TIME);
                    let end = ctx.world.tick + data::model::ticks::ms_to_ticks(STAGE_2_LIMIT_MS);
                    ctx.set_instance_param(world, STAGE_2_END, end.to_i64());
                }
            }
            "STAGE_2_GLAKIAS" => {
                for loc in UPPER_STATUES {
                    if let Some(statue) = ctx.spawn_in_instance(world, INVISIBLE_NPC, loc) {
                        ctx.add_timer("SPAWN_KNIGHT", 5000, statue, 0);
                    }
                }
                let id = if hard { GLAKIAS_HARD } else { GLAKIAS_EASY };
                if let Some(glakias) = ctx.spawn_in_instance(world, id, GLAKIAS_SPAWN) {
                    ctx.add_timer("LEADER_DELAY", 5000, glakias, 0);
                }
                if hard {
                    ctx.add_timer("SHOW_GLAKIAS_TIMER", 3000, control, 0);
                }
            }
            // The film hides the countdown; show what is left of it.
            "SHOW_GLAKIAS_TIMER" => {
                let end = ctx.instance_param(world, STAGE_2_END);
                let left = (end - ctx.world.tick.to_i64()).max(0)
                    / data::model::ticks::ms_to_ticks(1000).to_i64();
                ctx.instance_countdown(world, left.to_i32(), BATTLE_END_LIMIT_TIME);
            }
            "STAGE_2_FAILED" => {
                manage_movie(ctx, world, SC_BOSS_FREYA_DEFEAT);
                ctx.add_timer("STAGE_2_FAILED2", 22_000, control, 0);
            }
            "STAGE_2_FAILED2" => ctx.destroy_instance(world),
            "STAGE_3_MOVIE" => {
                ctx.delete_npc_of(freya);
                manage_movie(ctx, world, SC_BOSS_FREYA_PHASECH_B);
                ctx.add_timer("STAGE_3_START", 21_500, control, 0);
            }
            "STAGE_3_START" => {
                ctx.instance_zone_state(world, HALL_RUINED);
                for emitter in EMITTERS {
                    ctx.instance_event_trigger(world, emitter, true);
                }
                let id = if hard {
                    FREYA_STAND_HARD
                } else {
                    FREYA_STAND_EASY
                };
                let Some(freya) = ctx.spawn_in_instance(world, id, FREYA_SPAWN) else {
                    return;
                };
                set_home(ctx, freya, MIDDLE_POINT);
                ctx.set_instance_status(world, 4);
                ctx.set_instance_param(world, FREYA, i64::from(freya));
                ctx.set_npc_var_int_of(control, FREYA_MOVE, 0);
                start_spawn(ctx, world);
                ctx.add_timer("START_MOVE", 10_000, control, 0);
                ctx.add_timer("CAST_BLIZZARD", 50_000, control, 0);
                screen_message(ctx, world, BEGIN_STAGE_3);
                if hard {
                    cast_on_self(ctx, freya, FREYA_ANGER);
                    ctx.add_timer("FREYA_BUFF", 15_000, control, 0);
                }
            }
            "FREYA_BUFF" if !ctx.is_oid_dead(freya) => {
                cast_on_self(ctx, freya, FREYA_BUFF);
                ctx.add_timer("FREYA_BUFF", 15_000, control, 0);
            }
            "START_MOVE" => rouse_freya(ctx, world, false),
            "CAST_BLIZZARD" if !ctx.is_oid_dead(freya) => {
                if !crate::game_loop::combat::damage_message::is_invul(ctx.world, freya) {
                    let burns = ctx.npc_var_int_of(control, MANA_BURN_USE);
                    let hp = crate::game_loop::helpers::hp_fraction(ctx.world, freya);
                    let (skill, warning) = if hard
                        && burns < 4
                        && hp.unwrap_or(1.0) < 0.8 - 0.2 * f64::from(burns)
                    {
                        ctx.set_npc_var_int_of(control, MANA_BURN_USE, burns + 1);
                        (BLIZZARD_FORCE, MAGIC_POWER_SO_STRONG_THAT_IT_COULD_MAKE_YOU_LOSE_YOUR_MIND_CAN_BE_FELT_FROM_SOMEWHERE)
                    } else if hard {
                        (BLIZZARD_HARD, STRONG_MAGIC_POWER_CAN_BE_FELT_FROM_SOMEWHERE)
                    } else {
                        (BLIZZARD_EASY, STRONG_MAGIC_POWER_CAN_BE_FELT_FROM_SOMEWHERE)
                    };
                    ctx.set_npc_var_int_of(control, STORM, skill);
                    storm(ctx, world);
                    screen_message(ctx, world, warning);
                }
                let delay = if hard {
                    seconds(ctx, 35, 40)
                } else {
                    seconds(ctx, 55, 60)
                };
                ctx.add_timer("CAST_BLIZZARD", delay, control, 0);
                for id in MINIONS {
                    for mob in ctx.instance_alive_npcs(world, id) {
                        if !ctx.npc_is_attacking(mob) {
                            attack_random(ctx, world, mob);
                        }
                    }
                }
            }
            "STORM" => storm(ctx, world),
            "MANA_BURN" => {
                for player in ctx.instance_players(world) {
                    crate::game_loop::helpers::spend_mp(ctx.world, player, f64::MAX);
                    crate::game_loop::skills::effects::broadcast_vitals(ctx.world, player);
                }
            }
            "SPAWN_SUPPORT" if !ctx.is_oid_dead(freya) => spawn_support(ctx, world),
            "GIVE_SUPPORT" if ctx.instance_param(world, SUPPORT) == 1 => {
                for (id, skill) in [(SUPP_JINIA, JINIA_SUPPORT), (SUPP_KEGOR, KEGOR_SUPPORT)] {
                    if let Some(friend) = ctx.instance_npc(world, id) {
                        ai::stop_npc(ctx.world, friend);
                        cast_on_self(ctx, friend, skill);
                    }
                }
                ctx.add_timer("GIVE_SUPPORT", 25_000, control, 0);
            }
            "FREYA_FALLS" => freya_falls(ctx, world),
            "FINISH_WORLD" => {
                ctx.instance_zone_state(world, HALL_WHOLE);
                ctx.destroy_instance(world);
            }

            "SPAWN_KNIGHT" => spawn_knight(ctx, world, npc),
            "ICE_RUPTURE" => thaw(ctx, world, npc),
            "FIND_TARGET" => attack_random(ctx, world, npc),
            "CHANGE_STATE" => {
                ctx.npc_set_display_effect(npc, 2);
                ctx.add_timer("CAST_SKILL", 20_000, npc, 0);
            }
            "CAST_SKILL" if ctx.npc_script_value() == 0 => {
                if cast_on_self(ctx, npc, ICE_STONE) {
                    ctx.set_npc_script_value(1);
                }
            }
            "BLIZZARD" if ctx.npc_var_int("SUICIDE_ON") == 0 => {
                let count = ctx.npc_var_int("SUICIDE_COUNT") + 1;
                ctx.set_npc_var_int("SUICIDE_COUNT", count);
                if count == 2 {
                    ctx.add_timer("SUICIDE", 20_000, npc, 0);
                } else {
                    ai::stop_npc(ctx.world, npc);
                    cast_on_self(ctx, npc, BLIZZARD_BREATH);
                    ctx.add_timer("BLIZZARD", 20_000, npc, 0);
                }
            }
            "SUICIDE" => {
                ai::stop_npc(ctx.world, npc);
                cast_on_self(ctx, npc, SUICIDE_BREATH);
            }

            "LEADER_DELAY" if ctx.npc_var_int("DELAY_VAL") == 0 => {
                ctx.set_npc_var_int("DELAY_VAL", 1);
            }
            "LEADER_RANGEBUFF" => {
                if !cast_on_self(ctx, npc, SELF_RANGE_BUFF) {
                    ctx.add_timer("LEADER_RANGEBUFF", 30_000, npc, 0);
                }
            }
            "LEADER_RANDOMIZE" => {
                ai::clear_aggro(ctx.world, npc);
                for player in ctx.visible_players(npc, 1000) {
                    let hate = f64::from(10_000 + ctx.roll(10_001));
                    ctx.npc_add_damage_hate(npc, player, 0.0, hate);
                }
                ctx.add_timer("LEADER_RANDOMIZE", 25_000, npc, 0);
            }
            "LEADER_DASH" => {
                if ctx.roll(2) == 0
                    && let Some(hated) = ctx.npc_most_hated(npc)
                    && !ctx.is_oid_dead(hated)
                    && ctx.in_range_of_npc(hated, 1000, true)
                {
                    cast_within_range(ctx, npc, hated, LEADER_RUSH);
                }
                ctx.add_timer("LEADER_DASH", 10_000, npc, 0);
            }
            "LEADER_DESTROY" if ctx.npc_var_int("OFF_SHOUT") == 0 => {
                screen_message(
                    ctx,
                    world,
                    THE_SPACE_FEELS_LIKE_ITS_GRADUALLY_STARTING_TO_SHAKE,
                );
                let line = *ctx.pick(&[
                    ARCHER_GIVE_YOUR_BREATH_FOR_THE_INTRUDER,
                    MY_KNIGHTS_SHOW_YOUR_LOYALTY,
                    I_CAN_TAKE_IT_NO_LONGER,
                    ARCHER_HEED_MY_CALL,
                ]);
                ctx.npc_say_typed(npc, SHOUT, line);
                let (Some(at), Some(hated)) = (ctx.npc_location(npc), ctx.npc_most_hated(npc))
                else {
                    return;
                };
                if line == ARCHER_HEED_MY_CALL {
                    for _ in 0..3 {
                        if let Some(breath) = ctx.add_spawn(BREATH, at, true, 0, world) {
                            attack(ctx, breath, hated);
                            ctx.add_timer("BLIZZARD", 20_000, breath, 0);
                        }
                    }
                }
            }
            // `SPAWN_GLACIER:<the one it replaces>`.
            _ if event.starts_with("SPAWN_GLACIER") => spawn_glacier(ctx, world),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        let npc = ctx.npc;
        let hp = ctx.npc_hp_ratio();
        if world == 0 || hp <= 0.0 || controller(ctx, world) == 0 {
            return;
        }
        match ctx.npc_id {
            FREYA_THRONE if npc == freya(ctx, world) => {
                if hp >= 0.02 {
                    rouse_freya(ctx, world, true);
                    freya_fights(ctx, 800, false);
                    return;
                }
                let control = controller(ctx, world);
                ctx.set_instance_param(world, FREYA, 0);
                ctx.delete_npc();
                despawn_minions(ctx, world);
                manage_movie(ctx, world, SC_BOSS_FREYA_PHASECH_A);
                ctx.cancel_timer("CAST_BLIZZARD", control, 0);
                ctx.add_timer("STAGE_1_PAUSE", 23_100, control, 0);
            }
            FREYA_STAND_EASY | FREYA_STAND_HARD => {
                rouse_freya(ctx, world, false);
                if hp < 0.2 && ctx.instance_param(world, SUPPORT) == 0 {
                    call_support(ctx, world);
                }
                freya_fights(ctx, 1333, true);
            }
            GLACIER if hp < 0.5 && ctx.npc_script_value() == 0 => {
                if cast_on_self(ctx, npc, ICE_STONE) {
                    ctx.set_npc_script_value(1);
                }
            }
            BREATH if hp < 0.05 && ctx.npc_var_int("SUICIDE_ON") == 0 => {
                ctx.set_npc_var_int("SUICIDE_ON", 1);
                ctx.add_timer("SUICIDE", 1000, npc, 0);
            }
            KNIGHT_EASY | KNIGHT_HARD if ctx.npc_core_ai_disabled(npc) => {
                ctx.cancel_timer("ICE_RUPTURE", npc, 0);
                thaw(ctx, world, npc);
            }
            GLAKIAS_EASY | GLAKIAS_HARD => glakias_fights(ctx),
            _ => {}
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let world = ctx.npc_instance();
        let npc = ctx.npc;
        if world == 0 {
            return;
        }
        match (ctx.npc_id, skill_id) {
            (GLACIER, ICE_STONE) => {
                if ctx.roll(100) < 75
                    && let Some(at) = ctx.npc_location(npc)
                    && let Some(breath) = ctx.spawn_in_instance(world, BREATH, at)
                {
                    attack_random(ctx, world, breath);
                    ctx.add_timer("BLIZZARD", 20_000, breath, 0);
                }
                ctx.npc_set_display_effect(npc, 3);
                ctx.npc_do_die(npc, 0);
            }
            (BREATH, SUICIDE_BREATH) => ctx.npc_do_die(npc, 0),
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        let control = controller(ctx, world);
        if world == 0 || control == 0 {
            return;
        }
        if ctx.npc_id == GLACIER {
            let delay = seconds(ctx, 30, 60);
            let event = format!("SPAWN_GLACIER:{}", ctx.npc);
            ctx.add_timer(&event, delay, control, 0);
            return;
        }
        let status = ctx.instance_status(world);
        if status == 1 {
            rouse_freya(ctx, world, true);
        }
        if status == 2 {
            let count = ctx.npc_var_int_of(control, KNIGHT_COUNT) + 1;
            ctx.set_npc_var_int_of(control, KNIGHT_COUNT, count);
            if count == 10 {
                ctx.set_instance_status(world, 3);
                manage_movie(ctx, world, SC_ICE_HEAVYKNIGHT_SPAWN);
                ctx.add_timer("STAGE_2_GLAKIAS", 7000, control, 0);
            }
        }
        let spawned = ctx.npc_var_int("SPAWNED_NPC");
        if spawned != 0 {
            let delay = if is_hard(ctx, world) {
                seconds(ctx, 30, 60)
            } else {
                seconds(ctx, 50, 60)
            };
            ctx.add_timer("SPAWN_KNIGHT", delay, spawned, 0);
        }
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        let control = controller(ctx, world);
        if world == 0 || control == 0 {
            return;
        }
        despawn_minions(ctx, world);
        if matches!(ctx.npc_id, GLAKIAS_EASY | GLAKIAS_HARD) {
            ctx.instance_countdown(world, 60, TIME_REMAINING_UNTIL_NEXT_BATTLE);
            // Only the limit itself: once the defeat film has started, the
            // world still closes 22 s on, Glakias or not.
            ctx.cancel_timer("STAGE_2_FAILED", control, 0);
            ctx.add_timer("STAGE_3_MOVIE", 60_000, control, 0);
            return;
        }
        ctx.set_instance_param(world, SUPPORT, 0);
        ctx.set_instance_param(world, FALLEN, 1);
        for timer in ["GIVE_SUPPORT", "CAST_BLIZZARD", "FREYA_BUFF", "STORM"] {
            ctx.cancel_timer(timer, control, 0);
        }
        // Once her death has run its course.
        ctx.add_timer("FREYA_FALLS", 100, control, 0);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, _world: i32, first_enter: bool) {
        if !first_enter {
            return;
        }
        let player = ctx.player;
        let whole = network::server_packets::ex_change_client_effect_info(0, 0, HALL_WHOLE);
        crate::game_loop::helpers::send_to_player(ctx.world, player, whole);
        for emitter in EMITTERS {
            let off = network::enter_world::event_trigger(emitter, false);
            crate::game_loop::helpers::send_to_player(ctx.world, player, off);
        }
    }
}
