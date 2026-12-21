//! Camille in the Messiah Castle's inner fort (instance template 266) — port
//! of Fafurion's `ai/bosses/Camille/Camille.java`, which Salvation lacks
//! although Erda's own page (34319.htm) offers the way in. Mamut opens the
//! two doors, Isburg brings the Transmission Unit that takes the raid up, and
//! Camille's death ends the instance; quest 10883 counts her.
//!
//! Fafurion plays its ending film (125) at her death; Salvation's client has
//! no such film, so none is played.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const TEMPLATE_ID: i32 = 266;

const CAMILLE: i32 = 26236;
const MAMUT: i32 = 26243;
const ISBURG: i32 = 26244;
const TRANSMISSION_UNIT: i32 = 34324;
const ERDA: i32 = 34319;

const ENTER_AT: (i32, i32, i32) = (-245_768, 147_832, 4662);
const CAMILLE_AT: (i32, i32, i32) = (-245_752, 150_392, 11_845);
const DOORS: [&str; 2] = ["firstDoorId", "secondDoorId"];

pub struct Camille;

/// `world.getPlayers().forEach(p -> p.teleToLocation(loc))`, then every door
/// of the instance shut.
fn move_all(ctx: &mut QuestCtx, world: i32, (x, y, z): (i32, i32, i32)) {
    for player in ctx.instance_players(world) {
        crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
    }
    for key in DOORS {
        let door = ctx.instance_template_int(world, key);
        ctx.open_close_instance_door(world, door, false);
    }
}

impl QuestScript for Camille {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Camille"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Camille"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ERDA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ERDA, TRANSMISSION_UNIT]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[TRANSMISSION_UNIT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CAMILLE, MAMUT, ISBURG]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34324.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "enterInstance" => {
                ctx.enter_instance(TEMPLATE_ID);
                let world = ctx.player_instance();
                if ctx.instance_template(world) == TEMPLATE_ID {
                    move_all(ctx, world, ENTER_AT);
                }
            }
            "teleup" if ctx.npc_id == TRANSMISSION_UNIT => {
                let world = ctx.npc_instance();
                if ctx.instance_template(world) == TEMPLATE_ID {
                    move_all(ctx, world, CAMILLE_AT);
                }
            }
            _ => {}
        }
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match ctx.npc_id {
            MAMUT => {
                for key in DOORS {
                    let door = ctx.instance_template_int(world, key);
                    ctx.open_close_instance_door(world, door, true);
                }
                ctx.instance_set_reenter_time(world);
            }
            ISBURG => {
                ctx.spawn_instance_group(world, "teleport");
                ctx.instance_set_reenter_time(world);
            }
            CAMILLE => {
                let minutes = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(world, minutes);
            }
            _ => {}
        }
    }
}
