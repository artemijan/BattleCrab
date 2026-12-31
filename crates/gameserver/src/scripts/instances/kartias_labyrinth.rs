//! Kartia's Labyrinth (instance templates 205–210) — port of
//! `KartiasLabyrinth` and `KartiaBoss` in
//! `dist/game/data/scripts/instances/KartiasLabyrinth/`: levels 85, 90 and
//! 95, each for one player with helpers ([`crate::scripts::instances::kartia_helpers`]) or for a
//! party.
//!
//! - Room 1: three stages of three waves (a party: five), each wave 30
//!   seconds after the last or 5 after it is cleared. They run at the
//!   prisoners' steps, and the prisoners alive at the end get away. Alone,
//!   the Life Plunderer comes last, and leaves by itself after 3 minutes.
//! - Room 2: the Watchman and his guard; his death opens the third door.
//! - Room 3: three stages (a party: five), 36 seconds apart, with the
//!   prisoners who got away as support; the last one wakes the boss.
//!
//! The instance's parameters `ROOM`, `STAGE` and `WAVE` say what comes next.
//!
//! F214. Java's labyrinth cannot be finished: its monsters spawn untargetable
//! and invulnerable, and the code that changes it when they see someone asks
//! for a script value that nothing sets. Also:
//! - Its timers had no instance in their key, so two labyrinths running at
//!   once cancelled each other's; here the key has the world's id.
//! - The `MONITOR_WAVE` timer outlived the last wave of room 1, and then
//!   opened room 2, or began room 3, by itself.
//! - The Life Plunderer stayed after its "has disappeared", and could be
//!   beaten for another step; one blow could kill it with no step at all.
//! - The party's last wave of room 1 did not move, and its fifth stage of
//!   room 3 spawned the fourth's monsters again.
//! - A Watchman left over from room 1 reopened the third door when the
//!   third room began.
//! - Whoever was late for a door stayed behind it: the flags for zones that
//!   bring them in (`TELEPORT_2_ENABLED`, `TELEPORT_3_ENABLED`) were set, the
//!   zones and places are in the datapack, and nothing read them.
//! - The boss's death counted for the quests only by a player's last blow,
//!   which the helpers often take ([`crate::scripts::quests::kartia_incarnations`]).
//!
//! Left out: the Watchman who flees at half HP (`BOSS_CAN_ESCAPE` is never
//! true in Java). A monster at its route's end takes up the walk about, as in
//! Java; with no one in sight its idle think walks it back to its spawn.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::kartia_helpers;
use commons::number::ToNumber;

// NPCs
const KARTIA_RESEARCHER: i32 = 33647;
const BOZ_ENERGY: i32 = 18830;
const ADOLPH: [i32; 3] = [33608, 33619, 33630];
const TALKERS: [i32; 16] = [
    KARTIA_RESEARCHER,
    33608,
    33619,
    33630, // Adolph
    33610,
    33621,
    33632, // Barton
    33612,
    33623,
    33634, // Hayuk
    33614,
    33625,
    33636, // Eliyah
    33616,
    33627,
    33638, // Elise
];
/// Guard, Watchman and Dimensional Watchman: alone at 85, 90 and 95, then
/// with a party.
const MONSTERS: [i32; 18] = [
    19220, 19221, 19222, 19223, 19224, 19225, 19226, 19227, 19228, //
    19229, 19230, 19231, 19232, 19233, 19234, 19235, 19236, 19237,
];
const MINI_BOSSES: [i32; 6] = [19222, 19225, 19228, 19231, 19234, 19237];
/// Zellaka, Pelline and Kalios: alone, then with a party.
pub const BOSSES: [i32; 6] = [19253, 19254, 19255, 25882, 25883, 25884];
const MIRRORS: [i32; 3] = [33798, 33799, 33800];
const PRISONERS: [i32; 3] = [33641, 33643, 33645];

/// What the script watches from its spawn on.
const SPAWNS: [i32; 25] = [
    BOZ_ENERGY, //
    19220, 19221, 19222, 19223, 19224, 19225, 19226, 19227, 19228, //
    19229, 19230, 19231, 19232, 19233, 19234, 19235, 19236, 19237, //
    19253, 19254, 19255, 25882, 25883, 25884,
];
const DEATHS: [i32; 12] = [
    19222, 19225, 19228, 19231, 19234, 19237, //
    19253, 19254, 19255, 25882, 25883, 25884,
];

