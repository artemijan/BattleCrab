//! Nottingale (32627), `ai/areas/KeucereusAllianceBase/Nottingale`: the
//! airship guide. The airship pages (02–04) are for a clan that can summon
//! its ship now, or for whoever has finished Q10273 (Good Day to Fly);
//! anyone else is pointed at Lekon's corner. Pages 05–10 mark a place on the
//! radar.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::clan_airships;
use network::server_packets;

const NOTTINGALE: i32 = 32627;
const GOOD_DAY_TO_FLY: &str = "Q10273_GoodDayToFly";

/// `RADARS`: page number → `RadarControl(0, type, x, y, z)`.
fn radar(page: i32) -> Option<(i32, (i32, i32, i32))> {
    Some(match page {
        2 => (2, (-184_545, 243_120, 1581)),
        5 => (1, (-192_361, 254_528, 3598)),
        6 => (1, (-174_600, 219_711, 4424)),
        7 => (1, (-181_989, 208_968, 4424)),
        8 => (1, (-252_898, 235_845, 5343)),
        9 => (1, (-212_819, 209_813, 4288)),
        10 => (1, (-246_899, 251_918, 4352)),
        _ => return None,
    })
}

fn send_radar(ctx: &mut QuestCtx, page: i32) {
    if let Some((kind, (x, y, z))) = radar(page) {
        crate::game_loop::helpers::send_to_player(
            ctx.world,
            ctx.player,
            server_packets::radar_control(0, kind, x, y, z),
        );
    }
}

pub struct Nottingale;

impl QuestScript for Nottingale {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Nottingale"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/KeucereusAllianceBase/Nottingale"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOTTINGALE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOTTINGALE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[NOTTINGALE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "32627-02.html" | "32627-03.html" | "32627-04.html" => {
                let clan_id = ctx
                    .world
                    .objects
                    .get_component::<data::model::Player>(&ctx.player)
                    .map_or(0, |p| p.clan_id);
                let can_summon = clan_id != 0
                    && ctx.has_clan_privilege(clan_airships::ACCESS_AIRSHIP)
                    && ctx.world.air_ship_licenses.contains_key(&clan_id)
                    && !clan_airships::has_air_ship(ctx.world, clan_id);
                if can_summon || ctx.other_quest_completed(GOOD_DAY_TO_FLY) {
                    Some(event.to_string())
                } else {
                    send_radar(ctx, 2);
                    Some("32627-01.html".to_string())
                }
            }
            "32627-05.html" | "32627-06.html" | "32627-07.html" | "32627-08.html"
            | "32627-09.html" | "32627-10.html" => {
                let page = event[6..8].parse().unwrap_or(0);
                send_radar(ctx, page);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }
}
