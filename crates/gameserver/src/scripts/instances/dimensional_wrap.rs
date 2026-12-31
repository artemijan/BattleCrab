//! The Dimensional Warp (instance template 250) — port of
//! `dist/game/data/scripts/instances/DimensionalWrap/`: thirty-five floors for
//! one to four players, three waves to a floor and three more minutes for each
//! cleared, with traps, salamanders and, the more Warp Crystals are paid, imps.
//! Einster sends those who have finished the quests (10801–10805) straight up.
//!
//! F250: nothing recorded what opens the upper floors, so Einster sent nobody;
//! his page names the quests, and they are asked of everyone inside. An imp
//! came once in a hundred deaths whatever was paid, and the dearest price
//! counted without being paid; a second press paid twice. The clock ran on one
//! player, and the floors stopped when that one left. Going up left the timers
//! of the floor below running; asked for a floor already passed, Einster
//! emptied the one being fought on, which then could not be cleared. All traps
//! reached as far as the last one set, and each skill caught one player.

use crate::game_loop::character::inventory::{count_of, destroy_item_by_item_id};
use crate::game_loop::combat::death::teleport_player;
use crate::game_loop::helpers::{is_dead, player_name_or_empty, send_sm_to_player, send_to_player};
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use commons::unsigned::ToUnsigned;
use network::server_packets::{SmParam, npc_html_message, sm_ids};

pub const TEMPLATE_ID: i32 = 250;

const RESED: i32 = 33974;
const EINSTER: i32 = 33975;
/// Comes with the third wave.
const INVISIBLE_FRAGMENT: i32 = 19564;
const SALAMANDRA_GENERATOR: i32 = 19563;
const SALAMANDRA_GENERATOR_DUMMY: i32 = 19480;
const DIMENSIONAL_SALAMANDRA: i32 = 23466;
const UNWORLDLY_SALAMANDER: i32 = 23473;
const DIMENSIONAL_IMP: i32 = 19553;
const UNWORLDLY_IMP: i32 = 19554;
const ABYSSAL_IMP: i32 = 19555;
const ABYSSAL_MAKKUM: i32 = 26090;
/// Everyone who must fall before a floor is cleared.
const MONSTERS: [i32; 19] = [
    23462, 23463, 23464, 23465, 23467, 23468, 23469, 23470, 23471, 23472, 23474, 23475, 23476,
    23477, 23478, 23480, 23481, 23482, 23483,
];

const HEAL_LIGHT: i32 = 19562;
/// Three to hold, three to hurt and the light that heals.
const TRAPS: [i32; 7] = [19556, 19557, 19558, 19559, 19560, 19561, HEAL_LIGHT];
const TRAP_HOLD: i32 = 16409;
const TRAP_AERIAL_YOKE: i32 = 16410;
const TRAP_STUN: i32 = 16411;
const TRAP_POISON: i32 = 16413;
const PEACE_ZONE_CURE: i32 = 16414;

const DARK_FORCES: i32 = 16415;
const WARP_CRYSTAL: i32 = 39597;

const LAST_FLOOR: i32 = 35;
/// Past here Einster lets stragglers catch up.
const ABYSS: i32 = 20;
const ABYSS_AT: (i32, i32, i32) = (-76136, -216_216, 4040);

/// (event, floor, where, the quest that opens it)
const WAYS_UP: [(&str, i32, (i32, i32, i32), &str); 5] = [
    (
        "send_6_f",
        6,
        (-219_544, 248_776, 3360),
        "Q10801_TheDimensionalWarpPart1",
    ),
    (
        "send_11_f",
        11,
        (-206_756, 242_009, 6584),
        "Q10802_TheDimensionalWarpPart2",
    ),
    (
        "send_16_f",
        16,
        (-219_813, 248_484, 9928),
        "Q10803_TheDimensionalWarpPart3",
    ),
    ("send_21_f", 21, ABYSS_AT, "Q10804_TheDimensionalWarpPart4"),
    (
        "send_26_f",
        26,
        (-87191, -210_129, 6984),
        "Q10805_TheDimensionalWarpPart5",
    ),
];

const TOP_CENTER: i32 = 2;

const DIMENSIONAL_WARP_LV_S1: i32 = 1_802_575;
const S1_SECONDS_ADDED: i32 = 1_802_609;
const DIMENSIONAL_IMP_CRY: i32 = 1_802_624;
const UNWORLDLY_IMP_CRY: i32 = 1_802_625;
const ABYSSAL_IMP_CRY: i32 = 1_802_626;
const ENERGY_HAS_DISSIPATED: i32 = 1_802_593;
const ZONE_WILL_CLOSE_SOON: i32 = 1_802_704;
/// Do you know who it is that you face? … an important part of battle.
const ARCHON_LINES: std::ops::RangeInclusive<i32> = 1_802_594..=1_802_599;

