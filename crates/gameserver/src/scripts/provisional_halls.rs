//! `ai/others/ProvisionalHalls`: Kerry (33359) sells the nine Talking Island
//! provisional clan halls (186–194) for 50,000,000 adena to a clan leader
//! whose clan has no hideout, on Saturdays and Sundays. A hall is held for
//! two weeks from 00:01 of that Saturday, and Kerry sends the owners in.
//! The Maid's `leave` returns them to where they entered from.
//!
//! The owner and purchase time live in global variables
//! (`PCH_OWNER_<id>`, `PCH_TIME_<id>`), and a `PCH_RESET_<id>` timer frees
//! the hall when the two weeks are up. The load re-arms the timers of halls
//! that are held.
//!
//! Java quirks kept:
//! - Neither Kerry nor the Maid (33360) has a spawn on this dist, and the
//!   Maid is not registered on the script, so nobody can reach `leave`.
//! - `PCH_RESET_<id>` also answers as a bypass event, and frees an expired
//!   hall from there too.
//! - The day is the server clock's (UTC here, Java's `Calendar` default
//!   zone).

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars;

const KERRY: i32 = 33359;
const MAID: i32 = 33360;
const CURRENCY: i32 = 57;
const HALL_PRICE: i64 = 50_000_000;
const TWO_WEEKS: i64 = 1_209_600_000;
const DAY_MS: i64 = 86_400_000;
/// `CLAN_HALLS`, in its `LinkedHashMap` order: hall id → `(x, y, z, heading)`.
const CLAN_HALLS: &[(i32, (i32, i32, i32, i32))] = &[
    (187, (-122200, -116552, -5798, 1779)),
    (186, (-122264, -122392, -5870, 15229)),
    (188, (-121864, -111240, -6014, 30268)),
    (190, (-117080, -116551, -5771, 1779)),
    (189, (-117000, -122052, -5845, 15229)),
    (191, (-117074, -111237, -5989, 30268)),
    (193, (-111717, -116550, -5773, 1779)),
    (192, (-111726, -122378, -5845, 15229)),
    (194, (-111158, -111230, -5989, 30268)),
];
const HALL_OWNER_VAR: &str = "PCH_OWNER_";
const HALL_TIME_VAR: &str = "PCH_TIME_";
const HALL_RESET_VAR: &str = "PCH_RESET_";
const HALL_RETURN_VAR: &str = "PCH_RETURN";
const DEFAULT_RETURN: &str = "-83246,242118,-3730,-1";
/// `Calendar.SUNDAY` / `Calendar.SATURDAY`.
const SUNDAY: i32 = 1;
const SATURDAY: i32 = 7;

pub struct ProvisionalHalls;

fn clan_id_of(ctx: &QuestCtx, player: i32) -> i32 {
    ctx.world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map_or(0, |p| p.clan_id)
}

fn weekend(now: i64) -> Option<i32> {
    let day = crate::game_loop::upkeep::restart::calendar_day_of_week(now);
    (day == SATURDAY || day == SUNDAY).then_some(day)
}

/// The `PCH_RESET_<id>` event: free the hall once its two weeks (less a
/// minute) are over.
fn reset_hall(ctx: &mut QuestCtx, id: &str) {
    let now = ctx.world.now_millis();
    let time = global_vars::get_i64(ctx.world, &format!("{HALL_TIME_VAR}{id}"), 0);
    if time + TWO_WEEKS - 60_000 > now {
        return;
    }
    let owner = global_vars::get_i64(ctx.world, &format!("{HALL_OWNER_VAR}{id}"), 0);
    if owner > 0
        && let Ok(hall_id) = id.parse::<i32>()
    {
        crate::game_loop::clans::hall_auction::revoke_hall(ctx.world, hall_id);
    }
    global_vars::remove(ctx.world, &format!("{HALL_TIME_VAR}{id}"));
    global_vars::remove(ctx.world, &format!("{HALL_OWNER_VAR}{id}"));
}