// Skills
const BURNING_BLOOD: i32 = 15401;
const WISP_HEAL: i32 = 14065;
const BOSS_STONE: i32 = 15155;
const PRISONER_HOLD: i32 = 14988;
/// Dimension Poison, at 85; 90 and 95 have the next two.
const PRISONER_POISON: i32 = 14989;
const PRISONER_CLEANSE: i32 = 14992;

/// Alone at 85, 90, 95, then with a party.
const TEMPLATES: [i32; 6] = [205, 206, 207, 208, 209, 210];
/// The detection zones in rooms 2 and 3, and the ones at their doors, by
/// level.
const DETECT_ROOM_2: [i32; 3] = [12020, 12025, 12030];
const DETECT_ROOM_3: [i32; 3] = [12021, 12026, 12031];
const DOOR_ROOM_2: [i32; 3] = [12023, 12028, 12033];
const ZONES: [i32; 12] = [
    12020, 12025, 12030, 12021, 12026, 12031, //
    12023, 12028, 12033, 12024, 12029, 12034,
];
/// Exp and SP for the player alone: the base, and up to so much more.
const SOLO_REWARD: [[i32; 4]; 3] = [
    [480_000_000, 8_055_934, 3_800_000, 73_460],
    [670_000_000, 6_173_918, 5_600_000, 82_134],
    [970_000_000, 6_305_195, 8_500_000, 39_112],
];

/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;

// NpcStringIds
const STAGE_S1: i32 = 9;
const THE_LIFE_PLUNDERER_S_TRUE_FORM_IS_REVEALED: i32 = 1_802_104;
const BURNING_BLOOD_S_EFFECT_IS_FELT: i32 = 1_802_106;
const THE_LIFE_PLUNDERER_HAS_DISAPPEARED: i32 = 1_802_107;
const I_AM_SAFE_THANKS_TO_YOU: i32 = 1_801_320;
const THE_RITUAL_IS_COMPLETE: i32 = 1_801_325;
const YOU_PUNY_INSECTS: i32 = 1_801_326;
const NO_HOW_COULD_THIS_BE: i32 = 1_801_327;

pub struct KartiasLabyrinth;

/// The labyrinth's place in the tables by level: 0, 1, 2; `None` outside.
fn tier(ctx: &QuestCtx, world: i32) -> Option<usize> {
    let template = ctx.instance_template(world);
    TEMPLATES.iter().position(|&t| t == template).map(|i| i % 3)
}

fn is_solo(ctx: &QuestCtx, world: i32) -> bool {
    TEMPLATES[..3].contains(&ctx.instance_template(world))
}

/// A timer of the world's own.
fn world_timer(ctx: &mut QuestCtx, event: &str, delay_ms: u64, world: i32) {
    ctx.add_timer(&format!("{event} {world}"), delay_ms, 0, 0);
}

fn cancel_world_timer(ctx: &mut QuestCtx, event: &str, world: i32) {
    ctx.cancel_timer(&format!("{event} {world}"), 0, 0);
}

fn door(ctx: &mut QuestCtx, world: i32, key: &str, open: bool) {
    let id = ctx.instance_template_int(world, key);
    ctx.open_close_instance_door(world, id, open);
}

fn banner(ctx: &mut QuestCtx, world: i32, npc_string: i32, params: &[&str]) {
    ctx.instance_screen_message_npc_string(world, npc_string, TOP_CENTER, 5000, true, params);
}

fn alive(ctx: &QuestCtx, world: i32, ids: &[i32]) -> Vec<i32> {
    ids.iter()
        .flat_map(|&id| ctx.instance_alive_npcs(world, id))
        .collect()
}

/// A point within `spread` of `(x, y, z)` on each axis.
fn around(ctx: &QuestCtx, (x, y, z): (i32, i32, i32), spread: i32) -> (i32, i32, i32) {
    let offset = || ctx.roll(spread * 2 + 1) - spread;
    (x + offset(), y + offset(), z)
}