/// Deaths in a thousand that bring an imp.
const CHANCE: &str = "chance";
const THIRD_WAVE: &str = "ThirdWave";
const ABYSS_OPEN: &str = "20thThirdWaveFinished";

/// What runs on Einster, who stays from first to last.
const CLOCKS: [&str; 7] = [
    "START_STAGE",
    "FIRST_SPAWN",
    "SECOND_SPAWN",
    "THIRD_SPAWN",
    "NEXT_STAGE",
    "CHANGE_LOCATION",
    "DEBUFF_TASK",
];

pub struct DimensionalWrap;

fn banner(ctx: &mut QuestCtx, world: i32, text: i32, ms: i32, params: &[&str]) {
    ctx.instance_screen_message_npc_string(world, text, TOP_CENTER, ms, true, params);
}

/// The instance's clock: a timer on the Einster of the first floor.
fn clock(ctx: &mut QuestCtx, world: i32, event: &str, ms: i32) {
    if let Some(einster) = ctx.instance_npc(world, EINSTER) {
        ctx.add_timer(event, ms.to_u64(), einster, 0);
    }
}

fn stop_clocks(ctx: &mut QuestCtx, world: i32, events: &[&str]) {
    if let Some(einster) = ctx.instance_npc(world, EINSTER) {
        for event in events {
            ctx.cancel_timer(event, einster, 0);
        }
    }
}

/// `clean`: no more salamanders, traps or dark forces.
fn quiet(ctx: &mut QuestCtx, world: i32) {
    stop_clocks(ctx, world, &["CHANGE_LOCATION", "DEBUFF_TASK"]);
    for id in [SALAMANDRA_GENERATOR, SALAMANDRA_GENERATOR_DUMMY] {
        for npc in ctx.instance_alive_npcs(world, id) {
            ctx.cancel_timer("SALAMANDRA_SPAWN", npc, 0);
        }
    }
}

/// Everyone but Einster goes.
fn empty(ctx: &mut QuestCtx, world: i32) {
    for npc in ctx.instance_all_alive_npcs(world) {
        if npc_id_of(ctx.world, npc) != Some(EINSTER) {
            ctx.delete_npc_of(npc);
        }
    }
}

/// One of a floor's groups, and what its hidden NPCs set off.
fn place(ctx: &mut QuestCtx, world: i32, wave: &str) {
    let floor = ctx.instance_status(world);
    for npc in ctx.spawn_instance_group(world, &format!("{floor}_{wave}_spawn")) {
        match npc_id_of(ctx.world, npc) {
            Some(SALAMANDRA_GENERATOR) => {
                ctx.add_repeating_timer("SALAMANDRA_SPAWN", 25_000, npc, 0);
                clock(ctx, world, "CHANGE_LOCATION", 60_000 - floor * 1300);
            }
            Some(SALAMANDRA_GENERATOR_DUMMY) => {
                ctx.add_repeating_timer("SALAMANDRA_SPAWN", 20_000, npc, 0);
            }
            Some(INVISIBLE_FRAGMENT) => ctx.set_instance_param(world, THIRD_WAVE, 1),
            _ => {}
        }
    }
}

fn salamander(ctx: &mut QuestCtx, world: i32) {
    let floor = ctx.instance_status(world);
    if ctx.roll(100) >= floor / 2 {
        return;
    }
    let Some(at) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let id = if floor < 17 {
        DIMENSIONAL_SALAMANDRA
    } else {
        UNWORLDLY_SALAMANDER
    };
    let Some(npc) = ctx.spawn_in_instance(world, id, at) else {
        return;
    };
    ctx.npc_set_running(npc);
    for player in ctx.visible_players(npc, 2500) {
        if !is_dead(ctx.world, player) {
            ctx.npc_attack_player_desire(npc, player);
        }
    }
}

fn dark_forces(ctx: &mut QuestCtx, world: i32) {
    let level = match ctx.instance_status(world) {
        ..=11 => 1,
        12..=20 => 2,
        21..=30 => 3,
        _ => 4,
    };
    for player in ctx.instance_players(world) {
        if !is_dead(ctx.world, player) {
            ctx.apply_skill_effects(DARK_FORCES, level, player, player);
        }
    }
}

