//! Ancient Arcan City — port of
//! `ai/areas/AncientCityArcan/AncientArcanCity.java`: the ceremony held there
//! every other half hour, and the scene at one's first visit. The waterfall
//! that leads to the city is in `scripts/instances/tainted_dimension.rs`.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::introduce_npc;
use crate::game_loop::npc::spawn_scripts::{despawn_group, spawn_group};
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::space::zones::players_in_zone;
use crate::game_loop::world::World;
use network::enter_world::event_trigger;
use network::server_packets::{earthquake, ex_show_screen_message_npc_string_effect};

const NAME: &str = "AncientArcanCity";
const CEREMONIAL_CAT: i32 = 33093;
const CITY: i32 = 23600;
const CEREMONY: &str = "ArcanCeremony";
const HALF_AN_HOUR_MS: u64 = 1_800_000;
/// What the city shows while all is quiet, and during the ceremony.
const QUIET: i32 = 262_001;
const DARK: i32 = 262_003;
const THE_GROUND_SHAKES: i32 = 8_888_106;
const SI_ARKAN_ENTER: i32 = 104;
const SCENE_TO_COME: &str = "ANCIENT_ARCAN_CITY_SCENE";

pub(crate) fn start(world: &mut World) {
    timers::add(world, NAME, "CHANGE_STATE", HALF_AN_HOUR_MS, 0, 0, true);
}

fn show_lights(world: &World, player: i32) {
    let dark = world.arcan_ceremony;
    send_to_player(world, player, event_trigger(QUIET, !dark));
    send_to_player(world, player, event_trigger(DARK, dark));
}

pub struct AncientArcanCity;

impl QuestScript for AncientArcanCity {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/AncientCityArcan"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[CEREMONIAL_CAT]
    }

    fn enter_zone_ids(&self) -> &[i32] {
        &[CITY]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_no_random_animation(ctx.npc);
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        let player = ctx.player;
        if player == 0 {
            return;
        }
        show_lights(ctx.world, player);
        if ctx.player_var(SCENE_TO_COME).is_none_or(|v| v != "false") {
            ctx.set_player_var(SCENE_TO_COME, "false");
            ctx.play_movie(player, SI_ARKAN_ENTER);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "SOCIAL_ACTION" {
            for cat in ctx.world.npcs_with_id(CEREMONIAL_CAT).to_vec() {
                ctx.npc_social_action(cat, 2);
            }
            return;
        }
        let begins = !ctx.world.arcan_ceremony;
        ctx.world.arcan_ceremony = begins;
        for player in players_in_zone(ctx.world, CITY) {
            show_lights(ctx.world, player);
            if begins {
                // `showOnScreenMsg(…, TOP_CENTER, 5000, true)`: with the effect.
                let line =
                    ex_show_screen_message_npc_string_effect(THE_GROUND_SHAKES, 2, 5000, true, &[]);
                send_to_player(ctx.world, player, line);
                send_to_player(ctx.world, player, earthquake(207_088, 88_720, -1128, 10, 5));
            }
        }
        let spawns = &ctx.world.data.spawn_data.spawns;
        let Some((spawn, group)) = spawns.iter().enumerate().find_map(|(i, s)| {
            let mut groups = s.groups.iter();
            let group = groups.position(|g| g.name.as_deref() == Some(CEREMONY));
            group.map(|g| (i, g))
        }) else {
            return;
        };
        if begins {
            for oid in spawn_group(ctx.world, spawn, group) {
                introduce_npc(ctx.world, oid);
            }
            ctx.add_repeating_timer("SOCIAL_ACTION", 4500, 0, 0);
        } else {
            ctx.cancel_timer("SOCIAL_ACTION", 0, 0);
            despawn_group(ctx.world, spawn, group);
        }
    }
}
