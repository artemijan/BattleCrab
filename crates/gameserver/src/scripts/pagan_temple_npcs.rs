//! Ports of `instances/PaganTemple/EliNpc/PaganTempleEliNpc.java` and
//! `JulNpc/PaganTempleJulNpc.java` — the Pagan Temple's (1021) Supreme Seer
//! Eli, who teleports through the temple and, once Andreas is up, to Triol's
//! altar while a Triol Revelation stands; and Jul's page.
//!
//! Java quirks kept:
//! - Option 2, an option past 5, or a bare `TELEPORT_ME_TO` ejects the player
//!   from the temple; an unparsable or negative one throws, so nothing.
//! - Eli's fee is taken from the inventory with no message, at
//!   `adena >= fee` (Kelbim's devices want more than the fee).
//! - A Triol Revelation serves ten altar trips, then goes; the ten are
//!   counted across all of them, and the temple's closing resets the count.
//! - `isAvailableToEnter` is always true, so the `-no` pages never show.

use super::pagan_temple_manager::{
    ANDREAS_BOSS, INSTANCE_TEMPLATE_ID, VARIABLE_PLAYERS_FIGHT_LIST,
    VARIABLE_TRIOLS_REVALATION_USES,
};
use crate::data::item_data::ADENA_ID;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const ELI_NPC_ID: i32 = 34379;
const JUL_NPC_ID: i32 = 34382;
const TRIOLS_REVALATION: i32 = 15993;

/// Eli's stops: fee and spot. Index 2 is the altar request, not a stop.
const TELEPORT_LOCATIONS: [(i64, Option<(i32, i32, i32)>); 6] = [
    (0, Some((-16352, -43522, -10729))),
    (500_000, Some((-16385, -49975, -10921))),
    (i64::MAX, None),
    (1_500_000, Some((-16387, -52229, -10607))),
    (1_000_000, Some((-18006, -50719, -11017))),
    (1_000_000, Some((-14795, -50695, -11017))),
];

/// The player's instance when it is the temple.
fn temple_of(ctx: &QuestCtx) -> Option<i32> {
    let instance_id = ctx.player_instance();
    (ctx.instance_template(instance_id) == INSTANCE_TEMPLATE_ID).then_some(instance_id)
}

pub struct PaganTempleEliNpc;

impl PaganTempleEliNpc {
    /// `handleTeleportAction`.
    fn teleport(ctx: &mut QuestCtx, instance_id: i32, event: &str) -> Option<String> {
        let index = if event.len() == "TELEPORT_ME_TO".len() {
            -1
        } else {
            event
                .get("TELEPORT_ME_TO".len() + 1..)?
                .parse::<i32>()
                .ok()?
        };
        let index = if index == -1 || index >= TELEPORT_LOCATIONS.len() as i32 {
            -1
        } else {
            index
        };
        if index == -1 || index == 2 {
            let player = ctx.player;
            ctx.eject_player(instance_id, player);
            return None;
        }
        // `TELEPORT_LOCATIONS.get(-n)` throws.
        let index = usize::try_from(index).ok()?;
        if index >= 3 && ctx.instance_status(instance_id) < ANDREAS_BOSS {
            return Some(format!("{ELI_NPC_ID}-altar-no-time.htm"));
        }
        if index >= 3 {
            if !Self::use_triols_revalation(ctx, instance_id) {
                return Some(format!("{ELI_NPC_ID}-altar-no-time.htm"));
            }
            if !Self::teleport_by_id(ctx, index) {
                return Some(format!("{ELI_NPC_ID}-no-adena.htm"));
            }
            let mut fighters = ctx.instance_int_list(instance_id, VARIABLE_PLAYERS_FIGHT_LIST);
            if !fighters.contains(&ctx.player) {
                fighters.push(ctx.player);
            }
            ctx.set_instance_int_list(instance_id, VARIABLE_PLAYERS_FIGHT_LIST, fighters);
        } else if !Self::teleport_by_id(ctx, index) {
            return Some(format!("{ELI_NPC_ID}-no-adena.htm"));
        }
        None
    }

    /// `teleportById`: free stops, or the fee taken silently.
    fn teleport_by_id(ctx: &mut QuestCtx, index: usize) -> bool {
        let (fee, loc) = TELEPORT_LOCATIONS[index];
        let paid = fee <= 0
            || (crate::game_loop::character::inventory::adena(ctx.world, ctx.player) >= fee
                && crate::game_loop::character::inventory::destroy_item_by_item_id(
                    ctx.world,
                    ctx.client_id,
                    ctx.player,
                    ADENA_ID,
                    fee,
                    false,
                ));
        if !paid {
            return false;
        }
        if let Some((x, y, z)) = loc {
            ctx.teleport_to(x, y, z);
        }
        true
    }

    /// `checkAndDecreaseTriolsRevalation`: an altar trip needs a Revelation
    /// standing; the tenth use takes one away.
    fn use_triols_revalation(ctx: &mut QuestCtx, instance_id: i32) -> bool {
        let Some(revalation) = ctx.instance_npc(instance_id, TRIOLS_REVALATION) else {
            return false;
        };
        let uses = ctx.instance_param(instance_id, VARIABLE_TRIOLS_REVALATION_USES) + 1;
        ctx.set_instance_param(instance_id, VARIABLE_TRIOLS_REVALATION_USES, uses);
        if uses >= 10 {
            let group = ctx.npc_script_value_of(revalation);
            if group > 0 {
                ctx.despawn_instance_group(instance_id, &format!("TRIOLS_REVALATION_{group}"));
            } else {
                ctx.delete_npc_of(revalation);
            }
            ctx.set_instance_param(instance_id, VARIABLE_TRIOLS_REVALATION_USES, 0);
        }
        true
    }
}

impl QuestScript for PaganTempleEliNpc {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleEliNpc"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple/EliNpc"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ELI_NPC_ID]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ELI_NPC_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let instance_id = temple_of(ctx)?;
        if ctx.npc == 0 {
            return None;
        }
        if event.starts_with("TALK") {
            let index = if event.len() <= "TALK".len() {
                0
            } else {
                event.get("TALK".len() + 1..)?.parse::<i32>().ok()?
            };
            return Some(if index == 1 {
                format!("{ELI_NPC_ID}-info.htm")
            } else {
                format!("{ELI_NPC_ID}.htm")
            });
        }
        if event.starts_with("TELEPORT_ME_TO") {
            return Self::teleport(ctx, instance_id, event);
        }
        if event.eq_ignore_ascii_case("ALTAR_REQUEST") {
            let page = if ctx.instance_status(instance_id) >= ANDREAS_BOSS {
                "altar-select"
            } else {
                "altar-no-time"
            };
            return Some(format!("{ELI_NPC_ID}-{page}.htm"));
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance_id = temple_of(ctx)?;
        let fought = ctx
            .instance_int_list(instance_id, VARIABLE_PLAYERS_FIGHT_LIST)
            .contains(&ctx.player);
        Some(if fought {
            format!("{ELI_NPC_ID}-ex.htm")
        } else {
            format!("{ELI_NPC_ID}.htm")
        })
    }
}

pub struct PaganTempleJulNpc;

impl QuestScript for PaganTempleJulNpc {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "PaganTempleJulNpc"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PaganTemple/JulNpc"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JUL_NPC_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        temple_of(ctx)?;
        Some(format!("{JUL_NPC_ID}.htm"))
    }
}
