//! The Prison of Darkness (instance 159), where Spezion sleeps — port of
//! `dist/game/data/scripts/instances/PrisonOfDarkness/PrisonOfDarkness.java`.
//!
//! The portal scatters a party of seven over the Garden of Genesis. Everyone
//! leaves a record at the escape device, which keeps moving until they have,
//! and the party goes on together: past three time bombs, each of which opens
//! one door, closes the last and calls guards, and past Spezion's Pawn, to
//! the Lattice and the lair. There Josephina wakes Spezion.
//!
//! F219: the instance did not end with Spezion's death; Josephina's page that
//! lets the player out never showed, and its button left them in the
//! instance; a bomb could be set off again and again; a bomb of the second
//! floor was also placed under the first; and whoever left the garden without
//! a record kept all the others in it.

use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::distance::within_3d;
use crate::game_loop::space::instances;
use commons::unsigned::ToUnsigned;

const NAME: &str = "PrisonOfDarkness";
const TEMPLATE: i32 = 159;

const SPEZION: i32 = 25779;
const HEADSTONE: i32 = 32945;
const ESCAPE_DEVICE: i32 = 32947;
const PORTAL: i32 = 32944;
/// Each with the door it closes, the one it opens and the guards it calls.
const TIME_BOMBS: [(i32, Option<i32>, i32, &str); 3] = [
    (32951, None, 26_190_001, "timebomb_1_guards"),
    (32952, Some(26_190_001), 26_190_006, "timebomb_2_guards"),
    (32953, Some(26_190_006), DOOR_3, "timebomb_3_guards"),
];
const DOOR_3: i32 = 26_190_005;
const DOOR_4: i32 = 26_190_004;
const PAWN: i32 = 22985;
const LATTICE: i32 = 32955;
const JOSEPHINA: i32 = 32956;
const LIZARDS: [i32; 3] = [19018, 19019, 19020];

const GIANT_CANNONBALL: i32 = 17611;
/// The lizards' spell.
const TELEPORT: i32 = 14139;
const MOVIE_SPEZION_WAKES: i32 = 53;

type Spot = (i32, i32, i32);

const ORBIS: Spot = (213_242, 53235, -8213);
const LAIR: Spot = (184_972, 144_176, -11755);
const SPEZION_SPOT: (i32, i32, i32, i32) = (184_901, 143_307, -11761, 0);
const DEVICE_SPOTS: [Spot; 8] = [
    (212_276, 115_403, -816),
    (213_494, 116_823, -831),
    (219_057, 112_289, -1233),
    (218_010, 109_434, -1223),
    (217_812, 119_060, -1690),
    (219_287, 118_906, -1671),
    (210_842, 120_480, -1239),
    (207_996, 117_838, -1239),
];
const ARRIVAL_SPOTS: [Spot; 11] = [
    (212_423, 115_695, -825),
    (212_445, 114_285, -829),
    (213_656, 113_256, -825),
    (217_769, 110_626, -1268),
    (218_588, 110_497, -1237),
    (218_591, 111_554, -1235),
    (218_186, 120_196, -1666),
    (217_028, 118_864, -1670),
    (209_554, 118_818, -1274),
    (210_374, 118_688, -1243),
    (209_795, 117_626, -1229),
];
const LIZARD_SPOTS: [Spot; 8] = [
    (213_003, 114_101, -814),
    (214_256, 113_238, -833),
    (217_713, 112_080, -1233),
    (218_794, 109_451, -1221),
    (218_232, 118_350, -1675),
    (218_236, 117_922, -1662),
    (209_498, 120_271, -1239),
    (208_832, 117_624, -1237),
];

/// How far the party is, which is where the portal leads.
const STAGE: &str = "PORTAL_STATE";
const STAGE_ORBIS: i64 = 1;
const STAGE_LAIR: i64 = 2;

const CHANGE_POSITION: &str = "CHANGE_POSITION";
const START_BOSS: &str = "START_BOSS";
const MINUTES: &str = "minutes";