/// To the middle of a room, the template's `key`.
fn run_to_middle(ctx: &mut QuestCtx, world: i32, npc: i32, key: &str, spread: i32) {
    let Some((x, y, z, _)) = ctx.instance_template_location(world, key) else {
        return;
    };
    let to = around(ctx, (x, y, z), spread);
    ctx.npc_set_running(npc);
    ctx.npc_move_to(npc, to);
}

/// `setTargetable` and `setInvul`.
fn set_shielded(ctx: &mut QuestCtx, npc: i32, value: bool) {
    ctx.npc_set_targetable(npc, !value);
    ctx.npc_set_invul(npc, value);
}

fn is_monster_class(ctx: &QuestCtx, npc: i32) -> bool {
    ctx.npc_is_attackable_class(npc) && !ctx.npc_is_friendly(npc)
}

/// `manageProgressInInstance`.
fn progress(ctx: &mut QuestCtx, world: i32) {
    let param = |ctx: &QuestCtx, key| ctx.instance_param(world, key).max(1);
    let (room, stage, wave) = (param(ctx, "ROOM"), param(ctx, "STAGE"), param(ctx, "WAVE"));
    match room {
        1 if (stage, wave) == (3, 4) => reveal_mirror(ctx, world),
        1 => room_1_wave(ctx, world, stage, wave),
        2 => {
            ctx.set_instance_param(world, "BOSS_KILL_OPEN_DOOR", 1);
            ctx.spawn_instance_group(world, "ROOM2_STAGE1_WAVE1");
            door(ctx, world, "secondDoorId", true);
            ctx.set_instance_status(world, 2);
            remove_boz_energy(ctx, world);
            next(ctx, world, 3, 1, 1);
        }
        _ => room_3_stage(ctx, world, stage),
    }
}

fn next(ctx: &mut QuestCtx, world: i32, room: i64, stage: i64, wave: i64) {
    ctx.set_instance_param(world, "ROOM", room);
    ctx.set_instance_param(world, "STAGE", stage);
    ctx.set_instance_param(world, "WAVE", wave);
}

fn room_1_wave(ctx: &mut QuestCtx, world: i32, stage: i64, wave: i64) {
    let solo = is_solo(ctx, world);
    if wave == 1 {
        banner(ctx, world, STAGE_S1, &[&stage.to_string()]);
    }
    let mut delay = 500;
    for npc in ctx.spawn_instance_group(world, &format!("ROOM1_STAGE{stage}_WAVE{wave}")) {
        if is_monster_class(ctx, npc) {
            ctx.npc_stay_put(npc);
            ctx.add_timer("MOVE_TO_MIDDLE", delay, npc, 0);
            delay += 250;
        }
    }
    cancel_world_timer(ctx, "MONITOR_WAVE", world);
    match (stage, wave) {
        (3, 3) if solo => {
            next(ctx, world, 1, 3, 4);
            world_timer(ctx, "PRISONERS_ESCAPE", 5000, world);
            world_timer(ctx, "CALL_PROGRESS", 8000, world);
        }
        (5, 2) => {
            next(ctx, world, 2, 1, 1);
            ctx.set_instance_param(world, "CONTINUE_AFTER_KILL", 1);
            world_timer(ctx, "PRISONERS_ESCAPE", 5000, world);
        }
        (_, 3) => {
            next(ctx, world, 1, stage + 1, 1);
            world_timer(ctx, "CALL_PROGRESS", 8000, world);
        }
        _ => {
            next(ctx, world, 1, stage, wave + 1);
            world_timer(ctx, "NEXT_WAVE_DELAY", 30_000, world);
            world_timer(ctx, "MONITOR_WAVE", 3000, world);
        }
    }
}

/// `manageWaves`: the next wave early, once this one is down.
fn monitor_wave(ctx: &mut QuestCtx, world: i32) {
    if alive(ctx, world, &MONSTERS).is_empty() {
        cancel_world_timer(ctx, "NEXT_WAVE_DELAY", world);
        world_timer(ctx, "CALL_PROGRESS", 5000, world);
    } else {
        world_timer(ctx, "MONITOR_WAVE", 3000, world);
    }
}

