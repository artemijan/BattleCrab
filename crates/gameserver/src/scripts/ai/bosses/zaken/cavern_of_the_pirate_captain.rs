//! The Cavern of the Pirate Captain by day (instances 133 and 135) — port of
//! `dist/game/data/scripts/ai/bosses/Zaken/CavernOfThePirateCaptain.java`:
//! fifteen rooms on three floors, and Zaken hides in one of them. A candle at
//! one of its four corners burns blue; any other burns red and calls his crew.
//! With the four found he shows himself.
//!
//! F234. The difficult Zaken never spoke, for the script compared the
//! instance's template with his own id. Two blue candles lit within half a
//! second of one another, as the last two, called his crew twice.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use commons::number::ToNumber;

const PATHFINDER: i32 = 32713;
const CANDLE: i32 = 32705;
const ZAKEN_60: i32 = 29176;
const ZAKEN_83: i32 = 29181;
const TEMPLATE_60: i32 = 133;
const TEMPLATE_83: i32 = 135;

const SEALED_VORPAL_RING: i32 = 15763;
const SEALED_VORPAL_EARRING: i32 = 15764;
/// For the difficult Zaken dead within so many minutes: the jewel and its
/// chance.
const VORPAL_JEWELS: [(i64, i32, i32); 3] = [
    (5, SEALED_VORPAL_RING, 50),
    (10, SEALED_VORPAL_EARRING, 30),
    (15, SEALED_VORPAL_RING, 25),
];
const TICKS_A_MINUTE: i64 = 600;

/// The floors are alike.
const FLOORS: [i32; 3] = [-3498, -3226, -2954];
const CANDLES: [(i32, i32); 12] = [
    (53313, 220_133),
    (53313, 218_079),
    (54240, 221_045),
    (54325, 219_095),
    (54240, 217_155),
    (55257, 220_028),
    (55257, 218_172),
    (56280, 221_045),
    (56195, 219_095),
    (56280, 217_155),
    (57215, 220_133),
    (57215, 218_079),
];
/// The five rooms of a floor, and the candles at their corners.
const ROOMS: [(i32, i32, [usize; 4]); 5] = [
    (54240, 220_133, [0, 2, 3, 5]),
    (54240, 218_073, [1, 4, 3, 6]),
    (55265, 219_095, [3, 8, 5, 6]),
    (56289, 220_133, [7, 10, 5, 8]),
    (56289, 218_073, [9, 11, 6, 8]),
];
/// The room of a floor whose crew comes to each red candle.
const CREW_ROOMS: [usize; 12] = [0, 1, 0, 2, 1, 2, 2, 3, 2, 4, 3, 4];

/// What the instance keeps: whether it is set up, the tick it began at, his
/// room, and the blue candles found.
const READY: &str = "ready";
const BEGUN: &str = "begun";
const ROOM: &str = "zakenRoom";
const FOUND: &str = "blueFounded";

const BURN_BLUE: &str = "BURN_BLUE";
const BLUE_GLOW: &str = "BURN_BLUE2";
const BURN_RED: &str = "BURN_RED";
const RED_GLOW: &str = "BURN_RED2";
const SHOW_ZAKEN: &str = "SHOW_ZAKEN";

const MIDDLE_CENTER: i32 = 5;
const ELAPSED_TIME: i32 = 1_911_119;
const THE_CANDLES_CAN_LEAD_YOU_TO_ZAKEN: i32 = 1_800_866;
const WHO_DARES_AWAKEN_THE_MIGHTY_ZAKEN: i32 = 1_800_867;

pub struct CavernOfThePirateCaptain;

/// One of the template's monsters in a room of the fifteen, after `player`
/// unless it is Zaken.
fn call(ctx: &mut QuestCtx, world: i32, who: &str, room: usize, player: Option<i32>) {
    let npc_id = ctx.instance_template_int(world, who);
    let (mut x, mut y, _) = ROOMS[room % 5];
    if player.is_some() {
        x += ctx.roll(350);
        y += ctx.roll(350);
    }
    let mob = ctx.add_spawn(npc_id, (x, y, FLOORS[room / 5], 0), false, 0, world);
    // Java `addAttackPlayerDesire(mob, player)` with no instance check.
    if let (Some(mob), Some(player)) = (mob, player) {
        ctx.npc_attack_player_desire(mob, player);
    }
}

/// Which of the thirty-six candles this is.
fn candle_at(ctx: &QuestCtx, npc: i32) -> Option<usize> {
    let (x, y, z) = pos_of(ctx.world, npc)?;
    let candle = CANDLES.iter().position(|&c| c == (x, y))?;
    let floor = (0..3).min_by_key(|&f| (FLOORS[f] - z).abs())?;
    Some(floor * 12 + candle)
}

