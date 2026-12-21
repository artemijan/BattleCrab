//! The Temple of Tauti (instances 218 and 219) — port of
//! `dist/game/data/scripts/ai/bosses/Tauti/TautiWarzone.java`: the hall where
//! the revolutionaries fight the Kunda, Zahak's guard, his key to the device,
//! and Tauti above, who comes back with the axe alone at 15% of his HP.
//!
//! F226: the revolutionaries had to be killed with the Kunda, though Finaria
//! asks for help for them; the device's buttons set the fight back at any
//! stage, and in the common temple every click of "Go upstairs" moved everyone
//! and called one more Tauti; and the axe never came if whoever struck the
//! last blow had left.
//!
//! Java gives him no skills of his own. The first Tauti has seven listed in his
//! `<parameters>` and the skill data has a second set that needs no walking,
//! for the one with the axe; which he uses when is the port's choice: every ten
//! seconds one at random of those that reach whom he hates most. The marks
//! asked for at the entrance are in `data/instance_data.rs`.

use crate::game_loop::npc::spawn_scripts::SpawnActivity;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::geo::distance::within_3d;

const COMMON: i32 = 218;
const EXTREME: i32 = 219;

const SIZRAK: i32 = 33669;
const FINARIA: i32 = 33675;
const DEVICE: i32 = 33678;
const KUNDAS: [i32; 3] = [19262, 19263, 19264];
const ZAHAK: i32 = 19266;
const TAUTI_COMMON: i32 = 29233;
const TAUTI_EXTREME: i32 = 29234;
const TAUTI_COMMON_AXE: i32 = 29236;
const TAUTI_EXTREME_AXE: i32 = 29237;
const KEY_OF_DARKNESS: i32 = 34899;

const LAIR: (i32, i32, i32) = (-148972, 209879, -10199);
const DOOR_1: i32 = 15240001;
const DOOR_2: i32 = 15240002;
const DEVICE_WORKS: i32 = 15235001;

const MOVIE_OPENING_B: i32 = 69;
const MOVIE_OPENING: i32 = 70;
const MOVIE_PHASE: i32 = 71;
const MOVIE_ENDING: i32 = 72;

/// A skill, and how near and how far whom he hates most must be.
pub type Attack = (i32, f64, f64);
const ATTACKS: [Attack; 6] = [
    (15042, 0.0, 150.0),   // Tauti Push
    (15044, 0.0, 400.0),   // Tauti Whirlwind
    (15046, 0.0, 300.0),   // Tauti Shock Wave
    (15047, 150.0, 900.0), // Tauti Rush
    (15048, 0.0, 300.0),   // Tauti Leap Attack
    (15050, 0.0, 1200.0),  // Tauti Shout
];
const AXE_ATTACKS: [Attack; 5] = [
    (15163, 600.0, 1500.0), // Tauti Typhoon
    (15165, 0.0, 300.0),    // Tauti Shock Wave
    (15167, 0.0, 300.0),    // Tauti Leap Attack
    (15168, 300.0, 1500.0), // Tauti Ultimate Chain Strike
    (15169, 0.0, 1500.0),   // Tauti Great Shout
];
const CAST_PERIOD: u64 = 10_000;

const CAST: &str = "CAST";
const CHECK: &str = "WORLD_STATUS_CHECK";
const PLAY_OPENING_B: &str = "PLAY_OPENING_B_MOVIE";
const SPAWN_TAUTI: &str = "SPAWN_TAUTI";
const SPAWN_AXE: &str = "SPAWN_AXE";

/// The count of the first five seconds is going.
const OPENED: &str = "opened";
const AXE_LOCATION: [&str; 4] = ["axe_x", "axe_y", "axe_z", "axe_h"];

// The instance's status.
const HALL: i32 = 1;
const ZAHAKS_GUARD: i32 = 2;
const DEVICE_OPEN: i32 = 3;
const UPSTAIRS: i32 = 4;
const FIGHT: i32 = 5;
const WITH_THE_AXE: i32 = 6;