/// `crystals` in all, shared among those inside, for `chance` in a thousand.
fn pay(ctx: &mut QuestCtx, world: i32, crystals: i64, chance: i64) {
    if ctx.instance_status(world) != 0 {
        return;
    }
    if ctx.is_in_party() && !ctx.leads_party() {
        ctx.send_sm(sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER);
        return;
    }
    let players = ctx.instance_players(world);
    let each = crystals / players.len().max(1) as i64;
    let short: Vec<i32> = players
        .iter()
        .copied()
        .filter(|&p| count_of(ctx.world, p, WARP_CRYSTAL) < each)
        .collect();
    if !short.is_empty() {
        let page = ctx
            .get_htm("33975-03.html")
            .replace("%count%", &each.to_string());
        for &to in &players {
            send_to_player(ctx.world, to, npc_html_message(ctx.npc, &page));
            for &who in &short {
                let name = SmParam::Text(player_name_or_empty(ctx.world, who));
                let text = sm_ids::C1_S_ITEM_REQUIREMENT_IS_NOT_SUFFICIENT_AND_CANNOT_BE_ENTERED;
                send_sm_to_player(ctx.world, to, text, &[name]);
            }
        }
        return;
    }
    for &player in &players {
        destroy_item_by_item_id(ctx.world, player, WARP_CRYSTAL, each);
    }
    ctx.set_instance_param(world, CHANCE, chance);
    ctx.set_instance_status(world, 1);
    clock(ctx, world, "START_STAGE", 1000);
}

/// Straight to `floor`; whoever was left behind goes there alone.
fn send_up(
    ctx: &mut QuestCtx,
    world: i32,
    floor: i32,
    (x, y, z): (i32, i32, i32),
    quest: &str,
) -> Option<String> {
    let now = ctx.instance_status(world);
    if now == 0 {
        return Some("33975-02.html".to_string());
    }
    let going = if now >= floor {
        vec![ctx.player]
    } else {
        ctx.instance_players(world)
    };
    for &player in &going {
        if ctx.with_player_quest(player, quest, |c| c.is_completed()) != Some(true) {
            return Some("33975-05.html".to_string());
        }
    }
    if now < floor {
        stop_clocks(ctx, world, &CLOCKS);
        ctx.set_instance_param(world, THIRD_WAVE, 0);
        empty(ctx, world);
        ctx.set_instance_status(world, floor);
        clock(ctx, world, "START_STAGE", 5000);
    }
    for player in going {
        teleport_player(ctx.world, player, x, y, z);
    }
    None
}

fn past_the_abyss(ctx: &QuestCtx, world: i32) -> bool {
    ctx.instance_status(world) > ABYSS || ctx.instance_param(world, ABYSS_OPEN) != 0
}

