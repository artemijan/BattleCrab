//! The Sel Mahum Training Grounds — port of
//! `ai/areas/SelMahumTrainingGrounds/SelMahumDrill` and `SelMahumSquad`: the
//! sergeants drill their recruits, and the squads gather at the campfires,
//! where the cooks bring them dinner.
//!
//! F256: a cook set another cauldron on the last one each time they came by.
//! Those who came to eat grew tired instead of full, and went home with the
//! sign of it over their heads.
//!
//! F271: an attacked cook feeds the attacker Salmon Porridge (6330) for as
//! long as the fight lasts, turns invulnerable after a minute and fights back
//! after three. Java asks for the porridge only while the three minutes have
//! *not* begun, which they have from the first blow, so none of it happened.

use crate::game_loop::npc::relocate_npc;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::number::ToNumber;
use data::model::game_time::is_night_at;
use data::model::npc::{Npc, NpcAi, NpcIntention};

const CHIEFS: [i32; 3] = [22775, 22776, 22778];
const SOLDIERS: [i32; 5] = [22780, 22782, 22783, 22784, 22785];
const SQUAD_LEADERS: [i32; 3] = [22786, 22787, 22788];
const COOK: i32 = 18908;
const CAMPFIRE: i32 = 18927;
const CAULDRON: i32 = 18933;

const DRILL_RANGE: i32 = 1500;
const CHIEFS_GESTURES: [i32; 4] = [1, 4, 5, 7];
/// The gesture of each drill, the one of those who get it wrong (none:
/// `-1`), how often it is done again and after how long.
const DRILLS: [(i32, i32, i32, u64); 4] = [
    (4, -1, 2, 2333),
    (1, -1, 2, 4333),
    (6, 5, 4, 1000),
    (7, -1, 2, 1000),
];
const HOW_DARE_YOU_ATTACK_MY_RECRUITS: i32 = 1_801_112;
const THE_DRILLMASTER_IS_DEAD: i32 = 1_801_114;

const ONE_HAND: i32 = 15280;
const SPEAR: i32 = 15281;
const CAMP_RANGE: i32 = 600;
const COOK_RANGE: i32 = 300;
const FIRE_BURNS: i32 = 1;
const FIRE_IS_OUT: i32 = 2;
const EATS: i32 = 1;
const SLEEPS: i32 = 2;
const NO_SIGN: i32 = 3;
const TIRED: (i32, i32) = (6331, 1);
const FULL: (i32, i32) = (6332, 1);
const FOUL_FRUIT: i32 = 9075;
const AWFUL_SOUP: (i32, i32) = (6688, 1);
const COOKS_REWARD: i32 = 15492;
const SALMON_PORRIDGE: (i32, i32) = (6330, 1);
const I_BROUGHT_THE_FOOD: i32 = 1_801_116;
const LOOKS_DELICIOUS: i32 = 1_801_118;
const LETS_GO_EAT: i32 = 1_801_119;

// What an NPC remembers
const DRILL: &str = "drill";
const AGAIN: &str = "again";
const CLUMSY: &str = "clumsy";
const FLEES: &str = "flees";
const AT_FIRE: &str = "at_fire";
const ON_THE_WAY: &str = "on_the_way";
const DINES: &str = "dines";
const TOO_LATE: &str = "too_late";
/// `BUSY_STATE` of the cook: feeding an attacker.
const FEEDS: &str = "feeds";
/// `INVUL_REMOVE_TIMER_STARTED`: the three minutes run.
const FIGHT_ON: &str = "fight_on";
const FEED: &str = "FEED";
const HARDENS: &str = "HARDENS";
const FIGHTS_BACK: &str = "FIGHTS_BACK";

fn spawn_group(ctx: &QuestCtx, npc: i32) -> Option<usize> {
    let npc = ctx.world.objects.get_component::<Npc>(&npc)?;
    Some(npc.spawn_ref.0)
}

/// Those of `ids` in the same spawn as this NPC, within `range`.
fn comrades(ctx: &QuestCtx, ids: &[i32], range: i32) -> Vec<i32> {
    let group = spawn_group(ctx, ctx.npc);
    let mut found = with_id(ctx, ids, range);
    found.retain(|&npc| spawn_group(ctx, npc) == group);
    found
}