pub struct TautiWarzone;

fn play_to_all(ctx: &mut QuestCtx, world: i32, movie: i32) {
    for player in ctx.instance_players(world) {
        ctx.play_movie(player, movie);
    }
}

/// One of `attacks` that reaches whom the NPC in context hates most.
pub fn cast_something(ctx: &mut QuestCtx, attacks: &[Attack]) {
    let npc = ctx.npc;
    if ctx.is_oid_dead(npc) {
        return;
    }
    let Some(target) = ctx.npc_most_hated(npc) else {
        return;
    };
    let mut reaching: Vec<i32> = attacks
        .iter()
        .filter(|&&(_, near, far)| {
            within_3d(ctx.world, npc, target, far)
                && (near == 0.0 || !within_3d(ctx.world, npc, target, near))
        })
        .map(|&(skill, ..)| skill)
        .collect();
    while !reaching.is_empty() {
        let skill = reaching.swap_remove(ctx.roll(reaching.len() as i32) as usize);
        if ctx.npc_do_cast(npc, target, (skill, 1)) {
            return;
        }
    }
}

impl QuestScript for TautiWarzone {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "TautiWarzone"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Tauti"
    }
    fn instance_templates(&self) -> &[i32] {
        &[COMMON, EXTREME]
    }
    fn start_npcs(&self) -> &[i32] {
        &[SIZRAK]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FINARIA, DEVICE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[FINARIA, DEVICE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[TAUTI_COMMON, TAUTI_EXTREME]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ZAHAK, TAUTI_COMMON_AXE, TAUTI_EXTREME_AXE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == FINARIA {
            return Some("33675.htm".to_string());
        }
        let page = match ctx.instance_status(ctx.npc_instance()) {
            DEVICE_OPEN.. => "33678-3.htm",
            ZAHAKS_GUARD if ctx.quest_items_count(KEY_OF_DARKNESS) > 0 => "33678-2.htm",
            _ => "33678-1.htm",
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (template, page) = match event {
            "enterEasyInstance" => (COMMON, "PartyEnterCommon.html"),
            "enterExtremeInstance" => (EXTREME, "PartyEnterExtreme.html"),
            _ => return device_button(ctx, event),
        };
        if ctx.npc_id != SIZRAK {
            return None;
        }
        let world = ctx.enter_instance(template)?;
        if ctx.instance_param(world, OPENED) == 0
            && let Some(finaria) = ctx.instance_npc(world, FINARIA)
        {
            ctx.set_instance_param(world, OPENED, 1);
            ctx.show_html_file(page);
            ctx.add_timer(CHECK, 5000, finaria, 0);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        let template = ctx.instance_template(world);
        if ![COMMON, EXTREME].contains(&template) {
            return;
        }
        match event {
            CHECK => match ctx.instance_status(world) {
                0 => {
                    ctx.set_instance_status(world, HALL);
                    ctx.spawn_instance_group(world, "room1");
                    for player in ctx.instance_players(world) {
                        ctx.play_movie(player, MOVIE_OPENING);
                        ctx.retarget(player);
                        ctx.take_items(KEY_OF_DARKNESS, -1);
                    }
                    ctx.add_timer(CHECK, 5000, npc, 0);
                }
                HALL => {
                    let cleared = KUNDAS
                        .iter()
                        .all(|&kunda| ctx.instance_alive_npcs(world, kunda).is_empty());
                    if !cleared {
                        ctx.add_timer(CHECK, 5000, npc, 0);
                        return;
                    }
                    ctx.set_instance_status(world, ZAHAKS_GUARD);
                    for guard in ctx.spawn_instance_group(world, "room2") {
                        ctx.world.objects.add_components(
                            &guard,
                            SpawnActivity {
                                random_walk: false,
                                random_animation: true,
                                return_home: true,
                            },
                        );
                    }
                }
                _ => {}
            },
            PLAY_OPENING_B => play_to_all(ctx, world, MOVIE_OPENING_B),
            SPAWN_TAUTI => {
                for tauti in ctx.spawn_instance_group(world, "boss") {
                    ctx.add_repeating_timer(CAST, CAST_PERIOD, tauti, 0);
                }
                ctx.open_close_instance_door(world, DOOR_1, true);
            }
            CAST if [TAUTI_COMMON, TAUTI_EXTREME].contains(&ctx.npc_id) => {
                cast_something(ctx, &ATTACKS);
            }
            CAST => cast_something(ctx, &AXE_ATTACKS),
            SPAWN_AXE => {
                let [x, y, z, heading] =
                    AXE_LOCATION.map(|key| ctx.instance_param(world, key) as i32);
                let tauti = if template == EXTREME {
                    TAUTI_EXTREME_AXE
                } else {
                    TAUTI_COMMON_AXE
                };
                if let Some(tauti) = ctx.add_spawn(tauti, (x, y, z, heading), false, 0, world) {
                    ctx.npc_stay_put(tauti);
                    ctx.npc_set_immobilized(tauti, true);
                    ctx.add_repeating_timer(CAST, CAST_PERIOD, tauti, 0);
                }
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        match ctx.instance_status(world) {
            UPSTAIRS => {
                ctx.set_instance_status(world, FIGHT);
                ctx.open_close_instance_door(world, DOOR_1, false);
                ctx.open_close_instance_door(world, DOOR_2, false);
            }
            FIGHT if ctx.npc_hp_ratio() < 0.15 => {
                let (Some((x, y, z, heading)), Some(device)) =
                    (ctx.npc_location(ctx.npc), ctx.instance_npc(world, DEVICE))
                else {
                    return;
                };
                ctx.set_instance_status(world, WITH_THE_AXE);
                for (key, value) in AXE_LOCATION.into_iter().zip([x, y, z, heading]) {
                    ctx.set_instance_param(world, key, i64::from(value));
                }
                ctx.delete_npc();
                ctx.add_timer(SPAWN_AXE, 15_000, device, 0);
                play_to_all(ctx, world, MOVIE_PHASE);
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == ZAHAK {
            ctx.drop_item_from_npc(KEY_OF_DARKNESS, 1);
            return;
        }
        let world = ctx.npc_instance();
        if ![COMMON, EXTREME].contains(&ctx.instance_template(world)) {
            return;
        }
        play_to_all(ctx, world, MOVIE_ENDING);
        // `deleteMe`, once the quests have seen him die.
        ctx.schedule_despawn(ctx.npc, 100);
        let minutes = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, minutes);
    }
}

/// The teleport device before Zahak's hall.
fn device_button(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let world = ctx.npc_instance();
    if ctx.npc_id != DEVICE || ctx.player_instance() != world {
        return None;
    }
    let (device, status) = (ctx.npc, ctx.instance_status(world));
    let (x, y, z) = LAIR;
    match event {
        "useKey" if status == ZAHAKS_GUARD => {
            if ctx.quest_items_count(KEY_OF_DARKNESS) == 0 {
                return Some("33678-1.htm".to_string());
            }
            ctx.take_items(KEY_OF_DARKNESS, -1);
            ctx.set_instance_status(world, DEVICE_OPEN);
            ctx.instance_event_trigger(world, DEVICE_WORKS, true);
            return Some("33678-3.htm".to_string());
        }
        "teleport" if status == DEVICE_OPEN => {
            ctx.set_instance_status(world, UPSTAIRS);
            ctx.open_close_instance_door(world, DOOR_2, true);
            for player in ctx.instance_players(world) {
                crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
            }
            ctx.add_timer(PLAY_OPENING_B, 5000, device, 0);
            ctx.add_timer(SPAWN_TAUTI, 60_000, device, 0);
        }
        // Whoever was left behind, or came back.
        "teleport" if status > DEVICE_OPEN => ctx.teleport_to(x, y, z),
        _ => {}
    }
    None
}