fn prisoners_escape(ctx: &mut QuestCtx, world: i32) {
    let prisoners = alive(ctx, world, &PRISONERS);
    ctx.set_instance_param(world, "SURVIVOR_COUNT", prisoners.len().to_i64());
    let Some((x, y, z, _)) = ctx.instance_template_location(world, "prisonerEscapeLoc") else {
        return;
    };
    for npc in prisoners {
        ctx.npc_say_typed(npc, NPC_SHOUT, I_AM_SAFE_THANKS_TO_YOU);
        ctx.npc_set_targetable(npc, false);
        ctx.apply_skill_effects(PRISONER_CLEANSE, 1, npc, npc);
        ctx.npc_move_to(npc, (x, y, z));
    }
}

fn remove_boz_energy(ctx: &mut QuestCtx, world: i32) {
    for npc in ctx.instance_alive_npcs(world, BOZ_ENERGY) {
        ctx.delete_npc_of(npc);
    }
}

fn reveal_mirror(ctx: &mut QuestCtx, world: i32) {
    banner(ctx, world, THE_LIFE_PLUNDERER_S_TRUE_FORM_IS_REVEALED, &[]);
    for mirror in ctx.spawn_instance_group(world, "ROOM1_STAGE3_WAVE4") {
        ctx.npc_set_undying(mirror, true);
        ctx.add_timer("MIRROR_DESPAWN", 180_000, mirror, 0);
    }
    remove_boz_energy(ctx, world);
    next(ctx, world, 2, 1, 1);
}

fn room_3_stage(ctx: &mut QuestCtx, world: i32, stage: i64) {
    let last = if is_solo(ctx, world) { 3 } else { 5 };
    if stage > last {
        return;
    }
    banner(ctx, world, STAGE_S1, &[&stage.to_string()]);
    for npc in ctx.spawn_instance_group(world, &format!("ROOM3_STAGE{stage}_WAVE1")) {
        if is_monster_class(ctx, npc) {
            ctx.npc_stay_put(npc);
            run_to_middle(ctx, world, npc, "middlePointRoom3", 200);
        }
    }
    next(ctx, world, 3, stage + 1, 1);
    if stage < last {
        world_timer(ctx, "CALL_PROGRESS", 36_000, world);
    } else {
        for boss in alive(ctx, world, &BOSSES) {
            ctx.stop_skill_effects(boss, BOSS_STONE);
            set_shielded(ctx, boss, false);
            if last == 5 {
                ctx.npc_say_typed(boss, NPC_SHOUT, THE_RITUAL_IS_COMPLETE);
            }
            run_to_middle(ctx, world, boss, "middlePointRoom3", 200);
        }
    }
    if stage == 1 {
        let troop = ctx.instance_template_int(world, "helperSurvivor");
        let Some((x, y, z, _)) = ctx.instance_template_location(world, "middlePointRoom3") else {
            return;
        };
        for _ in 0..ctx.instance_param(world, "SURVIVOR_COUNT") {
            let (x, y, z) = around(ctx, (x, y, z), 200);
            if let Some(npc) = ctx.spawn_in_instance(world, troop, (x, y, z, 47595)) {
                ctx.notify_script_event(kartia_helpers::NAME, kartia_helpers::START, npc);
            }
        }
    }
}

/// The door closes behind them, and what is left of the rooms before dies.
fn start_room_3(ctx: &mut QuestCtx, world: i32) {
    door(ctx, world, "thirdDoorId", false);
    ctx.set_instance_param(world, "TELEPORT_3_ENABLED", 1);
    for npc in alive(ctx, world, &MONSTERS) {
        ctx.npc_do_die(npc, 0);
    }
    world_timer(ctx, "CALL_PROGRESS", 1000, world);
}

/// Adolph has been told whom to send: in, with the others.
fn teleport_in(ctx: &mut QuestCtx, world: i32) {
    door(ctx, world, "firstDoorId", false);
    ctx.set_instance_status(world, 1);
    if let Some((x, y, z, heading)) = ctx.instance_template_location(world, "playerLoc") {
        ctx.teleport_to_with_heading(x, y, z, heading);
    }
    for key in ["Adolph", "Barton", "Hayuk", "Eliyah", "Elise"] {
        let id = ctx.instance_template_int(world, &format!("helper{key}"));
        for npc in ctx.instance_alive_npcs(world, id) {
            ctx.notify_script_event(kartia_helpers::NAME, kartia_helpers::START, npc);
        }
    }
    progress(ctx, world);
}

