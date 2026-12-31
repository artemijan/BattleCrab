//! Kimerian's hideout (instance 161) — port of
//! `dist/game/data/scripts/ai/bosses/Kimerian/KimerianCommon.java`.
//!
//! One player goes in with Naomi Kasheron and two Fairy Rebels; the Fairy's
//! Leaf Flute calls four more, or eight for a healer. On the way Kimerian's
//! images mock the player or lead into an ambush. At half his HP he goes out
//! of reach behind five ghosts, until they fall or a minute has passed; in the
//! end he runs, and Noeti Mimilead sees the player out.
//!
//! F218: the ghosts' deaths ended nothing, the third trap watched the wrong
//! NPC, and Noeti's last page and its button did not work.

use crate::game_loop::npc::npc_template;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use commons::number::ToNumber;
use data::model::movement::calculate_heading;

const NAME: &str = "KimerianCommon";
const TEMPLATE: i32 = 161;

const KIMERIAN: i32 = 25745;
const GHOST: i32 = 25746;
const KIMERIAN_FLEEING: i32 = 25747;
const NAOMI_KASHERON: i32 = 32896;
const NOETI_ENTRANCE: i32 = 33098;
const NOETI_LEAVE: i32 = 33131;
const NAOMI_HELPER: i32 = 32914;
const FAIRY_REBEL: i32 = 32913;
/// What watches the spots where an image appears. The third trap's is an NPC
/// of its own in the template, and Java did not listen to it.
const WATCHERS: [i32; 2] = [33137, 33396];
const FAIRY_WARRIOR: i32 = 25735;
const SATYR_WITCH: i32 = 25740;
const FAIRY_ROGUE: i32 = 25736;

const INVINCIBILITY: (i32, i32) = (14190, 1);
const GLIMMER: i32 = 17374;
const FLUTE: i32 = 17378;

/// What each trap has in wait, 80 east, 80 north and 50 to both.
const TRAPS: [[i32; 3]; 3] = [
    [FAIRY_WARRIOR, FAIRY_WARRIOR, SATYR_WITCH],
    [SATYR_WITCH, SATYR_WITCH, FAIRY_ROGUE],
    [FAIRY_WARRIOR, SATYR_WITCH, FAIRY_ROGUE],
];

// NPC variables
/// Once it has done what it does once.
const DONE: &str = "done";
/// Kimerian's illusion: 1 while it holds, 2 once it is over.
const ILLUSION: &str = "illusion";
// Instance parameter
const GHOSTS_KILLED: &str = "GHOST_KILLED_COUNT";
const GHOSTS: i64 = 5;

// Timers
const HELP: &str = "HELPER_TIME_ACTION";
const ILLUSION_START: &str = "KIMERIAN_INVUL_START";
const ILLUSION_END: &str = "KIMERIAN_INVUL_END";
const IMAGE_SAYS: &str = "KIMERIAN_HOLLOW_SAY_2";
const FLEEING_RISES: &str = "KIMERIAN_VISIBLE";
const FLEEING_SWEARS: &str = "KIMERIAN_CHAT_1";
const FLEEING_RUNS: &str = "KIMERIAN_RUN";
const NOETI_COMES: &str = "KIMERIAN_SPAWN_DEFKA";
const NOETI_SAYS: &str = "NOETI_SAY2";

// NpcStringIds
/// "They are rookie rebellions." and the three after it.
const FIRST_TAUNT: i32 = 2_010_091;
const PHANTOM_IMAGE: i32 = 2_010_097;
const HOW_DARE_YOU_CHALLENGE_ME: i32 = 1_010_581;
const I_WILL_COME_BACK_ALIVE: i32 = 10_307_002;
const HA_HA_HA_HA: i32 = 2_010_067;
const UNFORTUNATELY_THEY_RAN_AWAY: i32 = 2_010_070;
const YOU_THINK_YOU_CAN_FIND_ME: i32 = 2_010_064;
const THEN_TRY: i32 = 2_010_065;
const YOU_RE_STILL_TRYING: i32 = 2_010_066;

const CREATURE_SEE_NPCS: &[i32] = &[
    FAIRY_REBEL,
    NAOMI_HELPER,
    WATCHERS[0],
    WATCHERS[1],
    KIMERIAN,
];

pub struct KimerianCommon;

/// A place about the player to walk to.
fn beside(ctx: &QuestCtx, (x, y, z): (i32, i32, i32)) -> (i32, i32, i32) {
    (x + ctx.roll(201) - 100, y + ctx.roll(201) - 100, z + 50)
}

