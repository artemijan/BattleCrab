//! Minigame — port of `ai/others/Minigame`: Sumiel's furnace game in the
//! Monastery of Silence. Sumiel lights nine furnaces in a pattern, the player
//! repeats it with Torch Light, and three misses end the try; getting all
//! nine wins an Abbey Treasure Chest.
//!
//! Java's `MinigameRoom` lives on Sumiel as NPC variables: `started`,
//! `attempt`, `pot`, `participant`, `armed` and `order0`–`order8`. The
//! furnaces are the nine nearest within 1000 (`initRoom`), looked up when
//! needed so their spawn order against Sumiel does not matter.
//!
//! - F148: Java adds a skill-finish listener each time the pattern ends and
//!   removes `ON_CREATURE_SKILL_USE` listeners, a different event, so none is
//!   ever removed. After a retry each Torch Light counts once per listener,
//!   moving two pots or spending two attempts; hits in the 4 s after a win or
//!   the last miss still count; and a later Torch Light from the same player,
//!   with the room cleared, throws on its null room. The port checks each
//!   cast once, only while `armed` (between the pattern's end and the try's
//!   end).
//! - F149: the order rolls `getRandom(8)`, so the ninth furnace never shows
//!   in a pattern. The port rolls all nine.
//! - F150: `onEvent` returns the event name, and `showResult` sends a bare
//!   string as a chat line, so `teleport1`/`teleport2` tell the player
//!   "teleport1". The port sends nothing.
//! - F151: `restart` leaves `currentPot` where the last miss left it, so a
//!   retry's pattern shows only from that pot on. The port starts at the
//!   first.
//! - F152: a lit furnace calls `doCast(Mirage)` with no target, and the
//!   `ENEMY` handler gives nothing for a null target, so Mirage never lands.
//!   The port puts it on the player who lit the furnace.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::number::ToNumber;

const SUMIEL: i32 = 32758;
const BURNER: i32 = 18913;
const TREASURE_BOX: i32 = 18911;
const UNLIT_TORCHLIGHT: i32 = 15540;
const TORCHLIGHT: i32 = 15485;
const SKILL_TORCH_LIGHT: i32 = 9059;
const TRIGGER_MIRAGE: i32 = 5144;
const TELEPORT1: (i32, i32, i32) = (113_187, -85388, -3424);
const TELEPORT2: (i32, i32, i32) = (118_833, -80589, -2688);
const TIMER_INTERVAL_MS: u64 = 3000;
const MAX_ATTEMPTS: i32 = 3;
const POTS: usize = 9;

const START_FURNACE: i32 = 60000;
const ONLY_1_MINUTE_LEFT: i32 = 60001;
const JUST_10_SECONDS_LEFT: i32 = 60002;
const NOW_LIGHT_THE_FURNACES: i32 = 60003;
const TOO_LATE: i32 = 60004;
const YOU_VE_DONE_IT: i32 = 60005;
const TOO_BAD: i32 = 60006;
const FAILED: i32 = 60007;

pub struct Minigame;

/// The room's furnaces: up to nine, within 1000 of Sumiel (2D), in spawn
/// order.
fn burners(ctx: &QuestCtx, manager: i32) -> Vec<i32> {
    use data::model::components::space::Position;
    let Some(&Position { x, y, .. }) = ctx.world.objects.get_component::<Position>(&manager) else {
        return Vec::new();
    };
    ctx.world
        .npcs_with_id(BURNER)
        .iter()
        .copied()
        .filter(|oid| {
            ctx.world
                .objects
                .get_component::<Position>(oid)
                .is_some_and(|p| {
                    let (dx, dy) = (i64::from(p.x - x), i64::from(p.y - y));
                    dx * dx + dy * dy <= 1000 * 1000
                })
        })
        .take(POTS)
        .collect()
}

fn var(ctx: &QuestCtx, manager: i32, key: &str) -> i32 {
    ctx.npc_var_int_of(manager, key)
}

fn set(ctx: &mut QuestCtx, manager: i32, key: &str, value: i32) {
    ctx.set_npc_var_int_of(manager, key, value);
}

fn attempt(ctx: &QuestCtx, manager: i32) -> i32 {
    var(ctx, manager, "attempt").max(1)
}

