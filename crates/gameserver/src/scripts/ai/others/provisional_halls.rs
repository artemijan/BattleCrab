//! `ProvisionalHalls` — port of `ai/others/ProvisionalHalls`. On weekends Kerry
//! leases a clan leader one of nine provisional clan halls for two weeks at
//! 50 000 000 adena; the members enter through her and leave through the
//! hall's maid. The lease lives in global variables, so it survives a
//! restart, and runs out two weeks after the Saturday it was bought on.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::game_loop::upkeep::global_vars;
use crate::game_loop::world::World;

const KERRY: i32 = 33359;
const MAID: i32 = 33360;

const ADENA: i32 = 57;
const HALL_PRICE: i64 = 50_000_000;
const TWO_WEEKS: i64 = 1_209_600_000;

/// In Java's order (`LinkedHashMap`): the first free one is leased.
const CLAN_HALLS: [(i32, (i32, i32, i32, i32)); 9] = [
    (187, (-122_200, -116_552, -5798, 1779)),
    (186, (-122_264, -122_392, -5870, 15229)),
    (188, (-121_864, -111_240, -6014, 30268)),
    (190, (-117_080, -116_551, -5771, 1779)),
    (189, (-117_000, -122_052, -5845, 15229)),
    (191, (-117_074, -111_237, -5989, 30268)),
    (193, (-111_717, -116_550, -5773, 1779)),
    (192, (-111_726, -122_378, -5845, 15229)),
    (194, (-111_158, -111_230, -5989, 30268)),
];

const HALL_OWNER_VAR: &str = "PCH_OWNER_";
const HALL_TIME_VAR: &str = "PCH_TIME_";
const HALL_RESET_VAR: &str = "PCH_RESET_";
const HALL_RETURN_VAR: &str = "PCH_RETURN";
/// Where the maid sends someone with no return point.
const DEFAULT_RETURN: &str = "-112574,256057,-1449,-1";

const SCRIPT: &str = "ProvisionalHalls";

/// 0 = Sunday … 6 = Saturday.
fn day_of_week(now_ms: i64) -> i64 {
    (now_ms.div_euclid(MILLIS_PER_DAY) + 4).rem_euclid(7)
}

fn is_weekend(now_ms: i64) -> bool {
    matches!(day_of_week(now_ms), 0 | 6)
}

/// This weekend's Saturday, 00:01 — when a lease bought now is dated from.
fn lease_start(now_ms: i64) -> i64 {
    let today = now_ms.div_euclid(MILLIS_PER_DAY) * MILLIS_PER_DAY;
    let saturday = if day_of_week(now_ms) == 6 {
        today
    } else {
        today - MILLIS_PER_DAY
    };
    saturday + 60_000
}

fn owner_of(world: &World, hall: i32) -> i64 {
    global_vars::get_i64(world, &format!("{HALL_OWNER_VAR}{hall}"), 0)
}

fn leased_at(world: &World, hall: i32) -> i64 {
    global_vars::get_i64(world, &format!("{HALL_TIME_VAR}{hall}"), 0)
}

fn arm_reset(world: &mut World, hall: i32, delay_ms: i64) {
    let event = format!("{HALL_RESET_VAR}{hall}");
    crate::game_loop::quests::timers::add(
        world,
        SCRIPT,
        &event,
        delay_ms.max(0) as u64,
        0,
        0,
        false,
    );
}

/// The constructor's half: every lease still running gets its expiry back
/// after a restart, at least a second out and 30 s early.
pub(crate) fn restore_resets(world: &mut World) {
    let now = commons::util::now_millis();
    for (hall, _) in CLAN_HALLS {
        let leased = leased_at(world, hall);
        if leased > 0 {
            arm_reset(world, hall, (TWO_WEEKS - (now - leased) - 30_000).max(1000));
        }
    }
}

pub struct ProvisionalHalls;

