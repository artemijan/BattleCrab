//! Port of `instances/KelbimFortress/KelbimFortressNpcAction.java` — Kelbim's
//! Fortress talkers: Grocer Monin (34377) and the two Castle Teleport Devices.
//! 18828 sends the player around the fortress for adena, and once Kelbim is
//! in his second form to the roof; 18829 sends them to the roof for a fee
//! that grows with each Teleport Overload level.
//!
//! Java quirks kept:
//! - An unknown `TELEPORT_ME_TO` option, or a roof teleport before the second
//!   form, ejects the player from the fortress.
//! - The overload fee table stops at level 40, so from Teleport Overload 41
//!   on Java throws and nothing happens.

use super::kelbim_fortress_manager::{INSTANCE_TEMPLATE_ID, KELBIM_SECOND};
use crate::data::item_data::ADENA_ID;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const GROCER_MONIN: i32 = 34377;
const DEVICE_COURTYARD: i32 = 18828;
const DEVICE_ROOF: i32 = 18829;
const NPCS: &[i32] = &[GROCER_MONIN, DEVICE_COURTYARD, DEVICE_ROOF];

/// Teleport Overload.
const OVERLOAD_SKILL_ID: i32 = 48690;

/// 18828's fortress stops: fee and spot.
const TELEPORT_LOCATIONS_18828: [(i64, (i32, i32, i32)); 3] = [
    (100_000, (-44440, 45816, -1574)),
    (200_000, (-52264, 47672, -1578)),
    (500_000, (-55069, 52357, -2164)),
];
/// The roof.
const TELEPORT_LOCATIONS_18829: [(i32, i32, i32); 3] = [
    (-54707, 60038, -269),
    (-55374, 59126, -269),
    (-56814, 59018, -269),
];

pub struct KelbimFortressNpcAction;

/// `ON_ACTION_DIALOGUE`'s open page. Its closed one (`-no`) is for a player
/// `isAvailableToEnter` refuses, which it never does.
fn action_dialogue(npc_id: i32) -> &'static str {
    match npc_id {
        GROCER_MONIN => "34377.htm",
        DEVICE_COURTYARD => "18828.htm",
        _ => "18829.htm",
    }
}

/// `ON_KELBIM_STATUS`: the devices' ordinary page and the second-form one.
fn kelbim_status(npc_id: i32) -> Option<(&'static str, &'static str)> {
    match npc_id {
        DEVICE_COURTYARD => Some(("18828.htm", "18828-ex.htm")),
        DEVICE_ROOF => Some(("18829.htm", "18829-ex.htm")),
        _ => None,
    }
}

/// `OVERLOAD_FEE_ON_TELEPORT`: free at level 0, then 2,500,000 plus 150,000
/// a level, up to level 40.
fn overload_fee(level: i32) -> Option<i64> {
    if !(0..=40).contains(&level) {
        return None;
    }
    let base = if level == 0 { 0 } else { 2_500_000 };
    Some(base + (10_000_000 - 2_500_000) / 50 * i64::from(level))
}

/// `AVAILABLE_OPTIONS_TO_TELEPORT`, -1 for anything else.
fn option(event: &str) -> i32 {
    match event {
        "TELEPORT_ME_TO 0" => 0,
        "TELEPORT_ME_TO 1" => 1,
        "TELEPORT_ME_TO 2" => 2,
        "TELEPORT_ME_TO 3" => 3,
        "TELEPORT_ME_TO 4" => 4,
        "TELEPORT_ME_TO 5" => 5,
        _ => -1,
    }
}

/// `player.reduceAdena(FEE, count, npc, true)` behind `getAdena() > count`.
fn pay(ctx: &mut QuestCtx, fee: i64) -> bool {
    let adena = crate::game_loop::character::inventory::adena(ctx.world, ctx.player);
    adena > fee && (fee <= 0 || ctx.take_items(ADENA_ID, fee))
}

/// `world.ejectPlayer(player)` and the device's ordinary page.
fn eject(ctx: &mut QuestCtx, instance_id: i32) -> Option<String> {
    let player = ctx.player;
    ctx.eject_player(instance_id, player);
    kelbim_status(ctx.npc_id).map(|(page, _)| page.to_string())
}

/// `handle18829`: the roof, for the overload fee.
fn teleport_to_roof(ctx: &mut QuestCtx, instance_id: i32, id: i32) -> Option<String> {
    if id == -1 || ctx.instance_status(instance_id) < KELBIM_SECOND {
        return eject(ctx, instance_id);
    }
    let level = ctx.buff_level(ctx.player, OVERLOAD_SKILL_ID).unwrap_or(0);
    let fee = overload_fee(level)?;
    if pay(ctx, fee) {
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.apply_skill_effects(OVERLOAD_SKILL_ID, (level + 1).min(50), npc, player);
        let (x, y, z) = TELEPORT_LOCATIONS_18829[id as usize];
        ctx.teleport_to(x, y, z);
    }
    None
}

impl QuestScript for KelbimFortressNpcAction {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "KelbimFortressNpcAction"
    }
    fn html_dir(&self) -> &'static str {
        "instances/KelbimFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DEVICE_COURTYARD, DEVICE_ROOF]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let instance_id = ctx.player_instance();
        if ctx.npc == 0 || ctx.instance_template(instance_id) != INSTANCE_TEMPLATE_ID {
            return None;
        }
        let mut id = option(event);
        let teleport = event.starts_with("TELEPORT_ME_TO");
        if ctx.npc_id == DEVICE_COURTYARD && teleport {
            // `handle18828`.
            if id == -1 || (id >= 3 && ctx.instance_status(instance_id) < KELBIM_SECOND) {
                return eject(ctx, instance_id);
            }
            if id >= 3 {
                id -= 3;
                return teleport_to_roof(ctx, instance_id, id);
            }
            let (fee, (x, y, z)) = TELEPORT_LOCATIONS_18828[id as usize];
            if pay(ctx, fee) {
                ctx.teleport_to(x, y, z);
            }
            return None;
        }
        if ctx.npc_id == DEVICE_ROOF && teleport {
            return teleport_to_roof(ctx, instance_id, id);
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let instance_id = ctx.player_instance();
        if ctx.instance_template(instance_id) != INSTANCE_TEMPLATE_ID {
            return None;
        }
        if ctx.instance_status(instance_id) >= KELBIM_SECOND
            && let Some((_, second)) = kelbim_status(ctx.npc_id)
        {
            return Some(second.to_string());
        }
        Some(action_dialogue(ctx.npc_id).to_string())
    }
}
