//! Nursery (instance template 171) — port of
//! `dist/game/data/scripts/instances/Nursery/`: twenty-five minutes alone among
//! Istina's Failed Creations, gathering bio-energy for Soldier Tie, while the
//! Wild Maguen comes to steal it. Tie pays for it in Tissue Energy Crystals.
//!
//! The game's state is Tie's: stage, time, points.
//!
//! F246: a Maguen that had stolen a single piece could not be caught. Residue
//! in the bag of a player who was away when the time ran out was never
//! counted; Tie takes it when he pays. The counter stayed on the screen when
//! the game was over.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use commons::number::ToNumber;
use network::server_packets::ex_send_ui_event_of_type;

const NAME: &str = "Nursery";
pub const TEMPLATE_ID: i32 = 171;

const TIE: i32 = 33152;
const MAGUEN: i32 = 19037;
/// The Failed Creations.
const MONSTERS: [i32; 5] = [23033, 23034, 23035, 23036, 23037];

const SCORE_ITEM: i32 = 17610;
const REWARD_ITEM: i32 = 17602;

/// Energy Regeneration, and what Tie makes of it.
const ENERGY: [(i32, i32); 3] = [(14228, 40), (14229, 60), (14230, 80)];
const MAGUEN_STEAL: i32 = 14235;
/// Its cast range, and the two bodies.
const STEAL_REACH: f64 = 100.0;

const ENTER_ZONES: [i32; 2] = [23601, 23602];

const STAGE: &str = "GAME_STAGE";
/// Seconds gone by.
const TIME: &str = "GAME_TIME";
const POINTS: &str = "GAME_POINTS";
const GAME_SECONDS: i32 = 1500;
/// Of a Maguen: 0 on the way, 1 with its loot, 2 gone.
const STATUS: &str = "MAGUEN_STATUS";
const STOLEN: &str = "MAGUEN_STOLEN_COUNT";

const MIDDLE_CENTER: i32 = 5;
/// `ExSendUIEvent.TYPE_REMOVE` and `TYPE_COUNTER`.
const UI_REMOVE: i32 = 1;
const UI_COUNTER: i32 = 3;

const ELAPSED_TIME: i32 = 1_911_119;
const SINCE_IM_DONE_IM_GONE: i32 = 1_811_295;
const SOLDIER_TIE_ABSORBED_REPRODUCTIVE_ENERGY: i32 = 1_811_157;
const MAGUEN_GETS_SURPRISED_AND_GIVES_S1_PIECES: i32 = 1_811_147;
const RECEIVED_REGENERATION_ENERGY: i32 = 1_811_179;
const MAGUEN_APPEARANCE: i32 = 1_801_149;
const MAGUEN_STOLE_S1_PIECES: i32 = 1_811_145;
const THIS_ONE_IS_A_MISS: i32 = 1_811_158;

pub struct Nursery;

/// Crystals for `points` of bio-energy.
fn crystals(points: i32) -> i64 {
    match points {
        ..=0 => 0,
        1..=800 => 10,
        801..=1600 => 60,
        1601..=2000 => 160,
        2001..=2400 => 200,
        2401..=2800 => 240,
        2801..=3200 => 280,
        3201..=3600 => 320,
        3601..=4000 => 360,
        _ => 400,
    }
}

/// What a kill is worth beyond the roll, by the killer's class.
fn class_bonus(ctx: &QuestCtx) -> i32 {
    const BONUS: [(&str, i32); 6] = [
        ("SIXTH_SIGEL_GROUP", 6),
        ("SIXTH_EOLH_GROUP", 6),
        ("SIXTH_TIR_GROUP", -1),
        ("SIXTH_OTHEL_GROUP", 2),
        ("SIXTH_YR_GROUP", 1),
        ("SIXTH_WYNN_GROUP", 3),
    ];
    BONUS
        .iter()
        .find(|(group, _)| ctx.is_in_category(group))
        .map_or(0, |b| b.1)
}

fn add_points(ctx: &mut QuestCtx, tie: i32, points: i32) {
    let now = ctx.npc_var_int_of(tie, POINTS).saturating_add(points);
    ctx.set_npc_var_int_of(tie, POINTS, now);
}