/// `KartiaBoss.spawnMinions`: three guards and three watchmen, picked by the
/// boss's `cartia_level` and `party_type` parameters — the two ids before the
/// Dimensional Watchman of that labyrinth.
///
/// Datapack quirk, kept: only the solo bosses carry the parameters, so the
/// party bosses (25882–25884) call no one.
fn spawn_boss_minions(ctx: &mut QuestCtx, world: i32) {
    let npc = ctx.npc;
    let tier = match ctx.npc_param_int(npc, "cartia_level", 0) {
        85 => 0,
        90 => 1,
        95 => 2,
        _ => return,
    };
    let party = usize::from(ctx.npc_param_int(npc, "party_type", 0) == 1);
    let index = party * 3 + tier;
    let Some(loc) = ctx.npc_location(npc) else {
        return;
    };
    for _ in 0..3 {
        for id in &MONSTERS[index * 3..index * 3 + 2] {
            ctx.add_spawn(*id, loc, true, 0, world);
        }
    }
}

fn on_boss_death(ctx: &mut QuestCtx, world: i32) {
    let npc = ctx.npc;
    ctx.npc_say_typed(npc, NPC_SHOUT, NO_HOW_COULD_THIS_BE);
    ctx.cancel_timer("NPC_SAY", npc, 0);
    if is_solo(ctx, world)
        && let (Some(tier), Some(player)) = (tier(ctx, world), ctx.instance_first_player(world))
    {
        let [exp, more_exp, sp, more_sp] = SOLO_REWARD[tier];
        let exp = exp + ctx.roll(more_exp);
        let sp = sp + ctx.roll(more_sp);
        ctx.retarget(player);
        ctx.add_plain_exp_and_sp(i64::from(exp), i64::from(sp));
    }
    let delay = ctx.world.cfg.general.instance_finish_time_min;
    ctx.finish_instance(world, delay);
}