impl ProvisionalHalls {
    fn buy(ctx: &mut QuestCtx) -> Option<String> {
        let now = commons::util::now_millis();
        let clan_id = ctx
            .world
            .objects
            .get_component::<data::model::Player>(&ctx.player)
            .map_or(0, |p| p.clan_id);
        let leader = ctx
            .world
            .clans
            .get(&clan_id)
            .is_some_and(|c| c.leader_id == ctx.player);
        let message = |ctx: &QuestCtx, text: &str| {
            crate::game_loop::helpers::send_message(ctx.world, ctx.client_id, text);
        };
        if !leader {
            message(ctx, "You need to be a clan leader in order to proceed.");
            return None;
        }
        if crate::game_loop::clans::hideout_of(ctx.world, clan_id) > 0 {
            message(ctx, "You already own a hideout.");
            return None;
        }
        if !is_weekend(now) {
            return Some("33359-02.html".to_string());
        }
        if ctx.quest_items_count(ADENA) < HALL_PRICE {
            message(
                ctx,
                &format!("You need {HALL_PRICE} Adena in order to proceed."),
            );
            return None;
        }
        let start = lease_start(now);
        let free = CLAN_HALLS.iter().map(|(id, _)| *id).find(|&hall| {
            owner_of(ctx.world, hall) == 0 && leased_at(ctx.world, hall) + TWO_WEEKS < now
        });
        let Some(hall) = free else {
            message(ctx, "I am sorry, all halls have been taken.");
            return None;
        };
        ctx.take_items(ADENA, HALL_PRICE);
        global_vars::set(ctx.world, &format!("{HALL_OWNER_VAR}{hall}"), clan_id);
        global_vars::set(ctx.world, &format!("{HALL_TIME_VAR}{hall}"), start);
        if ctx.world.clan_halls.contains_key(&hall) {
            crate::game_loop::clans::hall_auction::set_hall_owner(ctx.world, hall, clan_id);
        }
        message(ctx, "Congratulations! You now own a provisional clan hall!");
        arm_reset(ctx.world, hall, TWO_WEEKS - (now - start));
        None
    }

    fn enter(ctx: &mut QuestCtx) -> Option<String> {
        let (clan_id, x, y, z, heading) = {
            let player = ctx
                .world
                .objects
                .get_component::<data::model::Player>(&ctx.player)?;
            let pos = crate::game_loop::space::position::maybe_position(ctx.world, ctx.player)?;
            (player.clan_id, pos.x, pos.y, pos.z, pos.heading)
        };
        let hall = CLAN_HALLS.iter().find(|(id, _)| {
            global_vars::get_i64(ctx.world, &format!("{HALL_OWNER_VAR}{id}"), -1)
                == i64::from(clan_id)
        });
        let Some(&(_, (hx, hy, hz, hh))) = hall else {
            return Some("33359-02.html".to_string());
        };
        ctx.set_player_var(HALL_RETURN_VAR, &format!("{x},{y},{z},{heading}"));
        ctx.teleport_to_with_heading(hx, hy, hz, hh);
        None
    }

    fn leave(ctx: &mut QuestCtx) {
        let stored = ctx
            .player_var(HALL_RETURN_VAR)
            .unwrap_or_else(|| DEFAULT_RETURN.to_string());
        let parts: Vec<i32> = stored.split(',').filter_map(|p| p.parse().ok()).collect();
        if let [x, y, z, heading] = parts[..] {
            ctx.teleport_to_with_heading(x, y, z, heading);
        }
    }

    /// `PCH_RESET_<id>`: a lease within a minute of its end is over.
    fn reset(ctx: &mut QuestCtx, hall: i32) {
        let now = commons::util::now_millis();
        if leased_at(ctx.world, hall) + TWO_WEEKS - 60_000 > now {
            return;
        }
        if owner_of(ctx.world, hall) > 0 && ctx.world.clan_halls.contains_key(&hall) {
            crate::game_loop::clans::hall_auction::revoke_hall(ctx.world, hall);
        }
        global_vars::remove(ctx.world, &format!("{HALL_TIME_VAR}{hall}"));
        global_vars::remove(ctx.world, &format!("{HALL_OWNER_VAR}{hall}"));
    }
}

impl QuestScript for ProvisionalHalls {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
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

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        let page = if is_weekend(commons::util::now_millis()) {
            "33359-01b.html"
        } else {
            "33359-01.html"
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc_id = crate::game_loop::npc::npc_id_of(ctx.world, ctx.npc);
        match event {
            "33359-01.html" | "33359-02.html" | "33359-03.html" => Some(event.to_string()),
            "buy" if npc_id == Some(KERRY) => Self::buy(ctx),
            "enter" if npc_id == Some(KERRY) => Self::enter(ctx),
            "leave" if npc_id == Some(MAID) => {
                Self::leave(ctx);
                None
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(hall) = event
            .strip_prefix(HALL_RESET_VAR)
            .and_then(|id| id.parse().ok())
        {
            Self::reset(ctx, hall);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-12 was a Saturday.
    const SATURDAY_NOON: i64 = 1_797_076_800_000;

    #[test]
    fn a_lease_dates_from_this_weekends_saturday() {
        assert_eq!(day_of_week(SATURDAY_NOON), 6);
        let saturday = SATURDAY_NOON - 12 * 3_600_000;
        assert_eq!(lease_start(SATURDAY_NOON), saturday + 60_000);
        let sunday_noon = SATURDAY_NOON + MILLIS_PER_DAY;
        assert!(is_weekend(sunday_noon));
        assert_eq!(lease_start(sunday_noon), saturday + 60_000);
        assert!(!is_weekend(sunday_noon + MILLIS_PER_DAY));
    }
}