/// The residue in the in-context player's bag becomes points.
fn hand_in(ctx: &mut QuestCtx, tie: i32) {
    let count = ctx.quest_items_count(SCORE_ITEM);
    if count > 0 && ctx.take_items(SCORE_ITEM, count) {
        add_points(ctx, tie, count.to_i32());
    }
}

fn counter(ctx: &QuestCtx, world: i32, kind: i32, values: [i32; 5]) {
    for player in ctx.instance_players(world) {
        let pkt = ex_send_ui_event_of_type(player, kind, values, ELAPSED_TIME, &[]);
        send_to_player(ctx.world, player, pkt);
    }
}

/// The Maguen dies of its own accord.
fn perish(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    ctx.npc_set_targetable(npc, false);
    ctx.npc_do_die(npc, 0);
}

fn tick(ctx: &mut QuestCtx, world: i32) {
    let tie = ctx.npc;
    if ctx.npc_var_int(STAGE) != 1 {
        return;
    }
    let gone = ctx.npc_var_int(TIME) + 1;
    ctx.set_npc_var_int(TIME, gone);
    let (left, points) = (GAME_SECONDS - gone, ctx.npc_var_int(POINTS));
    counter(ctx, world, UI_COUNTER, [left, points, 0, 2042, 0]);
    if left > 0 {
        ctx.add_timer("CLOCK_TIMER", 1000, tie, 0);
        return;
    }
    if let Some(player) = ctx.instance_first_player(world) {
        ctx.with_player_quest(player, NAME, |q| hand_in(q, tie));
    }
    ctx.despawn_instance_group(world, "GAME_MONSTERS");
    ctx.set_npc_var_int(STAGE, 2);
}