/// The living of `ids` within `range`.
fn with_id(ctx: &QuestCtx, ids: &[i32], range: i32) -> Vec<i32> {
    ids.iter()
        .flat_map(|&id| ctx.npcs_near(id, range))
        .collect()
}

fn intention(ctx: &QuestCtx, npc: i32) -> Option<NpcIntention> {
    let ai = ctx.world.objects.get_component::<NpcAi>(&npc)?;
    Some(ai.intention)
}

fn in_place(ctx: &QuestCtx, npc: i32) -> bool {
    match (ctx.npc_location(npc), ctx.npc_spawn_point(npc)) {
        (Some((x, y, ..)), Some((sx, sy, _))) => (x, y) == (sx, sy),
        _ => false,
    }
}

fn at_ease(ctx: &QuestCtx, npc: i32) -> bool {
    ctx.npc_var_int_of(npc, FLEES) == 0
        && intention(ctx, npc) == Some(NpcIntention::Active)
        && in_place(ctx, npc)
}

/// A soldier does the drill, or does it again.
/// On the chief's call (`first`) the soldier takes the drill's index at once,
/// at ease or not (`onEventReceived`); a repeat still pending does the new one.
fn drill(ctx: &mut QuestCtx, npc: i32, which: i32, first: bool) {
    if first {
        ctx.set_npc_var_int_of(npc, DRILL, which);
    }
    if !at_ease(ctx, npc) {
        return;
    }
    let (right, wrong, times, pause) = DRILLS[which.to_usize()];
    let gesture = match ctx.npc_var_int_of(npc, CLUMSY) {
        0 => right,
        _ => wrong,
    };
    if gesture < 0 {
        return;
    }
    if first {
        ctx.set_npc_var_int_of(npc, AGAIN, times);
    }
    ctx.npc_social_action(npc, gesture);
    let left = ctx.npc_var_int_of(npc, AGAIN);
    if left > 0 {
        ctx.set_npc_var_int_of(npc, AGAIN, left - 1);
        ctx.add_timer(DRILL, pause, npc, 0);
    }
}

/// Recruits who have strayed stand in their rows again.
fn line_up(ctx: &mut QuestCtx) {
    for id in SOLDIERS {
        for npc in ctx.world.npcs_with_id(id).to_vec() {
            let idle = intention(ctx, npc) == Some(NpcIntention::Active);
            if !idle || ctx.is_oid_dead(npc) || in_place(ctx, npc) {
                continue;
            }
            let Some((t, g, n)) = ctx
                .world
                .objects
                .get_component::<Npc>(&npc)
                .map(|npc| npc.spawn_ref)
            else {
                continue;
            };
            let spawn = &ctx.world.data.spawn_data.spawns[t];
            let drills = |name: &String| name.starts_with("smtg_drill_group");
            if !spawn.name.as_ref().is_some_and(drills) {
                continue;
            }
            if let Some(at) = spawn.groups[g].npcs[n].loc {
                relocate_npc(ctx.world, npc, at.x, at.y, at.z, at.heading);
            }
        }
    }
}

/// A squad leader takes up arms: the fire is forgotten.
fn to_arms(ctx: &mut QuestCtx, npc: i32) {
    if ctx.npc_var_int_of(npc, AT_FIRE) == 0 {
        return;
    }
    ctx.cancel_timer("COMES_TO", npc, 0);
    leave_fire(ctx, npc);
    ctx.npc_set_display_effect(npc, NO_SIGN);
}

/// `SCE_CAMPFIRE_END`'s arm: free to wander, not dining, spear in hand. The
/// sleep/eat sign stays up until its own five minutes (`COMES_TO`).
fn leave_fire(ctx: &mut QuestCtx, npc: i32) {
    for what in [AT_FIRE, ON_THE_WAY, DINES] {
        ctx.set_npc_var_int_of(npc, what, 0);
    }
    ctx.npc_set_random_walking(npc, true);
    ctx.npc_set_rhand(npc, SPEAR);
}

