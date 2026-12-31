//! The portal to the Crystal Caverns — port of
//! `dist/game/data/scripts/ai/areas/Parnassus/EntrancePortalToCrystalCaverns/`
//! — and what its three caverns share. Which of them is open goes by the day
//! and by whether it is past six in the evening; the portal's look shows it.
//!
//! F248: the portal's look changed for nobody who was already standing by,
//! since the sweep that should do it was handed no player.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;
use network::enter_world::event_trigger;

pub const ENTRANCE: i32 = 33522;

pub const EMERALD_SQUARE: i32 = 163;
pub const STEAM_CORRIDOR: i32 = 164;
pub const CORAL_GARDEN: i32 = 165;

const PRISON_TRIGGERS: [i32; 2] = [24_230_010, 24_230_012];
/// Each cavern, its script and its light at the portal.
const CAVERNS: [(i32, &str, i32); 3] = [
    (EMERALD_SQUARE, "CrystalCavernsEmeraldSquare", 24_230_014),
    (STEAM_CORRIDOR, "CrystalCavernsSteamCorridor", 24_230_016),
    (CORAL_GARDEN, "CrystalCavernsCoralGarden", 24_230_018),
];

/// From Monday on, before six in the evening and after.
const WEEK: [[i32; 2]; 7] = [
    [EMERALD_SQUARE, STEAM_CORRIDOR],
    [CORAL_GARDEN, EMERALD_SQUARE],
    [STEAM_CORRIDOR, CORAL_GARDEN],
    [EMERALD_SQUARE, STEAM_CORRIDOR],
    [CORAL_GARDEN, EMERALD_SQUARE],
    [STEAM_CORRIDOR, CORAL_GARDEN],
    [EMERALD_SQUARE, STEAM_CORRIDOR],
];

const ELAPSED_TIME: i32 = 1_911_119;
pub const MIDDLE_CENTER: i32 = 5;

/// `getCurrentInstanceTemplateId()`. The first of January 1970 was a Thursday.
#[must_use]
pub fn open_cavern(now_millis: i64) -> i32 {
    let hours = now_millis.div_euclid(3_600_000);
    let day = (hours.div_euclid(24) + 3).rem_euclid(7);
    WEEK[day.to_usize()][usize::from(hours.rem_euclid(24) >= 18)]
}

/// The boss as it comes: plain, wise, wealthy or armed.
#[must_use]
pub fn pick_boss(ctx: &QuestCtx, [plain, wise, wealthy, armed]: [i32; 4]) -> i32 {
    match ctx.roll(100) {
        0..55 => plain,
        55..80 => wise,
        80..95 => wealthy,
        _ => armed,
    }
}

/// `onInstanceEnter`: the clock of the hour inside.
pub fn show_clock(ctx: &mut QuestCtx, world: i32) {
    let minutes = ctx
        .world
        .data
        .instance_templates
        .get(ctx.instance_template(world))
        .map_or(0, |t| t.duration_min);
    let left = (ctx.instance_remaining_ms(world) / 1000) as i32;
    ctx.send_ui_event(false, true, minutes * 60 - left, left, ELAPSED_TIME);
}

/// `onInstanceLeave`.
pub fn hide_clock(ctx: &mut QuestCtx) {
    ctx.send_ui_event(true, true, 0, 0, ELAPSED_TIME);
}

pub struct EntrancePortalToCrystalCaverns;

fn light(ctx: &QuestCtx, player: i32) {
    let open = open_cavern(ctx.world.now_millis());
    for (_, _, trigger) in CAVERNS {
        send_to_player(ctx.world, player, event_trigger(trigger, false));
    }
    for (template, _, trigger) in CAVERNS {
        if template == open {
            send_to_player(ctx.world, player, event_trigger(trigger, true));
        }
    }
}

impl QuestScript for EntrancePortalToCrystalCaverns {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "EntrancePortalToCrystalCaverns"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Parnassus/EntrancePortalToCrystalCaverns"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[ENTRANCE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == ENTRANCE {
            let open = open_cavern(ctx.world.now_millis());
            for (template, script, _) in CAVERNS {
                if template == open {
                    ctx.forward_script_event(script, event);
                }
            }
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let open = open_cavern(ctx.world.now_millis());
        Some(format!("EntrancePortal_{open}.html"))
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_set_display_effect(ctx.npc, 1);
        ctx.add_repeating_timer("LOOP_TIMER", 10_000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "LOOP_TIMER" {
            for player in ctx.visible_players(ctx.npc, 500) {
                light(ctx, player);
            }
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        let player = ctx.player;
        if player != 0 {
            for trigger in PRISON_TRIGGERS {
                send_to_player(ctx.world, player, event_trigger(trigger, true));
            }
            light(ctx, player);
        }
    }
}
