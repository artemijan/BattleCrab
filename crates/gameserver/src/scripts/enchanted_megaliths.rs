//! The Enchanted Megaliths of Hellbound — port of
//! `ai/areas/HellboundIsland/BelethsMagicCircle/EnchantedMegaliths.java`.
//! Three hundred monsters killed take Beleth's magic circle a stage further:
//! the guards, the guards of an abnormal circle (whom 10456 asks for), and
//! those who come at the third.
//!
//! F257: until somebody came to Hellbound after a server start, the monsters
//! of the first and of the third stage stood there together. From the third
//! stage to the first, the lights of the second were left as they were.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::introduce_npc;
use crate::game_loop::npc::spawn_scripts::{despawn_group, spawn_group};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::zones::players_in_zone;
use crate::game_loop::upkeep::global_vars;
use crate::network::enter_world::event_trigger;
use crate::network::server_packets::earthquake;
use crate::world::World;

const MONSTERS: [i32; 17] = [
    19574, 23354, 23355, 23356, 23357, 23358, 23360, 23361, 23362, 23363, 23364, 23365, 23367,
    23368, 23370, 23372, 23373,
];
const HELLBOUND: i32 = 40101;
const STAGE: &str = "HB_MegalithStage";
const KILLS: u32 = 300;
const GUARDS: &str = "enchanted_megaliths_stage_1";
const THIRD_STAGE: &str = "enchanted_megaliths_stage_3";
const ABNORMAL_MAGIC_CIRCLE: i32 = 1_802_416;
/// The lights of the first stage; those of the next two are 2 and 4 further.
const LIGHTS: [i32; 6] = [
    19_250_032, 19_250_014, 19_250_020, 19_250_026, 19_250_002, 19_250_008,
];

fn stage(world: &World) -> i32 {
    global_vars::get_i64(world, STAGE, 1).clamp(1, 3) as i32
}

/// Whether those of the spawn template `name` have their place at this stage.
pub(crate) fn may_stand(world: &World, name: Option<&str>) -> bool {
    match name {
        Some(GUARDS) => stage(world) < 3,
        Some(THIRD_STAGE) => stage(world) == 3,
        _ => true,
    }
}

fn show_lights(world: &World, player: i32) {
    let now = stage(world);
    for of in 1..=3 {
        for light in LIGHTS {
            let pkt = event_trigger(light + 2 * (of - 1), of == now);
            send_to_player(world, player, pkt);
        }
    }
}

/// Everyone whose place is not here any more goes, and the others come anew.
fn change_guard(world: &mut World) {
    for name in [GUARDS, THIRD_STAGE] {
        let spawns = &world.data.spawn_data.spawns;
        let Some(idx) = spawns.iter().position(|s| s.name.as_deref() == Some(name)) else {
            continue;
        };
        for group in 0..spawns[idx].groups.len() {
            despawn_group(world, idx, group);
            if may_stand(world, Some(name)) {
                for oid in spawn_group(world, idx, group) {
                    introduce_npc(world, oid);
                }
            }
        }
    }
}

/// Once the global variables are known.
pub(crate) fn start(world: &mut World) {
    change_guard(world);
}

pub struct EnchantedMegaliths;

impl QuestScript for EnchantedMegaliths {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "EnchantedMegaliths"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/HellboundIsland/BelethsMagicCircle"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn spawn_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn enter_zone_ids(&self) -> &[i32] {
        &[HELLBOUND]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player != 0 {
            show_lights(ctx.world, ctx.player);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        if stage(ctx.world) != 2 {
            return;
        }
        let spawn = ctx
            .world
            .objects
            .get_component::<crate::model::npc::Npc>(&ctx.npc)
            .and_then(|n| ctx.world.data.spawn_data.spawns.get(n.spawn_ref.0));
        if spawn.is_some_and(|s| s.name.as_deref() == Some(GUARDS)) {
            let title = Some("Abnormal Magic Circle".to_string());
            ctx.npc_set_strings(ctx.npc, 0, ABNORMAL_MAGIC_CIRCLE, title);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.world.megalith_kills += 1;
        if !ctx.has_timer("CHECK_STATUS", 0, 0) {
            ctx.add_timer("CHECK_STATUS", 60_000, 0, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        if ctx.world.megalith_kills <= KILLS {
            return;
        }
        ctx.world.megalith_kills = 0;
        let next = stage(ctx.world) % 3 + 1;
        global_vars::set(ctx.world, STAGE, next);
        tracing::info!("[Hellbound] - Enchanted Megaliths stage: {next}");
        for player in players_in_zone(ctx.world, HELLBOUND) {
            show_lights(ctx.world, player);
            if let Some(at) = maybe_position(ctx.world, player) {
                send_to_player(ctx.world, player, earthquake(at.x, at.y, at.z, 40, 7));
            }
        }
        change_guard(ctx.world);
    }
}