/// `burnThemAll`: every furnace lit.
fn burn_them_all(ctx: &mut QuestCtx, manager: i32) {
    for burner in burners(ctx, manager) {
        ctx.npc_set_display_effect(burner, 1);
    }
}

/// The Sumiel whose game `player` is playing.
fn room_of(ctx: &QuestCtx, player: i32) -> Option<i32> {
    ctx.world
        .npcs_with_id(SUMIEL)
        .iter()
        .copied()
        .find(|&m| var(ctx, m, "participant") == player)
}

fn cancel_clock(ctx: &mut QuestCtx, manager: i32) {
    for timer in ["hurry_up", "hurry_up2", "expire"] {
        ctx.cancel_timer(timer, manager, 0);
    }
}

impl QuestScript for Minigame {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Minigame"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Minigame"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SUMIEL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SUMIEL]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SUMIEL]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[SUMIEL, TREASURE_BOX]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[BURNER]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let manager = ctx.npc;
        let started = var(ctx, manager, "started") != 0;
        let participant = var(ctx, manager, "participant");
        let page = if participant == 0 {
            if started {
                "32758-08.html"
            } else {
                "32758.html"
            }
        } else if participant == ctx.player {
            if started {
                "32758-07.html"
            } else {
                match attempt(ctx, manager) {
                    2 => "32758-02.html",
                    3 => "32758-03.html",
                    _ => return None,
                }
            }
        } else {
            "32758-04.html"
        };
        Some(page.to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        match ctx.npc_id {
            // `initRoom`: the furnaces take Torch Light.
            SUMIEL => {
                for burner in burners(ctx, npc) {
                    ctx.npc_set_auto_attackable(burner);
                }
            }
            TREASURE_BOX => {
                ctx.npc_disable_core_ai(npc);
                ctx.add_timer("afterthat", 180_000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let manager = ctx.npc;
        match event {
            "restart" => {
                let started = var(ctx, manager, "started") != 0;
                if !started && ctx.quest_items_count(UNLIT_TORCHLIGHT) == 0 {
                    return Some("32758-05.html".to_string());
                }
                let participant = var(ctx, manager, "participant");
                if participant != 0 && participant != ctx.player {
                    return Some("32758-04.html".to_string());
                }
                ctx.take_items(UNLIT_TORCHLIGHT, 1);
                ctx.give_items(TORCHLIGHT, 1);
                ctx.npc_say_of(manager, START_FURNACE);
                // Furnaces spawned after Sumiel join here.
                for burner in burners(ctx, manager) {
                    ctx.npc_set_auto_attackable(burner);
                }
                let player = ctx.player;
                set(ctx, manager, "participant", player);
                set(ctx, manager, "started", 1);
                set(ctx, manager, "armed", 0);
                set(ctx, manager, "pot", 0); // F151
                for i in 0..POTS {
                    let pot = ctx.roll(POTS.to_i32()); // F149
                    set(ctx, manager, &format!("order{i}"), pot);
                }
                cancel_clock(ctx, manager);
                ctx.add_timer("hurry_up", 120_000, manager, 0);
                ctx.add_timer("expire", 190_000, manager, 0);
                ctx.add_timer("start", 1000, manager, 0);
                None
            }
            "teleport1" => {
                ctx.teleport_to(TELEPORT1.0, TELEPORT1.1, TELEPORT1.2);
                None
            }
            "teleport2" => {
                ctx.teleport_to(TELEPORT2.0, TELEPORT2.1, TELEPORT2.2);
                None
            }
            #[expect(
                clippy::case_sensitive_file_extension_comparisons,
                reason = "our own page names are lower case"
            )]
            _ if event.ends_with(".html") => Some(event.to_string()),
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "off" => {
                if ctx.npc_id == BURNER {
                    ctx.npc_set_display_effect(npc, 2);
                } else {
                    for burner in burners(ctx, npc) {
                        ctx.npc_set_display_effect(burner, 2);
                    }
                }
            }
            "start" => {
                burn_them_all(ctx, npc);
                ctx.add_timer("off", 2000, npc, 0);
                ctx.add_timer("timer", 4000, npc, 0);
            }
            "timer" => {
                let pot = var(ctx, npc, "pot");
                if pot < POTS.to_i32() {
                    let index = var(ctx, npc, &format!("order{pot}"));
                    if let Some(&burner) = burners(ctx, npc).get(index.to_usize()) {
                        ctx.npc_set_display_effect(burner, 1);
                        ctx.add_timer("off", 2000, burner, 0);
                    }
                    ctx.add_timer("timer", TIMER_INTERVAL_MS, npc, 0);
                    set(ctx, npc, "pot", pot + 1);
                } else {
                    ctx.npc_say_of(npc, NOW_LIGHT_THE_FURNACES);
                    burn_them_all(ctx, npc);
                    ctx.add_timer("off", 2000, npc, 0);
                    set(ctx, npc, "armed", 1);
                    set(ctx, npc, "pot", 0);
                }
            }
            "hurry_up" => {
                ctx.npc_say_of(npc, ONLY_1_MINUTE_LEFT);
                ctx.add_timer("hurry_up2", 60_000, npc, 0);
            }
            "hurry_up2" => {
                ctx.npc_say_of(npc, JUST_10_SECONDS_LEFT);
                ctx.add_timer("expire", 10_000, npc, 0);
            }
            "expire" | "end" => {
                if event == "expire" {
                    ctx.npc_say_of(npc, TOO_LATE);
                }
                cancel_clock(ctx, npc);
                for (key, value) in [
                    ("participant", 0),
                    ("started", 0),
                    ("armed", 0),
                    ("attempt", 1),
                    ("pot", 0),
                ] {
                    set(ctx, npc, key, value);
                }
            }
            "afterthat" => ctx.delete_npc_of(npc),
            _ => {}
        }
    }

    /// Java's `onSkillUse` listener: Torch Light on one of the room's
    /// furnaces.
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        let burner = ctx.npc;
        if skill_id != SKILL_TORCH_LIGHT || targets.first() != Some(&burner) {
            return;
        }
        let player = ctx.player;
        let Some(manager) = room_of(ctx, player) else {
            return;
        };
        if var(ctx, manager, "started") == 0 || var(ctx, manager, "armed") == 0 {
            return;
        }
        let room = burners(ctx, manager);
        let Some(pos) = room.iter().position(|&b| b == burner) else {
            return;
        };
        // F152: Mirage on the player who lit it.
        ctx.cast_visual_at(burner, player, TRIGGER_MIRAGE, 1, 0, 0);
        ctx.apply_skill_effects(TRIGGER_MIRAGE, 1, burner, player);
        let pot = var(ctx, manager, "pot");
        if pos.to_i32() == var(ctx, manager, &format!("order{pot}")) {
            if pot < POTS.to_i32() - 1 {
                ctx.npc_set_display_effect(burner, 1);
                ctx.add_timer("off", 2000, burner, 0);
                set(ctx, manager, "pot", pot + 1);
            } else {
                use data::model::components::space::Position;
                if let Some(&Position {
                    x, y, z, heading, ..
                }) = ctx.world.objects.get_component::<Position>(&player)
                {
                    ctx.add_spawn(TREASURE_BOX, (x, y, z, heading), true, 0, 0);
                }
                ctx.npc_say_of(manager, YOU_VE_DONE_IT);
                set(ctx, manager, "pot", 0);
                set(ctx, manager, "armed", 0);
                burn_them_all(ctx, manager);
                ctx.add_timer("off", 2000, manager, 0);
                ctx.add_timer("end", 4000, manager, 0);
            }
        } else if attempt(ctx, manager) >= MAX_ATTEMPTS {
            ctx.npc_say_of(manager, FAILED);
            set(ctx, manager, "armed", 0);
            burn_them_all(ctx, manager);
            ctx.add_timer("off", 2000, manager, 0);
            ctx.add_timer("end", 4000, manager, 0);
        } else {
            ctx.npc_say_of(manager, TOO_BAD);
            burn_them_all(ctx, manager);
            ctx.add_timer("off", 2000, manager, 0);
            let next = attempt(ctx, manager) + 1;
            set(ctx, manager, "attempt", next);
        }
    }
}