impl QuestScript for CavernOfThePirateCaptain {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "CavernOfThePirateCaptain"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Zaken"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_60, TEMPLATE_83]
    }
    fn start_npcs(&self) -> &[i32] {
        &[PATHFINDER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PATHFINDER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[CANDLE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ZAKEN_60, ZAKEN_83]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc_id == PATHFINDER {
            match event {
                "enter60" => ctx.enter_instance(TEMPLATE_60),
                "enter83" => ctx.enter_instance(TEMPLATE_83),
                _ => None,
            };
        }
        None
    }

    /// `onInstanceCreated` with the first player in, and the clock for each.
    /// Java puts Zaken there at once, unseen and unable to act; here he comes
    /// when he shows himself.
    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, _first_enter: bool) {
        let now = ctx.world.tick;
        if ctx.instance_param(world, READY) == 0 {
            ctx.set_instance_param(world, READY, 1);
            ctx.set_instance_param(world, BEGUN, now.to_i64());
            let room = ctx.roll(15);
            ctx.set_instance_param(world, ROOM, i64::from(room));
            for z in FLOORS {
                for (x, y) in CANDLES {
                    ctx.spawn_in_instance(world, CANDLE, (x, y, z, 0));
                }
            }
        }
        let elapsed = now.saturating_sub(ctx.instance_param(world, BEGUN).to_u64()) / 10;
        let ends = ctx.world.instances.get(world).and_then(|i| i.end_tick);
        let left = ends.map_or(0, |end| end.saturating_sub(now) / 10);
        ctx.send_ui_event(false, true, elapsed.to_i32(), left.to_i32(), ELAPSED_TIME);
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _world: i32) {
        ctx.send_ui_event(true, true, 0, 0, ELAPSED_TIME);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (npc, player, world) = (ctx.npc, ctx.player, ctx.npc_instance());
        if !self
            .instance_templates()
            .contains(&ctx.instance_template(world))
            || ctx.npc_script_value() != 0
        {
            return None;
        }
        let candle = candle_at(ctx, npc)?;
        ctx.set_npc_script_value(1);
        let room = ctx.instance_param(world, ROOM).to_usize();
        let blue = candle / 12 == room / 5 && ROOMS[room % 5].2.contains(&(candle % 12));
        let burn = if blue { BURN_BLUE } else { BURN_RED };
        ctx.add_timer(burn, 500, npc, player);
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player, world) = (ctx.npc, ctx.player, ctx.npc_instance());
        let template = ctx.instance_template(world);
        if !self.instance_templates().contains(&template) {
            return;
        }
        match event {
            BURN_BLUE => {
                ctx.npc_set_display_effect(npc, 1);
                ctx.add_timer(BLUE_GLOW, 3000, npc, player);
                // Counted as it takes fire, so that only one is the fourth.
                let found = ctx.instance_param(world, FOUND) + 1;
                ctx.set_instance_param(world, FOUND, found);
                if found == 4 {
                    ctx.add_timer(SHOW_ZAKEN, 5000, npc, player);
                }
            }
            BLUE_GLOW => ctx.npc_set_display_effect(npc, 3),
            BURN_RED => {
                ctx.npc_set_display_effect(npc, 1);
                ctx.add_timer(RED_GLOW, 3000, npc, player);
            }
            RED_GLOW => {
                ctx.npc_set_display_effect(npc, 2);
                let Some(candle) = candle_at(ctx, npc) else {
                    return;
                };
                let room = candle / 12 * 5 + CREW_ROOMS[candle % 12];
                let line = THE_CANDLES_CAN_LEAD_YOU_TO_ZAKEN;
                ctx.instance_screen_message_npc_string(
                    world,
                    line,
                    MIDDLE_CENTER,
                    6000,
                    false,
                    &[],
                );
                for who in [
                    "DollBlader",
                    "ValeMaster",
                    "PiratesZombie",
                    "PiratesZombieCaptain",
                ] {
                    call(ctx, world, who, room, Some(player));
                }
            }
            SHOW_ZAKEN => {
                if template == TEMPLATE_83 {
                    let line = WHO_DARES_AWAKEN_THE_MIGHTY_ZAKEN;
                    ctx.instance_screen_message_npc_string(
                        world,
                        line,
                        MIDDLE_CENTER,
                        6000,
                        false,
                        &[],
                    );
                }
                let room = ctx.instance_param(world, ROOM).to_usize();
                call(ctx, world, "Zaken", room, None);
                for who in ["DollBlader", "PiratesZombie", "PiratesZombieCaptain"] {
                    call(ctx, world, who, room, Some(player));
                }
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (killer, world) = (ctx.player, ctx.npc_instance());
        if !self
            .instance_templates()
            .contains(&ctx.instance_template(world))
        {
            return;
        }
        let elapsed = ctx.world.tick.to_i64() - ctx.instance_param(world, BEGUN);
        let jewel = VORPAL_JEWELS
            .iter()
            .find(|&&(minutes, ..)| elapsed <= minutes * TICKS_A_MINUTE);
        if ctx.npc_id == ZAKEN_83
            && let Some(&(_, jewel, chance)) = jewel
        {
            let range = ctx.world.cfg.character.alt_party_range;
            for player in ctx.instance_players(world) {
                if ctx.in_range_of_npc(player, range, true) && ctx.roll(100) < chance {
                    ctx.retarget(player);
                    ctx.give_items(jewel, 1);
                }
            }
            ctx.retarget(killer);
        }
        let minutes = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, minutes);
    }
}
