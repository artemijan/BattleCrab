//! `ai/areas/LairOfAntharas`: Tarr, the lair's guide, and Karim, Antharas'
//! adept, who appears every day from 18:50 to 19:20.

use crate::data::zone_data::ZoneKind;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets as sp;

const TARR: i32 = 34161;
/// Tarr's bridge teleport, offered only inside a peace zone.
const TARR_BRIDGE: &str = "<Button ALIGN=LEFT ICON=\"TELEPORT\" action=\"bypass -h npc_%objectId%_teleport OTHER 2\">Bridge - 50,000 adena</Button>";

/// `ai/areas/LairOfAntharas/Tarr`.
pub struct Tarr;

impl QuestScript for Tarr {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Tarr"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/LairOfAntharas/Tarr"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TARR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TARR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TARR]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let bridge = if crate::game_loop::space::zones::in_zone(ctx.world, ctx.npc, ZoneKind::Peace)
        {
            TARR_BRIDGE
        } else {
            ""
        };
        Some(ctx.get_htm("34161.htm").replace("%bridge%", bridge))
    }
}

const KARIM: i32 = 25913;
const KARIM_LOCATIONS: [(i32, i32, i32); 4] = [
    (144801, 114629, -3717),
    (147294, 116274, -3712),
    (148694, 115718, -3724),
    (147470, 112505, -3724),
];
/// `NpcStringId.ANTHARAS_ADEPT_KARIM_HAS_APPEARED`.
const KARIM_APPEARED: i32 = 1_804_036;
const DAY_MS: u64 = 86_400_000;
const SPAWN: &str = "KARIM_SPAWN";
const DESPAWN: &str = "KARIM_DESPAWN";

/// `TimeUtil.getNextTime(hour, minute)` as a delay from `now` (UTC here,
/// the JVM's zone in Java): today's time, or tomorrow's once it has passed.
fn delay_to_next(now: i64, hour: i64, minute: i64) -> u64 {
    let day = DAY_MS as i64;
    let mut at = now - now.rem_euclid(day) + (hour * 3600 + minute * 60) * 1000;
    if at < now {
        at += day;
    }
    (at - now).max(0) as u64
}

/// `ai/areas/LairOfAntharas/Karim`.
///
/// Java quirks kept:
/// - The spawn and the despawn run on their own daily beats from boot; a
///   Karim killed before 19:20 is simply not there to remove.
/// - The despawn removes the last Karim spawned; here every live Karim, which
///   is the same while no other source spawns him (none does).
/// - The kill registration does nothing.
pub struct Karim;

impl QuestScript for Karim {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Karim"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/LairOfAntharas"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KARIM]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        let now = ctx.world.now_millis();
        ctx.add_timer(SPAWN, delay_to_next(now, 18, 50), 0, 0);
        ctx.add_timer(DESPAWN, delay_to_next(now, 19, 20), 0, 0);
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            SPAWN => {
                ctx.add_timer(SPAWN, DAY_MS, 0, 0);
                let (x, y, z) = KARIM_LOCATIONS[ctx.roll(KARIM_LOCATIONS.len() as i32) as usize];
                ctx.add_spawn(KARIM, (x, y, z, 0), false, 0, 0);
                let zone = ctx
                    .world
                    .data
                    .zone_data
                    .zones
                    .iter()
                    .find(|z| z.name == "antharas_lair")
                    .map(|z| z.id);
                if let Some(zone) = zone {
                    let world = &*ctx.world;
                    for pkt in [
                        sp::ex_show_screen_message_npc_string(KARIM_APPEARED, 2, 5000, &[]),
                        sp::ex_show_screen_message("Karim has spawned!", 2, 5000),
                        sp::play_sound("BS02_A"),
                    ] {
                        crate::game_loop::space::zones::broadcast_to_zone(world, zone, &pkt);
                    }
                }
            }
            DESPAWN => {
                ctx.add_timer(DESPAWN, DAY_MS, 0, 0);
                let live = ctx.world.npcs_with_id(KARIM).to_vec();
                for npc in live {
                    ctx.delete_npc_of(npc);
                }
            }
            _ => {}
        }
    }
}