impl QuestScript for KartiasLabyrinth {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "KartiasLabyrinth"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KartiasLabyrinth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KARTIA_RESEARCHER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KARTIA_RESEARCHER, ADOLPH[0], ADOLPH[1], ADOLPH[2]]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &TALKERS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SPAWNS
    }
    fn attack_npcs(&self) -> &[i32] {
        &MIRRORS
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &DEATHS
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &BOSSES
    }
    fn move_finished_npcs(&self) -> &[i32] {
        &PRISONERS
    }
    fn route_finished_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &ZONES
    }
    fn instance_templates(&self) -> &[i32] {
        &TEMPLATES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match ctx.npc_id {
            KARTIA_RESEARCHER => "33647.htm",
            33608 | 33619 | 33630 => "adolph.html",
            33610 | 33621 | 33632 => "barton.html",
            33612 | 33623 | 33634 => "hayuk.html",
            33614 | 33625 | 33636 => "eliyah.html",
            _ => "elise.html",
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (npc, player) = (ctx.npc, ctx.player);
        let template = match event {
            "33647-1.htm" | "33647-2.htm" | "33647-3.htm" | "33647-4.htm" => {
                return Some(event.to_string());
            }
            "request_zellaka_solo" => TEMPLATES[0],
            "request_pelline_solo" => TEMPLATES[1],
            "request_kalios_solo" => TEMPLATES[2],
            "request_zellaka_party" => TEMPLATES[3],
            "request_pelline_party" => TEMPLATES[4],
            "request_kalios_party" => TEMPLATES[5],
            _ => 0,
        };
        if template != 0 {
            if ctx.npc_id == KARTIA_RESEARCHER {
                ctx.enter_instance(template);
            }
            return None;
        }
        let world = ctx.npc_instance();
        if world == 0 || !ADOLPH.contains(&ctx.npc_id) {
            return None;
        }
        let messenger = match event {
            "adolph-01.html" | "adolph-03.html" => return Some(event.to_string()),
            "sendBarton" => "helperBarton",
            "sendHayuk" => "helperHayuk",
            "sendEliyah" => "helperEliyah",
            "sendElise" => "helperElise",
            _ => return None,
        };
        if ctx.npc_script_value() != 0 {
            return Some("adolph-02.html".to_string());
        }
        ctx.set_npc_script_value(1);
        door(ctx, world, "firstDoorId", true);
        ctx.spawn_instance_group(world, "HELPERS");
        let messenger = ctx.instance_template_int(world, messenger);
        for helper in ctx.instance_alive_npcs(world, messenger) {
            ctx.delete_npc_of(helper);
        }
        ctx.add_timer("TELEPORT_PLAYER", 3000, npc, player);
        Some("adolph-04.html".to_string())
    }

    /// `onInstanceCreated`, with the first player in.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, _first_enter: bool) {
        if ctx.instance_param(world, "CREATED") != 0 {
            return;
        }
        ctx.set_instance_param(world, "CREATED", 1);
        let poison = PRISONER_POISON + tier(ctx, world).unwrap_or(0).to_i32();
        for npc in ctx.spawn_instance_group(world, "PRISONERS") {
            ctx.apply_skill_effects(poison, 1, npc, npc);
            ctx.apply_skill_effects(PRISONER_HOLD, 1, npc, npc);
        }
        if !is_solo(ctx, world) {
            world_timer(ctx, "CALL_PROGRESS", 2500, world);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == BOZ_ENERGY {
            ctx.npc_set_display_effect(npc, 2);
            return;
        }
        set_shielded(ctx, npc, true);
        if BOSSES.contains(&ctx.npc_id) {
            ctx.npc_stay_put(npc);
            ctx.apply_skill_effects(BOSS_STONE, 1, npc, npc);
            ctx.add_repeating_timer("NPC_SAY", 20_000, npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some((event, world)) = event.split_once(' ') {
            let world: i32 = world.parse().unwrap_or(0);
            if tier(ctx, world).is_none() {
                return;
            }
            match event {
                "CALL_PROGRESS" | "NEXT_WAVE_DELAY" => progress(ctx, world),
                "MONITOR_WAVE" => monitor_wave(ctx, world),
                "PRISONERS_ESCAPE" => prisoners_escape(ctx, world),
                "CLOSE_SECOND_DOORS" => {
                    door(ctx, world, "secondDoorId", false);
                    ctx.set_instance_param(world, "TELEPORT_2_ENABLED", 1);
                }
                "START_3RD_ROOM" => start_room_3(ctx, world),
                _ => {}
            }
            return;
        }
        let (world, npc) = (ctx.npc_instance(), ctx.npc);
        if world == 0 || ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            "TELEPORT_PLAYER" if ctx.player_instance() == world => teleport_in(ctx, world),
            // One that has met somebody on the way has better things to do.
            "MOVE_TO_MIDDLE" if ctx.npc_script_value() == 0 => {
                run_to_middle(ctx, world, npc, "middlePointRoom1", 100);
                ctx.add_timer("START_MOVE", 12_000, npc, 0);
            }
            "START_MOVE" if ctx.npc_script_value() == 0 => {
                let side = ctx.roll(2) + 1;
                let route = format!("route{side}_{}", ctx.roll(3) + 1);
                if let Some(route) = ctx.instance_template_str(world, &route) {
                    ctx.npc_set_active(npc);
                    ctx.npc_start_route(npc, &route);
                }
            }
            "MIRROR_DESPAWN" => {
                banner(ctx, world, THE_LIFE_PLUNDERER_HAS_DISAPPEARED, &[]);
                ctx.delete_npc();
                progress(ctx, world);
            }
            "SUICIDE" => ctx.npc_do_die(npc, 0),
            "NPC_SAY" if ctx.is_targetable(npc) => {
                ctx.npc_say_typed(npc, NPC_SHOUT, YOU_PUNY_INSECTS);
            }
            _ => {}
        }
    }

    /// The Life Plunderer.
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (world, npc, player) = (ctx.npc_instance(), ctx.npc, ctx.player);
        if world == 0 || ctx.npc_script_value() != 0 || ctx.npc_hp_ratio() >= 0.1 {
            return;
        }
        ctx.set_npc_script_value(1);
        ctx.cancel_timer("MIRROR_DESPAWN", npc, 0);
        banner(ctx, world, BURNING_BLOOD_S_EFFECT_IS_FELT, &[]);
        ctx.apply_skill_effects(BURNING_BLOOD, 1, player, player);
        ctx.apply_skill_effects(WISP_HEAL, 1, player, player);
        progress(ctx, world);
        ctx.add_timer("SUICIDE", 5000, npc, 0);
    }

    /// The boss calls for help at three, two and one quarter of its HP.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        _attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        let calls = ctx.npc_script_value();
        let world = ctx.npc_instance();
        if world != 0 && calls < 3 && ctx.npc_hp_ratio() <= 0.75 - 0.25 * f64::from(calls) {
            ctx.set_npc_script_value(calls + 1);
            spawn_boss_minions(ctx, world);
        }
        None
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        if world == 0 {
            return;
        }
        if BOSSES.contains(&ctx.npc_id) {
            on_boss_death(ctx, world);
        } else if ctx.instance_param(world, "BOSS_KILL_OPEN_DOOR") != 0 {
            ctx.set_instance_param(world, "BOSS_KILL_OPEN_DOOR", 0);
            door(ctx, world, "thirdDoorId", true);
            ctx.set_instance_status(world, 3);
        } else if ctx.instance_param(world, "CONTINUE_AFTER_KILL") != 0
            && alive(ctx, world, &MINI_BOSSES).is_empty()
        {
            ctx.set_instance_param(world, "CONTINUE_AFTER_KILL", 0);
            world_timer(ctx, "CALL_PROGRESS", 5000, world);
        }
    }

    /// A monster that sees somebody is in the fight.
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let npc = ctx.npc;
        let somebody = creature == ctx.player
            || ctx.npc_is_friendly(creature)
                && !crate::game_loop::npc::npc_id_of(ctx.world, creature)
                    .is_some_and(|id| PRISONERS.contains(&id));
        if ctx.npc_instance() == 0 || ctx.npc_script_value() != 0 || !somebody {
            return;
        }
        ctx.set_npc_script_value(1);
        set_shielded(ctx, npc, false);
        ctx.npc_cancel_route(npc);
        ctx.npc_set_active(npc);
        ctx.npc_add_damage_hate(npc, creature, 0.0, 1000.0);
        ctx.npc_attack_desire(npc, creature);
    }

    /// The escaped prisoners mill about, and are gone.
    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_instance() == 0 {
            return;
        }
        if ctx.npc_script_value() != 0 {
            ctx.delete_npc();
            return;
        }
        ctx.set_npc_script_value(1);
        if let Some((x, y, z, _)) = ctx.npc_location(npc) {
            let to = around(ctx, (x, y, z), 200);
            ctx.npc_move_to(npc, to);
        }
    }

    /// At its route's end a monster takes up the walk about
    /// (`setRandomWalking(true)`) and steps aside.
    fn on_route_finished(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_instance() != 0
            && let Some((x, y, z, _)) = ctx.npc_location(npc)
        {
            let to = around(ctx, (x, y, z), 100);
            ctx.npc_set_random_walking(npc, true);
            ctx.npc_move_to(npc, to);
        }
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let world = ctx.player_instance();
        if ctx.player == 0 || creature != ctx.player || tier(ctx, world).is_none() {
            return;
        }
        // Once each: the first to come in starts the clock.
        let once = |ctx: &mut QuestCtx, key: &str, event: &str, delay: u64| {
            if ctx.instance_param(world, key) == 0 {
                ctx.set_instance_param(world, key, 1);
                world_timer(ctx, event, delay, world);
            }
        };
        if DETECT_ROOM_2.contains(&zone_id) {
            once(ctx, "SECOND_ROOM_OPENED", "CLOSE_SECOND_DOORS", 20_000);
        } else if DETECT_ROOM_3.contains(&zone_id) {
            once(ctx, "LAST_ROOM_OPENED", "START_3RD_ROOM", 10_000);
        } else {
            let room = if DOOR_ROOM_2.contains(&zone_id) { 2 } else { 3 };
            if ctx.instance_param(world, &format!("TELEPORT_{room}_ENABLED")) != 0
                && let Some((x, y, z, _)) =
                    ctx.instance_template_location(world, &format!("teleportZone{room}_loc"))
            {
                ctx.teleport_to(x, y, z);
            }
        }
    }
}