impl QuestScript for DimensionalWrap {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "DimensionalWrap"
    }
    fn html_dir(&self) -> &'static str {
        "instances/DimensionalWrap"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RESED]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RESED, EINSTER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[EINSTER]
    }
    fn kill_npcs(&self) -> &[i32] {
        const KILLS: [i32; 20] = {
            let mut all = [ABYSSAL_MAKKUM; 20];
            let mut i = 0;
            while i < MONSTERS.len() {
                all[i] = MONSTERS[i];
                i += 1;
            }
            all
        };
        &KILLS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == RESED {
            if !ctx.is_in_category("SIXTH_CLASS_GROUP") {
                return Some("no_awakened.html".to_string());
            }
            let has_one = ctx
                .world
                .instances
                .allowed_instance_of(ctx.player)
                .is_some();
            if !has_one && ctx.is_in_party() && !ctx.leads_party() {
                ctx.send_sm(sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER);
                return None;
            }
            ctx.enter_instance(TEMPLATE_ID);
            return None;
        }
        let world = ctx.npc_instance();
        if ctx.npc_id != EINSTER
            || ctx.instance_template(world) != TEMPLATE_ID
            || ctx.player_instance() != world
        {
            return None;
        }
        match event {
            "33975-01.html" => return Some(event.to_string()),
            "12_warp_crystals" => pay(ctx, world, 12, 3),
            "240_warp_crystals" => pay(ctx, world, 240, 6),
            "1200_warp_crystals" => pay(ctx, world, 1200, 9),
            "jump_location" if past_the_abyss(ctx, world) => {
                ctx.teleport_to(ABYSS_AT.0, ABYSS_AT.1, ABYSS_AT.2);
            }
            _ => {
                let &(_, floor, at, quest) = WAYS_UP.iter().find(|w| w.0 == event)?;
                return send_up(ctx, world, floor, at, quest);
            }
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        let page = if past_the_abyss(ctx, world) {
            "33975-04.html"
        } else if ctx.instance_status(world) == ABYSS {
            "33975-02.html"
        } else {
            "33975.html"
        };
        Some(page.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        let floor = ctx.instance_status(world);
        match event {
            "START_STAGE" => {
                let level = floor.to_string();
                banner(ctx, world, DIMENSIONAL_WARP_LV_S1, 10_000, &[&level]);
                clock(ctx, world, "FIRST_SPAWN", 1500);
            }
            "FIRST_SPAWN" => {
                place(ctx, world, "first");
                place(ctx, world, "trap");
                clock(ctx, world, "SECOND_SPAWN", 40_000);
                clock(ctx, world, "DEBUFF_TASK", 10_000);
            }
            "SECOND_SPAWN" => {
                place(ctx, world, "second");
                clock(ctx, world, "THIRD_SPAWN", 40_000);
            }
            "THIRD_SPAWN" => place(ctx, world, "third"),
            "DEBUFF_TASK" => {
                dark_forces(ctx, world);
                clock(ctx, world, "DEBUFF_TASK", 10_000);
            }
            "CHANGE_LOCATION" => {
                for id in TRAPS {
                    for trap in ctx.instance_alive_npcs(world, id) {
                        ctx.delete_npc_of(trap);
                    }
                }
                place(ctx, world, "trap");
                clock(ctx, world, "CHANGE_LOCATION", 60_000 - floor * 1430);
            }
            "SALAMANDRA_SPAWN" => salamander(ctx, world),
            "NEXT_STAGE" => {
                banner(ctx, world, S1_SECONDS_ADDED, 5000, &["180"]);
                instances::add_time(ctx.world, world, 3);
                empty(ctx, world);
                ctx.set_instance_status(world, floor + 1);
                clock(ctx, world, "START_STAGE", 10_000);
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        if ctx.npc_id == ABYSSAL_MAKKUM {
            banner(ctx, world, ZONE_WILL_CLOSE_SOON, 10_000, &[]);
            ctx.finish_instance(world, 3);
            quiet(ctx, world);
            return;
        }
        let floor = ctx.instance_status(world);
        if floor >= LAST_FLOOR {
            return;
        }
        if i64::from(ctx.roll(1000)) < ctx.instance_param(world, CHANCE)
            && let Some(at) = ctx.npc_location(ctx.npc)
        {
            let (imp, cry) = match floor {
                ..9 => (DIMENSIONAL_IMP, DIMENSIONAL_IMP_CRY),
                9..20 => (UNWORLDLY_IMP, UNWORLDLY_IMP_CRY),
                _ => (ABYSSAL_IMP, ABYSSAL_IMP_CRY),
            };
            ctx.add_spawn(imp, at, true, 0, world);
            banner(ctx, world, cry, 5000, &[]);
        }
        let left = MONSTERS
            .iter()
            .any(|&id| !ctx.instance_alive_npcs(world, id).is_empty());
        if left || ctx.instance_param(world, THIRD_WAVE) == 0 {
            return;
        }
        ctx.set_instance_param(world, THIRD_WAVE, 0);
        if floor == ABYSS {
            ctx.set_instance_param(world, ABYSS_OPEN, 1);
        }
        banner(ctx, world, ENERGY_HAS_DISSIPATED, 5000, &[]);
        ctx.instance_earthquake(world, ctx.player, 50, 5);
        let door = ctx.instance_template_int(world, &format!("{floor}_st_door"));
        ctx.open_close_instance_door(world, door, true);
        quiet(ctx, world);
        clock(ctx, world, "NEXT_STAGE", 7000);
    }
}

/// `DimensionalTrap`: every ten seconds, whoever is near.
pub struct DimensionalTrap;

impl QuestScript for DimensionalTrap {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DimensionalTrap"
    }
    fn html_dir(&self) -> &'static str {
        ""
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &TRAPS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_set_invul(ctx.npc, true);
        ctx.npc_set_display_effect(ctx.npc, ctx.npc_id - TRAPS[0] + 1);
        ctx.add_timer("TRAP", 3000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let (range, skills) = match ctx.npc_id {
            19556 => (50, [TRAP_HOLD, TRAP_AERIAL_YOKE]),
            19557 => (100, [TRAP_HOLD, TRAP_AERIAL_YOKE]),
            19558 => (150, [TRAP_HOLD, TRAP_AERIAL_YOKE]),
            19559 => (50, [TRAP_STUN, TRAP_POISON]),
            19560 => (100, [TRAP_STUN, TRAP_POISON]),
            19561 => (150, [TRAP_STUN, TRAP_POISON]),
            _ => (150, [PEACE_ZONE_CURE; 2]),
        };
        for player in ctx.visible_players(ctx.npc, range) {
            if !is_dead(ctx.world, player) {
                let skill = skills[usize::from(ctx.roll(10) >= 5)];
                ctx.npc_trigger_cast(player, skill, 1);
            }
        }
        ctx.add_timer("TRAP", 10_000, ctx.npc, 0);
    }
}

/// `DimensionalArchon`: comes as if called, and speaks.
pub struct DimensionalArchon;

impl QuestScript for DimensionalArchon {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "DimensionalArchon"
    }
    fn html_dir(&self) -> &'static str {
        ""
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[23469, 23475, 23482]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_show_summon_animation();
        ctx.add_timer("NPC_SHOUT", 2000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let line = ARCHON_LINES.start() + ctx.roll(6);
        let npc = ctx.npc;
        ctx.npc_say_known_of(npc, line);
    }
}