fn go_to_fire(ctx: &mut QuestCtx, npc: i32) {
    let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let angle = f64::from(ctx.roll(360)).to_radians();
    let away = f64::from(100 + ctx.roll(101));
    let to = (
        x + (angle.cos() * away).to_i32(),
        y + (angle.sin() * away).to_i32(),
        z,
    );
    ctx.npc_stay_put(npc);
    ctx.set_npc_var_int_of(npc, AT_FIRE, 1);
    ctx.set_npc_var_int_of(npc, ON_THE_WAY, 1);
    ctx.npc_set_running(npc);
    ctx.npc_stop_move(npc);
    ctx.npc_move_to(npc, to);
}

/// The squad leaders around this fire who are not fighting.
fn squad(ctx: &QuestCtx) -> Vec<i32> {
    let mut squad = with_id(ctx, &SQUAD_LEADERS, CAMP_RANGE);
    squad.retain(|&npc| !ctx.npc_is_attacking(npc));
    squad
}

const SPAWN_NPCS: &[i32] = &[
    22775, 22776, 22778, 22780, 22782, 22783, 22784, 22785, 22786, 22787, 22788, CAMPFIRE,
];

pub struct SelMahum;

impl QuestScript for SelMahum {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "SelMahum"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/SelMahumTrainingGrounds"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        SPAWN_NPCS
    }

    fn attack_npcs(&self) -> &[i32] {
        &[22780, 22782, 22783, 22784, 22785, 22786, 22787, 22788, COOK]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[22775, 22776, 22778, COOK]
    }

    fn move_finished_npcs(&self) -> &[i32] {
        &SQUAD_LEADERS
    }

    fn node_arrived_npcs(&self) -> &[i32] {
        &[COOK]
    }

    fn spell_finished_npcs(&self) -> &[i32] {
        &[COOK]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[CAULDRON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let (npc, id) = (ctx.npc, ctx.npc_id);
        if CHIEFS.contains(&id) {
            ctx.add_timer(DRILL, 15_000, npc, 0);
        } else if SOLDIERS.contains(&id) {
            if ctx.roll(18) == 0 {
                ctx.set_npc_var_int(CLUMSY, 1);
            }
            if !ctx.has_timer("LINE_UP", 0, 0) {
                ctx.add_repeating_timer("LINE_UP", 120_000, 0, 0);
            }
        } else if id == CAMPFIRE {
            ctx.add_timer("FIRE", 1000, npc, 0);
        } else {
            ctx.npc_set_display_effect(npc, NO_SIGN);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == COOK {
            if ctx.npc_var_int(FEEDS) == 0 {
                let attacker = ctx.player;
                if ctx.npc_var_int(FIGHT_ON) == 0 {
                    ctx.add_timer(FIGHTS_BACK, 180_000, npc, attacker);
                    if ctx.npc_var_int(TOO_LATE) == 0 && !ctx.has_timer(TOO_LATE, npc, 0) {
                        ctx.add_timer(TOO_LATE, 60_000, npc, 0);
                    }
                    ctx.set_npc_var_int(FIGHT_ON, 1);
                }
                ctx.add_timer(FEED, 1000, npc, attacker);
                ctx.add_timer(HARDENS, 60_000, npc, 0);
                ctx.set_npc_var_int(FEEDS, 1);
            }
        } else if SQUAD_LEADERS.contains(&ctx.npc_id) {
            to_arms(ctx, npc);
        } else if ctx.roll(10) == 0 {
            for chief in comrades(ctx, &CHIEFS, 1000) {
                let line = HOW_DARE_YOU_ATTACK_MY_RECRUITS + ctx.roll(2);
                ctx.npc_say_of(chief, line);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == COOK {
            if ctx.npc_var_int(TOO_LATE) == 0 {
                ctx.drop_item_from_npc(COOKS_REWARD, 1);
            }
            return;
        }
        for soldier in comrades(ctx, &SOLDIERS, DRILL_RANGE) {
            let Some((x, y, z, _)) = ctx.npc_location(soldier) else {
                continue;
            };
            if ctx.roll(4) == 0 {
                let line = THE_DRILLMASTER_IS_DEAD + ctx.roll(2);
                ctx.npc_say_of(soldier, line);
            }
            ctx.npc_clear_aggro(soldier);
            ctx.npc_disable_core_ai(soldier);
            ctx.set_npc_var_int_of(soldier, FLEES, 1);
            ctx.npc_set_running(soldier);
            let to = (x + ctx.roll(1601) - 800, y + ctx.roll(1601) - 800, z);
            ctx.npc_move_to(soldier, to);
            ctx.add_timer("CALMS_DOWN", 5000, soldier, 0);
        }
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        if ctx.npc_var_int(ON_THE_WAY) == 1 {
            ctx.set_npc_var_int(ON_THE_WAY, 0);
            ctx.npc_set_rhand(ctx.npc, ONE_HAND);
            ctx.add_timer("SITS_DOWN", 3000, ctx.npc, 0);
        }
    }

    /// The cook has come by a fire.
    fn on_node_arrived(&self, ctx: &mut QuestCtx) {
        for fire in ctx.npcs_near(CAMPFIRE, COOK_RANGE) {
            let Some((x, y, z, _)) = ctx.npc_location(fire) else {
                continue;
            };
            ctx.npc_set_display_effect(fire, FIRE_BURNS);
            let set = ctx.npcs_near(CAULDRON, CAMP_RANGE);
            if !set.iter().any(|&c| ctx.npc_summoner(c) == fire)
                && let Some(cauldron) = ctx.add_spawn(CAULDRON, (x, y, z + 100, 0), false, 0, 0)
            {
                ctx.set_npc_summoner(cauldron, fire);
            }
            ctx.add_timer("DINNER", 2000, fire, 0);
            let line = I_BROUGHT_THE_FOOD + ctx.roll(2);
            ctx.npc_say(line);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        if skill_id == FOUL_FRUIT && targets.contains(&ctx.npc) {
            ctx.npc_do_cast(ctx.npc, ctx.npc, AWFUL_SOUP);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if event == "LINE_UP" {
            return line_up(ctx);
        }
        if ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            DRILL if SOLDIERS.contains(&ctx.npc_id) => {
                let which = ctx.npc_var_int(DRILL);
                drill(ctx, npc, which, false);
            }
            DRILL => {
                let which = ctx.roll(6);
                if at_ease(ctx, npc)
                    && let Some(&gesture) = CHIEFS_GESTURES.get(which.to_usize())
                {
                    ctx.npc_social_action(npc, gesture);
                    for soldier in comrades(ctx, &SOLDIERS, DRILL_RANGE) {
                        drill(ctx, soldier, which, true);
                    }
                }
                ctx.add_timer(DRILL, 15_000, npc, 0);
            }
            "CALMS_DOWN" => {
                ctx.set_npc_var_int(FLEES, 0);
                ctx.npc_enable_core_ai(npc);
            }
            "FIRE" => {
                let next = 30_000 + ctx.roll(5000).to_u64();
                ctx.add_timer("FIRE", next, npc, 0);
                let night = is_night_at(ctx.world.now_millis());
                if ctx.roll(if night { 2 } else { 4 }) == 0 {
                    ctx.npc_set_display_effect(npc, FIRE_BURNS);
                    for leader in squad(ctx) {
                        if ctx.npc_var_int_of(leader, AT_FIRE) == 0 {
                            go_to_fire(ctx, leader);
                        }
                    }
                    return;
                }
                ctx.npc_set_display_effect(npc, FIRE_IS_OUT);
                for cauldron in ctx.npcs_near(CAULDRON, CAMP_RANGE) {
                    if ctx.npc_summoner(cauldron) == npc {
                        ctx.delete_npc_of(cauldron);
                    }
                }
                // `SCE_CAMPFIRE_END`, heard by every leader within 600 who is
                // not fighting, at the fire or not.
                for leader in squad(ctx) {
                    leave_fire(ctx, leader);
                    ctx.add_timer("GOES_HOME", 3000, leader, 0);
                }
            }
            "DINNER" => {
                for leader in squad(ctx) {
                    if ctx.npc_var_int_of(leader, DINES) == 0 {
                        let line = match ctx.roll(3) {
                            0 => LOOKS_DELICIOUS,
                            _ => LETS_GO_EAT,
                        };
                        ctx.npc_say_of(leader, line);
                        ctx.npc_set_rhand(leader, SPEAR);
                        go_to_fire(ctx, leader);
                        ctx.set_npc_var_int_of(leader, DINES, 1);
                    }
                }
            }
            "SITS_DOWN" if ctx.npc_var_int(AT_FIRE) == 1 => {
                let (spell, sign) = match ctx.npc_var_int(DINES) {
                    0 => (TIRED, SLEEPS),
                    _ => (FULL, EATS),
                };
                ctx.npc_set_walking(npc);
                if !ctx.is_affected_by_skill(npc, spell.0) {
                    ctx.npc_do_cast(npc, npc, spell);
                }
                ctx.npc_set_display_effect(npc, sign);
                ctx.add_timer("COMES_TO", 300_000, npc, 0);
            }
            "COMES_TO" => {
                ctx.npc_set_running(npc);
                ctx.npc_set_display_effect(npc, NO_SIGN);
            }
            // `return_from_fire`: `npc.asMonster().returnHome()` — the aggro
            // list cleared and MOVE_TO the spawn.
            "GOES_HOME" if !ctx.npc_is_attacking(npc) && !ctx.is_oid_dead(npc) => {
                ctx.npc_return_home(npc);
            }
            // The call of a comrade under attack (`npc::ai::faction`).
            TO_ARMS => to_arms(ctx, npc),
            TOO_LATE => ctx.set_npc_var_int(TOO_LATE, 1),
            FEED => feed(ctx, npc),
            HARDENS => ctx.npc_set_invul(npc, true),
            FIGHTS_BACK => {
                ctx.npc_set_invul(npc, false);
                ctx.set_npc_var_int(FIGHT_ON, 0);
                let player = ctx.player;
                if player != 0 && !ctx.is_oid_dead(player) && near_enough(ctx, npc, player) {
                    ctx.npc_attack_player_desire(npc, player);
                }
            }
            _ => {}
        }
    }

    /// The porridge has been served: the next helping.
    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id == SALMON_PORRIDGE.0 {
            feed(ctx, ctx.npc);
        }
    }
}

/// `healPlayer`: while the fight lasts, porridge for the attacker; after it,
/// the cook goes back to their rounds.
fn feed(ctx: &mut QuestCtx, npc: i32) {
    let player = ctx.player;
    let fighting = ctx.npc_is_attacking(npc)
        || ctx
            .world
            .objects
            .has_component::<data::model::components::combat::Casting>(&npc);
    if player != 0 && !ctx.is_oid_dead(player) && ctx.npc_var_int(FIGHT_ON) == 1 && fighting {
        ctx.npc_do_cast(npc, player, SALMON_PORRIDGE);
    } else {
        ctx.cancel_timer(HARDENS, npc, 0);
        ctx.set_npc_var_int(FEEDS, 0);
        ctx.set_npc_var_int(FIGHT_ON, 0);
        ctx.npc_set_walking(npc);
    }
}

/// `isInSurroundingRegion`: the two stand in neighbouring regions.
fn near_enough(ctx: &QuestCtx, a: i32, b: i32) -> bool {
    use crate::game_loop::space::position::region_cell_of;
    matches!(
        (region_cell_of(ctx.world, a), region_cell_of(ctx.world, b)),
        (Some(x), Some(y)) if (x.0 - y.0).abs() <= 1 && (x.1 - y.1).abs() <= 1
    )
}

const TO_ARMS: &str = "TO_ARMS";

/// `onFactionCall`: a squad leader is called to help.
pub(crate) fn on_faction_call(world: &mut crate::game_loop::world::World, npc_id: i32, npc: i32) {
    if SQUAD_LEADERS.contains(&npc_id) {
        crate::game_loop::quests::timers::add(world, "SelMahum", TO_ARMS, 0, npc, 0, false);
    }
}