impl QuestScript for Nursery {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn html_dir(&self) -> &'static str {
        "instances/Nursery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TIE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TIE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TIE]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[MAGUEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[MAGUEN]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &ENTER_ZONES
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        if creature == ctx.player && ctx.player_instance() == 0 {
            ctx.enter_instance(TEMPLATE_ID);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        let page = match ctx.npc_var_int(STAGE) {
            0 => "GameManager-01.html",
            2 => "GameManager-02.html",
            3 => "GameManager-03.html",
            _ => {
                let (tie, player) = (ctx.npc, ctx.player);
                let held = ENERGY
                    .iter()
                    .rev()
                    .find(|e| ctx.is_affected_by_skill(player, e.0));
                let &(_, points) = held?;
                add_points(ctx, tie, points);
                ctx.instance_screen_message_npc_string(
                    world,
                    SOLDIER_TIE_ABSORBED_REPRODUCTIVE_ENERGY,
                    TOP_CENTER,
                    3000,
                    false,
                    &[&points.to_string()],
                );
                for (skill, _) in ENERGY {
                    ctx.stop_skill_effects(player, skill);
                }
                return None;
            }
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (tie, world) = (ctx.npc, ctx.npc_instance());
        if ctx.npc_id != TIE || ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        match (event, ctx.npc_var_int(STAGE)) {
            ("startGame", 0) => {
                ctx.instance_set_reenter_time(world);
                ctx.spawn_instance_group(world, "GAME_MONSTERS");
                ctx.add_timer("CLOCK_TIMER", 1000, tie, 0);
                ctx.set_npc_var_int(STAGE, 1);
            }
            ("calculatePoints", 2) => {
                hand_in(ctx, tie);
                let points = ctx.npc_var_int(POINTS);
                if points > 0 {
                    ctx.give_items(REWARD_ITEM, crystals(points));
                    ctx.add_exp_and_sp(40_000 * i64::from(points), 0);
                }
                counter(ctx, world, UI_REMOVE, [0; 5]);
                ctx.set_npc_var_int(STAGE, 3);
                ctx.finish_instance(world, 0);
            }
            _ => {}
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE_ID || ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            "CLOCK_TIMER" => tick(ctx, world),
            "MAGUEN_WAIT_TIMER" => {
                // `addSkillCastDesire` runs up to the target first.
                let player = ctx.player;
                if !crate::game_loop::space::distance::within_3d(
                    ctx.world,
                    npc,
                    player,
                    STEAL_REACH,
                ) {
                    ctx.add_timer("MAGUEN_WAIT_TIMER", 500, npc, player);
                    return;
                }
                ctx.npc_stop_follow(npc);
                ctx.npc_stop_move(npc);
                ctx.npc_add_damage_hate(npc, player, 0.0, 23.0);
                ctx.npc_do_cast(npc, player, (MAGUEN_STEAL, 1));
            }
            "MAGUEN_HIDE_TIMER" => {
                ctx.npc_say(SINCE_IM_DONE_IM_GONE);
                ctx.npc_set_display_effect(npc, 5);
                ctx.set_npc_var_int(STATUS, 2);
                perish(ctx);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID || ctx.is_oid_dead(ctx.npc) {
            return;
        }
        if ctx.npc_var_int(STATUS) == 1 {
            let back = ctx.npc_var_int(STOLEN) / 2;
            if back > 0 {
                if let Some(tie) = ctx.instance_npc(world, TIE) {
                    add_points(ctx, tie, back);
                }
                ctx.instance_screen_message_npc_string(
                    world,
                    MAGUEN_GETS_SURPRISED_AND_GIVES_S1_PIECES,
                    MIDDLE_CENTER,
                    3000,
                    false,
                    &[&back.to_string()],
                );
            }
        }
        perish(ctx);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, player, world) = (ctx.npc, ctx.player, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        if ctx.roll(100) < 6 {
            let (skill, _) = *ctx.pick(&ENERGY);
            ctx.apply_skill_effects(skill, 1, npc, player);
            ctx.instance_earthquake(world, npc, 50, 3);
            ctx.instance_screen_message_npc_string(
                world,
                RECEIVED_REGENERATION_ENERGY,
                MIDDLE_CENTER,
                2000,
                false,
                &[],
            );
        }
        if ctx.roll(100) < 4
            && let Some(at) = ctx.npc_location(npc)
            && let Some(maguen) = ctx.spawn_in_instance(world, MAGUEN, at)
        {
            ctx.npc_set_running(maguen);
            ctx.npc_start_follow(maguen, player);
            ctx.instance_screen_message_npc_string(
                world,
                MAGUEN_APPEARANCE,
                MIDDLE_CENTER,
                4000,
                false,
                &[],
            );
            ctx.add_timer("MAGUEN_WAIT_TIMER", 4000, maguen, player);
            ctx.add_timer("MAGUEN_HIDE_TIMER", 60_000, maguen, 0);
        }
        if ctx.roll(10) < 9
            && let Some(tie) = ctx.instance_npc(world, TIE)
        {
            let points = ctx.roll(6) + 3 + class_bonus(ctx);
            add_points(ctx, tie, points);
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if skill_id != MAGUEN_STEAL || ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        let Some(tie) = ctx.instance_npc(world, TIE) else {
            return;
        };
        let points = ctx.npc_var_int_of(tie, POINTS);
        if points <= 0 {
            ctx.npc_say(THIS_ONE_IS_A_MISS);
            perish(ctx);
            return;
        }
        let stolen = if points > 100 {
            ctx.roll(80) + 21
        } else {
            ctx.roll(points) + 1
        };
        ctx.npc_set_targetable(npc, true);
        add_points(ctx, tie, -stolen);
        ctx.instance_screen_message_npc_string(
            world,
            MAGUEN_STOLE_S1_PIECES,
            MIDDLE_CENTER,
            4000,
            false,
            &[&stolen.to_string()],
        );
        ctx.set_npc_var_int(STOLEN, stolen);
        if stolen > 50 && ctx.roll(100) < 20 {
            ctx.set_npc_var_int(STATUS, 2);
            perish(ctx);
            return;
        }
        ctx.set_npc_var_int(STATUS, 1);
        ctx.npc_set_display_effect(npc, 4);
        let delay = ctx.roll(3000).to_u64();
        ctx.add_timer("MAGUEN_HIDE_TIMER", delay, npc, 0);
    }
}