/// A helper keeps within 250 of the player, and goes for what the player
/// fights.
fn help(ctx: &mut QuestCtx, world: i32) {
    let npc = ctx.npc;
    let (Some(player), Some((x, y, _))) =
        (ctx.instance_first_player(world), pos_of(ctx.world, npc))
    else {
        return;
    };
    let Some(to) = pos_of(ctx.world, player) else {
        return;
    };
    let distance = f64::from(x - to.0).hypot(f64::from(y - to.1));
    if distance > 1000.0 {
        let to = beside(ctx, to);
        ctx.npc_teleport(npc, to);
    } else if distance > 250.0 && !ctx.npc_is_attacking(npc) {
        let to = beside(ctx, to);
        ctx.npc_set_running(npc);
        ctx.npc_move_to(npc, to);
    } else if ctx.npc_prey(npc).is_none()
        && crate::game_loop::client::user_commands::in_combat(ctx.world, player)
        && let Some(prey) = ctx.npc_target(player)
        && npc_template(ctx.world, prey).is_some_and(data::npc_data::NpcTemplate::is_monster)
        && !ctx.is_oid_dead(prey)
    {
        ctx.npc_attack_desire(npc, prey);
    }
}

/// An image of Kimerian or his ghost, facing the player: it talks for six
/// seconds and is gone.
fn show_image(ctx: &mut QuestCtx, world: i32, image: i32, line: i32) {
    let (Some((x, y, z, _)), Some((px, py, _))) =
        (ctx.npc_location(ctx.npc), pos_of(ctx.world, ctx.player))
    else {
        return;
    };
    let heading = calculate_heading(f64::from(px - x), f64::from(py - y));
    if let Some(image) = ctx.add_spawn(image, (x, y, z, heading), false, 6000, world) {
        ctx.npc_set_targetable(image, false);
        ctx.npc_say_of(image, line);
        ctx.add_timer(IMAGE_SAYS, 3000, image, 0);
    }
}

/// Kimerian can be fought again. `kimerian` goes for `player`.
fn end_illusion(ctx: &mut QuestCtx, kimerian: i32, player: i32) {
    if ctx.npc_var_int_of(kimerian, ILLUSION) != 1 {
        return;
    }
    ctx.set_npc_var_int_of(kimerian, ILLUSION, 2);
    ctx.stop_skill_effects(kimerian, INVINCIBILITY.0);
    ctx.npc_enable_core_ai(kimerian);
    ctx.npc_set_targetable(kimerian, true);
    if player != 0 {
        ctx.npc_attack_player_desire(kimerian, player);
    }
}