const TOP_CENTER: i32 = 2;
// NpcStringIds
const YOU_NEED_TO_FIND_ESCAPE_DEVICE: i32 = 1_811_149;
const ESCAPE_DEVICE_IS_MOVED: i32 = 1_811_150;
const A_DOOR_OPENS_SOMEWHERE: i32 = 1_811_151;
const DOOR_OPEN_STAY_WITH_THE_BOMB: i32 = 1_811_152;
const ONLY_CHANGES_IN_THE_LIGHT: i32 = 1_811_153;
const THE_DOOR_IS_OPEN: i32 = 1_811_154;

pub struct PrisonOfDarkness;

fn any_of(ctx: &QuestCtx, spots: &[Spot]) -> Spot {
    *ctx.pick(spots)
}

fn send(ctx: &mut QuestCtx, player: i32, (x, y, z): Spot) {
    teleport_player(ctx.world, player, x, y, z);
}

fn announce(ctx: &mut QuestCtx, world: i32, line: i32) {
    ctx.instance_screen_message_npc_string(world, line, TOP_CENTER, 4000, false, &[]);
}

fn record_key(player: i32) -> String {
    format!("record_{player}")
}

/// Everyone inside has left a record at the device.
fn all_recorded(ctx: &QuestCtx, world: i32) -> bool {
    ctx.instance_players(world)
        .into_iter()
        .all(|p| ctx.npc_var_int(&record_key(p)) != 0)
}

/// The player, and who of the party is inside.
fn party_inside(ctx: &QuestCtx, world: i32) -> Vec<i32> {
    let party = ctx.party_members();
    ctx.instance_players(world)
        .into_iter()
        .filter(|p| *p == ctx.player || party.contains(p))
        .collect()
}

