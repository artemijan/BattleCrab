//! The cannons before Spezion's Headstone — port of
//! `dist/game/data/scripts/ai/bosses/Spezion/Cannon/Cannon.java` and
//! `PresentSpezion.java`.
//!
//! A Giant Cannonball, which the prison's phantoms and escorts drop one time
//! in ten, makes a cannon cast its light. The phantoms near the light turn
//! into escorts for twenty seconds; one slain in that time leaves the memory
//! fragments that open the Prison of Darkness.

use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const CANNONS: [i32; 4] = [32939, 32940, 32941, 32942];
const LIGHT: i32 = 32943;
const CANNON_BLAST: (i32, i32) = (14175, 1);
const CANNONBALL: i32 = 17611;
const MEMORY_FRAGMENT: i32 = 17612;
const FRIGHTENING_MEMORY_FRAGMENT: i32 = 17613;
/// The phantoms and the escorts the light makes of them.
const PHANTOMS: [i32; 3] = [22965, 22966, 22967];
const PHANTOM_TO_ESCORT: i32 = 14;

const RECHARGED: &str = "CANNON_RECHARGE";
const LIGHT_CHECK: &str = "LIGHT_CHECK";
const COUNTDOWN: &str = "COUTDOWN";
/// The seconds an escort the light made has left.
const SECONDS: &str = "COUNTDOWN_TIME";

pub struct Cannon;

fn set_title(ctx: &mut QuestCtx, npc: i32, title: String) {
    ctx.set_npc_title(npc, title);
    ctx.npc_broadcast_info(npc);
}

impl QuestScript for Cannon {
    fn id(&self) -> i32 {
        // An AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "Cannon"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Spezion/Cannon"
    }
    fn start_npcs(&self) -> &[i32] {
        &CANNONS
    }
    fn talk_npcs(&self) -> &[i32] {
        &CANNONS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &CANNONS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &CANNONS
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &CANNONS
    }
    fn kill_npcs(&self) -> &[i32] {
        &[22965, 22966, 22967, 22979, 22980, 22981]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("cannon.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "useCannonBall" || !CANNONS.contains(&ctx.npc_id) {
            return None;
        }
        if ctx.npc_script_value() == 0 {
            return Some("cannon-recharge.html".to_string());
        }
        if !ctx.take_items(CANNONBALL, 1) {
            return Some("cannon-noItem.html".to_string());
        }
        let npc = ctx.npc;
        ctx.set_npc_script_value(0);
        set_title(ctx, npc, "Cannon is loading".to_string());
        ctx.npc_do_cast(npc, npc, CANNON_BLAST);
        ctx.add_timer(RECHARGED, 300_000, npc, 0);
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_timer(RECHARGED, 1000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            RECHARGED => {
                ctx.set_npc_script_value(1);
                set_title(ctx, npc, "Empty Cannon".to_string());
            }
            LIGHT_CHECK => {
                for phantom in ctx.visible_npcs(npc, Some(1000)) {
                    let Some(id) = npc_id_of(ctx.world, phantom).filter(|i| PHANTOMS.contains(i))
                    else {
                        continue;
                    };
                    let Some(at) = ctx.npc_location(phantom) else {
                        continue;
                    };
                    if ctx.is_oid_dead(phantom) {
                        continue;
                    }
                    if let Some(escort) = ctx.add_spawn(id + PHANTOM_TO_ESCORT, at, false, 0, 0) {
                        ctx.set_npc_var_int_of(escort, SECONDS, 21);
                        ctx.add_timer(COUNTDOWN, 100, escort, 0);
                    }
                    ctx.delete_npc_of(phantom);
                }
            }
            COUNTDOWN if !ctx.is_oid_dead(npc) => {
                let seconds = ctx.npc_var_int(SECONDS) - 1;
                if seconds == 0 {
                    ctx.delete_npc();
                    return;
                }
                set_title(ctx, npc, seconds.to_string());
                ctx.set_npc_var_int(SECONDS, seconds);
                ctx.add_timer(COUNTDOWN, 1000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let npc = ctx.npc;
        if skill_id != CANNON_BLAST.0 {
            return;
        }
        let Some((x, y, z, _)) = ctx.npc_location(npc) else {
            return;
        };
        let quake = crate::network::server_packets::earthquake(x, y, z, 10, 5);
        crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &quake);
        let param = |name: &str| ctx.npc_param_int(npc, name, 0);
        let (trigger, light) = (
            param("TRIGGER_ID"),
            (
                param("LIGHT_ZONE_POS_X"),
                param("LIGHT_ZONE_POS_Y"),
                param("LIGHT_ZONE_POS_Z"),
                0,
            ),
        );
        ctx.npc_broadcast_event_trigger(npc, trigger, true);
        if let Some(light) = ctx.add_spawn(LIGHT, light, false, 10_000, 0) {
            ctx.add_timer(LIGHT_CHECK, 500, light, 0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_var_int(SECONDS) > 0 {
            ctx.drop_item_from_npc(MEMORY_FRAGMENT, 1);
            ctx.drop_item_from_npc(FRIGHTENING_MEMORY_FRAGMENT, 1);
        } else if ctx.roll(10) < 1 {
            ctx.drop_item_from_npc(CANNONBALL, 1);
        }
    }
}

/// Spezion as he is seen from the Headstone.
pub struct PresentSpezion;

impl QuestScript for PresentSpezion {
    fn id(&self) -> i32 {
        // An AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "PresentSpezion"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Spezion"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[32948]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_set_display_effect(ctx.npc, 2);
    }
}