impl QuestScript for KimerianCommon {
    fn id(&self) -> i32 {
        // A boss script, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Kimerian"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NAOMI_KASHERON, NOETI_ENTRANCE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[NOETI_ENTRANCE, NOETI_LEAVE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[FAIRY_REBEL, NAOMI_HELPER]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[KIMERIAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[GHOST, KIMERIAN]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        CREATURE_SEE_NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.player_instance();
        match event {
            "enterInstance" if ctx.npc_id == NAOMI_KASHERON => {
                ctx.enter_instance(TEMPLATE);
            }
            "giveFlute" if ctx.npc_id == NOETI_ENTRANCE && world != 0 => {
                if ctx.npc_var_int(DONE) != 0 {
                    return Some("33098-03.html".to_string());
                }
                if !ctx.take_items(FLUTE, 1) {
                    return Some("33098-02.html".to_string());
                }
                ctx.set_npc_var_int(DONE, 1);
                let (x, y, z) = pos_of(ctx.world, ctx.player)?;
                let healer = ctx.is_in_category("SIXTH_EOLH_GROUP");
                for off in if healer { &[60, 120][..] } else { &[60] } {
                    for (dx, dy) in [(*off, 0), (-off, 0), (0, *off), (0, -off)] {
                        ctx.add_spawn(FAIRY_REBEL, (x + dx, y + dy, z, 0), false, 0, world);
                    }
                }
            }
            "zdrhamCus" if ctx.npc_id == NOETI_LEAVE && world != 0 => ctx.destroy_instance(world),
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == NOETI_LEAVE {
            // The button lacks the word that sends it to a script.
            let page = ctx.get_htm("33131-01.html");
            return Some(page.replace("-h KimerianCommon", "-h Script KimerianCommon"));
        }
        let world = ctx.npc_instance();
        if ctx.instance_param(world, "GLIMMER") == 0 {
            ctx.set_instance_param(world, "GLIMMER", 1);
            ctx.give_items(GLIMMER, 10);
        }
        Some("33098-01.html".to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_set_running(ctx.npc);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let (world, npc, player) = (ctx.npc_instance(), ctx.npc, ctx.player);
        if player == 0 || ctx.instance_template(world) != TEMPLATE || ctx.npc_var_int(DONE) != 0 {
            return;
        }
        ctx.set_npc_var_int(DONE, 1);
        match ctx.npc_id {
            FAIRY_REBEL | NAOMI_HELPER => ctx.add_repeating_timer(HELP, 2000, npc, 0),
            KIMERIAN => {
                let line = FIRST_TAUNT + ctx.roll(4);
                ctx.npc_say(line);
                ctx.npc_attack_player_desire(npc, player);
            }
            _ if ctx.npc_param_int(npc, "hollow", -1) == 1 => {
                show_image(ctx, world, KIMERIAN, YOU_THINK_YOU_CAN_FIND_ME);
            }
            _ => {
                let trap = ctx.npc_param_int(npc, "trap", -1);
                let (Some(ambush), Some((x, y, z, _))) = (
                    usize::try_from(trap - 1).ok().and_then(|i| TRAPS.get(i)),
                    ctx.npc_location(npc),
                ) else {
                    return;
                };
                show_image(ctx, world, GHOST, YOU_RE_STILL_TRYING);
                for (&monster, (dx, dy)) in ambush.iter().zip([(80, 0), (0, 80), (50, 50)]) {
                    ctx.add_spawn(monster, (x + dx, y + dy, z, 0), false, 0, world);
                }
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (world, npc, player) = (ctx.npc_instance(), ctx.npc, ctx.player);
        if ctx.instance_template(world) != TEMPLATE
            || ctx.npc_var_int(ILLUSION) != 0
            || ctx.is_oid_dead(npc)
            || ctx.hp_fraction_of(npc) > 0.5
        {
            return;
        }
        let (Some((x, y, z, _)), Some((px, py, _))) =
            (ctx.npc_location(npc), pos_of(ctx.world, player))
        else {
            return;
        };
        ctx.set_npc_var_int(ILLUSION, 1);
        ctx.npc_set_targetable(npc, false);
        ctx.npc_say(PHANTOM_IMAGE);
        let heading = calculate_heading(f64::from(px - x), f64::from(py - y));
        for _ in 0..GHOSTS {
            if let Some(ghost) = ctx.add_spawn(GHOST, (x, y, z, heading), false, 0, world) {
                ctx.npc_attack_player_desire(ghost, player);
            }
        }
        ctx.npc_disable_core_ai(npc);
        ctx.npc_abort_attack(npc);
        crate::game_loop::skills::cast::abort_cast(ctx.world, npc);
        crate::game_loop::npc::ai::clear_aggro(ctx.world, npc);
        ctx.add_timer(ILLUSION_START, 6000, npc, 0);
        ctx.add_timer(ILLUSION_END, 60_000, npc, player);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (world, npc, player) = (ctx.npc_instance(), ctx.npc, ctx.player);
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if ctx.npc_id == GHOST {
            // His escort are ghosts too: they count only while it holds.
            let Some(kimerian) = ctx
                .instance_alive_npcs(world, KIMERIAN)
                .into_iter()
                .find(|&k| ctx.npc_var_int_of(k, ILLUSION) == 1)
            else {
                return;
            };
            let killed = ctx.instance_param(world, GHOSTS_KILLED) + 1;
            ctx.set_instance_param(world, GHOSTS_KILLED, killed);
            if killed >= GHOSTS {
                end_illusion(ctx, kimerian, player);
            }
            return;
        }
        ctx.finish_instance(world, 5);
        ctx.play_sound("RM01_S");
        ctx.add_timer(FLEEING_RISES, 4000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (world, npc) = (ctx.npc_instance(), ctx.npc);
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        match event {
            HELP if !ctx.is_oid_dead(npc) => help(ctx, world),
            // Not if the ghosts fell before it.
            ILLUSION_START if ctx.npc_var_int(ILLUSION) == 1 => {
                ctx.npc_do_cast(npc, npc, INVINCIBILITY);
                ctx.npc_say(HOW_DARE_YOU_CHALLENGE_ME);
            }
            ILLUSION_END => end_illusion(ctx, npc, ctx.player),
            IMAGE_SAYS if ctx.npc_id == KIMERIAN => ctx.npc_say(THEN_TRY),
            IMAGE_SAYS => ctx.npc_say(HA_HA_HA_HA),
            // Java has him there unseen from the start.
            FLEEING_RISES => {
                let Some((x, y, z, _)) = ctx.npc_location(npc) else {
                    return;
                };
                if let Some(kimerian) =
                    ctx.add_spawn(KIMERIAN_FLEEING, (x, y, z, 0), false, 0, world)
                {
                    ctx.add_timer(FLEEING_SWEARS, 1000, kimerian, 0);
                    ctx.add_timer(FLEEING_RUNS, 2000, kimerian, 0);
                    ctx.add_timer(NOETI_COMES, 3000, kimerian, 0);
                }
            }
            FLEEING_SWEARS => ctx.npc_say(I_WILL_COME_BACK_ALIVE),
            FLEEING_RUNS => {
                let Some((x, y, z, _)) = ctx.npc_location(npc) else {
                    return;
                };
                let (sin, cos) = f64::from(ctx.roll(360)).to_radians().sin_cos();
                let to = (x + (500.0 * cos).to_i32(), y + (500.0 * sin).to_i32(), z);
                for (key, value) in [("x", x), ("y", y), ("z", z)] {
                    ctx.set_npc_var_int(key, value);
                }
                ctx.npc_set_running(npc);
                ctx.npc_move_to(npc, to);
                ctx.npc_say(HA_HA_HA_HA);
            }
            NOETI_COMES => {
                let [x, y, z] = ["x", "y", "z"].map(|key| ctx.npc_var_int(key));
                ctx.delete_npc();
                if let Some(noeti) = ctx.add_spawn(NOETI_LEAVE, (x, y, z, 0), false, 0, world) {
                    ctx.add_timer(NOETI_SAYS, 3000, noeti, 0);
                }
            }
            NOETI_SAYS => ctx.npc_say(UNFORTUNATELY_THEY_RAN_AWAY),
            _ => {}
        }
    }
}
