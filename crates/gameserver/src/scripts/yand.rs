//! `ai/others/Subjugation/Yand/Yand` — Yand at the Morgos Military Base:
//! one free entry into the central barracks, then the escape scroll shop.
//!
//! Java quirk kept: the free entry is marked in the character's variables,
//! but the daily reset clears the account's, so a character's free entry
//! never comes back.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::world::World;

const YAND: i32 = 34327;
const MORGOS_MILITARY_SCROLL_MS: i32 = 90318605;
const TELEPORT_LOC: (i32, i32, i32) = (146915, -82589, -5128);
const MORGOS_MILITARY_FREE_VAR: &str = "MORGOS_MILITARY_FREE";

pub struct Yand;

impl QuestScript for Yand {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Yand"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/Subjugation/Yand"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[YAND]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[YAND]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34327.html".into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "GoToInsideMorgos" => {
                if ctx.player_var_int(MORGOS_MILITARY_FREE_VAR, 1) == 0 {
                    return Some("34327-01.html".into());
                }
                let (x, y, z) = TELEPORT_LOC;
                ctx.teleport_to(x, y, z);
                ctx.set_player_var_int(MORGOS_MILITARY_FREE_VAR, 0);
            }
            "BuyScrollMorgos" => {
                crate::game_loop::commerce::multisell::separate_and_send(
                    ctx.world,
                    ctx.client_id,
                    ctx.player,
                    None,
                    MORGOS_MILITARY_SCROLL_MS,
                    false,
                );
            }
            _ => {}
        }
        None
    }
}

/// `onDailyReset`: the account variable, from every account's rows (Java
/// spares the online accounts' rows) and from the online characters.
pub(crate) fn on_daily_reset(world: &mut World) {
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteAccountVarsWithPrefix {
            prefix: MORGOS_MILITARY_FREE_VAR.to_string(),
        });
    let mut held = Vec::new();
    world.objects.for_each_mut::<(
        &crate::model::Player,
        &crate::model::components::player::AccountVariables,
    )>(|(p, vars)| {
        if vars.0.contains_key(MORGOS_MILITARY_FREE_VAR) {
            held.push(p.object_id);
        }
    });
    for oid in held {
        crate::game_loop::helpers::unset_account_var(world, oid, MORGOS_MILITARY_FREE_VAR);
    }
}