fn buy(ctx: &mut QuestCtx) -> Option<String> {
    let now = ctx.world.now_millis();
    let (client_id, player) = (ctx.client_id, ctx.player);
    let message = |ctx: &mut QuestCtx, text: &str| {
        crate::game_loop::helpers::send_message(ctx.world, client_id, text);
    };
    let clan_id = clan_id_of(ctx, player);
    let leader = ctx
        .world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.leader_id == player);
    if clan_id == 0 || !leader {
        message(ctx, "You need to be a clan leader in order to proceed.");
        return None;
    }
    if crate::game_loop::clans::hideout_of(ctx.world, clan_id) > 0 {
        message(ctx, "You already own a hideout.");
        return None;
    }
    let Some(day) = weekend(now) else {
        return Some("33359-02.html".to_string());
    };
    if ctx.quest_items_count(CURRENCY) < HALL_PRICE {
        let name = ctx.item_name(CURRENCY);
        message(
            ctx,
            &format!("You need {HALL_PRICE} {name} in order to proceed."),
        );
        return None;
    }
    // Back to Saturday, 00:01:00.000.
    let mut start = now - now.rem_euclid(DAY_MS) + 60_000;
    if day != SATURDAY {
        start -= DAY_MS;
    }
    for &(id, _) in CLAN_HALLS {
        let owner = global_vars::get_i64(ctx.world, &format!("{HALL_OWNER_VAR}{id}"), 0);
        let time = global_vars::get_i64(ctx.world, &format!("{HALL_TIME_VAR}{id}"), 0);
        if owner == 0 && time + TWO_WEEKS < now {
            ctx.take_items(CURRENCY, HALL_PRICE);
            global_vars::set(ctx.world, &format!("{HALL_OWNER_VAR}{id}"), clan_id);
            global_vars::set(ctx.world, &format!("{HALL_TIME_VAR}{id}"), start);
            crate::game_loop::clans::hall_auction::set_hall_owner(ctx.world, id, clan_id);
            message(ctx, "Congratulations! You now own a provisional clan hall!");
            ctx.add_timer(
                &format!("{HALL_RESET_VAR}{id}"),
                (TWO_WEEKS - (now - start)).max(0) as u64,
                0,
                0,
            );
            return None;
        }
    }
    message(ctx, "I am sorry, all halls have been taken.");
    None
}

fn enter(ctx: &mut QuestCtx) -> Option<String> {
    let player = ctx.player;
    let clan_id = clan_id_of(ctx, player);
    for &(id, (x, y, z, heading)) in CLAN_HALLS {
        let owner = global_vars::get_i64(ctx.world, &format!("{HALL_OWNER_VAR}{id}"), -1);
        if i64::from(clan_id) != owner {
            continue;
        }
        let pos = crate::game_loop::space::position::maybe_position(ctx.world, player)?;
        let back = format!("{},{},{},{}", pos.x, pos.y, pos.z, pos.heading);
        crate::game_loop::helpers::set_player_var(ctx.world, player, HALL_RETURN_VAR, &back);
        teleport(ctx, x, y, z, heading);
        return None;
    }
    Some("33359-02.html".to_string())
}

fn leave(ctx: &mut QuestCtx) {
    let back = ctx
        .player_var(HALL_RETURN_VAR)
        .unwrap_or_else(|| DEFAULT_RETURN.to_string());
    let parts: Vec<i32> = back.split(',').filter_map(|s| s.parse().ok()).collect();
    if let [x, y, z, heading] = parts[..] {
        teleport(ctx, x, y, z, heading);
    }
}

/// `teleToLocation(x, y, z, heading)`: a non-zero heading is applied.
fn teleport(ctx: &mut QuestCtx, x: i32, y: i32, z: i32, heading: i32) {
    ctx.teleport_to(x, y, z);
    if heading != 0
        && let Some(pos) = ctx
            .world
            .objects
            .get_component_mut::<crate::model::components::space::Position>(&ctx.player)
    {
        pos.heading = heading;
    }
}

impl QuestScript for ProvisionalHalls {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ProvisionalHalls"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ProvisionalHalls"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KERRY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KERRY]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KERRY]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        for &(id, _) in CLAN_HALLS {
            let reset = global_vars::get_i64(ctx.world, &format!("{HALL_TIME_VAR}{id}"), 0);
            if reset > 0 {
                let event = format!("{HALL_RESET_VAR}{id}");
                ctx.cancel_timer(&event, 0, 0);
                let delay = (TWO_WEEKS - (now - reset) - 30_000).max(1000);
                ctx.add_timer(&event, delay as u64, 0, 0);
            }
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(id) = event.strip_prefix(HALL_RESET_VAR) {
            reset_hall(ctx, id);
        }
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(
            if weekend(ctx.world.now_millis()).is_some() {
                "33359-01b.html"
            } else {
                "33359-01.html"
            }
            .to_string(),
        )
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "33359-01.html" | "33359-02.html" | "33359-03.html" => Some(event.to_string()),
            "buy" if ctx.npc_id == KERRY => buy(ctx),
            "enter" if ctx.npc_id == KERRY => enter(ctx),
            "leave" if ctx.npc_id == MAID => {
                leave(ctx);
                None
            }
            _ => {
                if let Some(id) = event.strip_prefix(HALL_RESET_VAR) {
                    reset_hall(ctx, id);
                }
                None
            }
        }
    }
}