impl QuestScript for PrisonOfDarkness {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn html_dir(&self) -> &'static str {
        "instances/PrisonOfDarkness"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[HEADSTONE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[
            HEADSTONE,
            ESCAPE_DEVICE,
            TIME_BOMBS[0].0,
            LATTICE,
            JOSEPHINA,
        ]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JOSEPHINA]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[ESCAPE_DEVICE]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &LIZARDS
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[PORTAL]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[PAWN]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[SPEZION]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.npc_script_value() == 0 {
            "32956-01.html"
        } else {
            "32956-02.html"
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" {
            if ctx.npc_id == HEADSTONE {
                ctx.enter_instance(TEMPLATE);
            }
            return None;
        }
        let (world, npc) = (ctx.npc_instance(), ctx.npc);
        if ctx.instance_template(world) != TEMPLATE || ctx.player_instance() != world {
            return None;
        }
        match (ctx.npc_id, event) {
            (ESCAPE_DEVICE, "leaveRecord") => {
                let key = record_key(ctx.player);
                ctx.set_npc_var_int(&key, 1);
                return Some("32947-01.html".to_string());
            }
            (ESCAPE_DEVICE, "escapeGog") => {
                let page = if all_recorded(ctx, world) {
                    "32947-02.html"
                } else {
                    "32947-03.html"
                };
                return Some(page.to_string());
            }
            (ESCAPE_DEVICE, "acceptTeleport") if all_recorded(ctx, world) => {
                let range = f64::from(ctx.world.cfg.character.alt_party_range);
                for member in party_inside(ctx, world) {
                    if within_3d(ctx.world, member, npc, range) {
                        send(ctx, member, ORBIS);
                    }
                }
                if ctx.instance_param(world, STAGE) < STAGE_ORBIS {
                    ctx.set_instance_param(world, STAGE, STAGE_ORBIS);
                    announce(ctx, world, A_DOOR_OPENS_SOMEWHERE);
                }
            }
            (bomb, "activateBomb") if ctx.npc_script_value() == 0 => {
                let (_, closed, opened, guards) =
                    TIME_BOMBS.into_iter().find(|&(id, ..)| id == bomb)?;
                ctx.set_npc_script_value(1);
                if let Some(door) = closed {
                    ctx.open_close_instance_door(world, door, false);
                }
                ctx.open_close_instance_door(world, opened, true);
                ctx.spawn_instance_group(world, guards);
                announce(ctx, world, DOOR_OPEN_STAY_WITH_THE_BOMB);
            }
            (LATTICE, "spezionTeleport") => {
                for member in party_inside(ctx, world) {
                    send(ctx, member, LAIR);
                }
                ctx.set_instance_param(world, STAGE, STAGE_LAIR);
            }
            (JOSEPHINA, "spawnSpezion") if ctx.npc_var_int("woken") == 0 => {
                ctx.set_npc_var_int("woken", 1);
                for player in ctx.instance_players(world) {
                    ctx.play_movie(player, MOVIE_SPEZION_WAKES);
                }
                ctx.add_timer(START_BOSS, 36_000, npc, 0);
            }
            (JOSEPHINA, "leaveInstance") if ctx.npc_script_value() != 0 => {
                instances::exit(ctx.world, ctx.player);
            }
            _ => {}
        }
        None
    }

    /// Only the device: the prison is the one place it stands in.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let to = any_of(ctx, &DEVICE_SPOTS);
        ctx.npc_teleport(ctx.npc, to);
        ctx.set_npc_var_int(MINUTES, 5);
        ctx.add_timer(CHANGE_POSITION, 5 * 60_000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (world, npc) = (ctx.npc_instance(), ctx.npc);
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        match event {
            CHANGE_POSITION if !all_recorded(ctx, world) => {
                let to = any_of(ctx, &DEVICE_SPOTS);
                ctx.npc_teleport(npc, to);
                announce(ctx, world, ESCAPE_DEVICE_IS_MOVED);
                let minutes = if ctx.npc_var_int(MINUTES) == 5 { 7 } else { 10 };
                ctx.set_npc_var_int(MINUTES, minutes);
                ctx.add_timer(CHANGE_POSITION, minutes.to_u64() * 60_000, npc, 0);
            }
            START_BOSS => {
                if let Some(spezion) = ctx.add_spawn(SPEZION, SPEZION_SPOT, true, 0, world) {
                    ctx.npc_stay_put(spezion);
                }
                announce(ctx, world, ONLY_CHANGES_IN_THE_LIGHT);
            }
            _ => {}
        }
    }

    /// The portal sends on whoever steps out of it.
    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let world = ctx.npc_instance();
        let player = ctx.player;
        if player == 0 || ctx.instance_template(world) != TEMPLATE {
            return;
        }
        match ctx.instance_param(world, STAGE) {
            STAGE_ORBIS => send(ctx, player, ORBIS),
            STAGE_LAIR => send(ctx, player, LAIR),
            _ => {
                ctx.take_items(GIANT_CANNONBALL, -1);
                let to = any_of(ctx, &ARRIVAL_SPOTS);
                send(ctx, player, to);
                ctx.send_screen_message_npc_string(
                    YOU_NEED_TO_FIND_ESCAPE_DEVICE,
                    TOP_CENTER,
                    4000,
                );
            }
        }
    }

    /// Spezion's Pawn.
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        ctx.open_close_instance_door(world, DOOR_3, false);
        ctx.open_close_instance_door(world, DOOR_4, true);
        announce(ctx, world, THE_DOOR_IS_OPEN);
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if let Some(josephina) = ctx.instance_npc(world, JOSEPHINA) {
            ctx.set_npc_script_value_of(josephina, 1);
        }
        ctx.finish_instance(world, 5);
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let (npc, player) = (ctx.npc, ctx.player);
        if skill_id == TELEPORT
            && player != 0
            && ctx.instance_template(ctx.npc_instance()) == TEMPLATE
            && ctx.hp_fraction_of(npc) > 0.1
            && within_3d(ctx.world, npc, player, 1000.0)
        {
            let to = any_of(ctx, &LIZARD_SPOTS);
            send(ctx, player, to);
        }
    }
}
