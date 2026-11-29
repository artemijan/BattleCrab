//! `ai/areas/Giran/GiranZoneEffect`: the Giran town zone's client effect
//! (`ExChangeClientEffectInfo(0, 0, value)`), one value by day and one by
//! night (`GiranDayEffect` / `GiranNightEffect` in `Feature.ini`). A player
//! gets it on entering zone 11020, and everyone inside gets it again when day
//! turns to night or back. The "Giran Square Water Zone" is enabled only
//! while the current effect is Water.
//!
//! Java caches the day/night state in a static set at load and on each
//! `OnDayNightChange`. Here entry reads the game clock directly, which can
//! disagree with the cache only between a flip and the next day/night check
//! (one game minute at most).
//!
//! Java quirks kept: with the dist's Normal/Flowers pair the water zone is
//! never enabled.

use crate::config::feature::GIRAN_WATER_EFFECT;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::world::World;

/// `ZoneManager.getZoneById(11020)`, "Giran Castle Town Event".
const GIRAN_ZONE: i32 = 11020;
const GIRAN_SQUARE_WATER_ZONE: &str = "Giran Square Water Zone";

pub struct GiranZoneEffect;

fn effect(world: &World, night: bool) -> i32 {
    if night {
        world.cfg.feature.giran_night_effect
    } else {
        world.cfg.feature.giran_day_effect
    }
}

/// `changeWaterZoneStatus`.
fn change_water_zone_status(world: &mut World, night: bool) {
    let enabled = effect(world, night) == GIRAN_WATER_EFFECT;
    crate::game_loop::space::zones::set_zone_enabled_by_name(
        world,
        GIRAN_SQUARE_WATER_ZONE,
        enabled,
    );
}

/// The `ON_DAY_NIGHT_CHANGE` listener: resend the effect to every player in
/// the zone, then switch the water zone.
pub(crate) fn on_day_night_change(world: &mut World, night: bool) {
    let value = effect(world, night);
    for oid in crate::game_loop::space::zones::players_in_zone(world, GIRAN_ZONE) {
        crate::game_loop::helpers::send_to_player(
            world,
            oid,
            crate::network::server_packets::ex_client_effect_info(0, 0, value),
        );
    }
    change_water_zone_status(world, night);
}

impl QuestScript for GiranZoneEffect {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GiranZoneEffect"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/Giran"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[GIRAN_ZONE]
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        let night = crate::game_loop::upkeep::game_time::is_night_at(ctx.world.now_millis());
        change_water_zone_status(ctx.world, night);
    }
    /// `sendEffect`: players only.
    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player == 0 {
            return;
        }
        let night = crate::game_loop::upkeep::game_time::is_night_at(ctx.world.now_millis());
        let value = effect(ctx.world, night);
        ctx.send_client_effect_info(0, 0, value);
    }
}
