//! `ai/areas/LandsOfShadow/LandsOfShadow`: the five Saplings of the Lands
//! of Shadow.
//!
//! - Each of the five spots (`LandsOfShadow_1`..`_5`) counts the kills of
//!   its monsters (22913-22916) by High Elf players standing in it, while
//!   its Mother Tree's Light is off.
//! - The 50th such kill brings the Mother Tree out a second later: the
//!   `MotherTreeN` spawn replaces `SaplingN`, and the spot's effect zone
//!   (`LandsOfShadow_Effect_N`, Mother Tree's Light 48914) turns on.
//! - Thirty minutes later the Sapling is back, the light is off and the
//!   count starts again from zero.
//!
//! Java quirks kept:
//! - The count is not reset when the Mother Tree comes, only when it goes.
//! - The spots are tried in order; a killer standing where two overlap only
//!   counts for the first.
//!
//! Not kept: Java listens for entry into the five script zones with an empty
//! `onEnterZone`; nothing listens here, which is the same.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MONSTERS: [i32; 4] = [22913, 22914, 22915, 22916];
const SPOTS: usize = 5;
const KILLS_TO_SPAWN: i32 = 50;
const SPAWN_DELAY_MS: u64 = 1000;
const MOTHER_TREE_MS: u64 = 1_800_000;
const HIGH_ELF: &str = "HIGH_ELF_ALL_CLASS";

/// The script's `KILL_COUNTER_1`..`_5`.
#[derive(Default)]
pub struct LandsOfShadowState {
    pub kill_counters: [i32; SPOTS],
}

fn zone_name(spot: usize) -> String {
    format!("LandsOfShadow_{}", spot + 1)
}

fn buff_zone_name(spot: usize) -> String {
    format!("LandsOfShadow_Effect_{}", spot + 1)
}

/// `ZoneType.isEnabled()` by name; an unknown zone counts as off.
fn buff_zone_enabled(ctx: &QuestCtx, spot: usize) -> bool {
    let name = buff_zone_name(spot);
    ctx.world
        .data
        .zone_data
        .zones
        .iter()
        .position(|z| z.name == name)
        .is_some_and(|idx| crate::game_loop::space::zones::zone_enabled(ctx.world, idx))
}

fn killer_in_spot(ctx: &QuestCtx, spot: usize) -> bool {
    let name = zone_name(spot);
    ctx.world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == name)
        .is_some_and(|zone| crate::game_loop::helpers::in_zone(ctx.world, ctx.player, zone))
}

/// `spawnN` / `despawnN`: the Mother Tree and the light on, or the Sapling
/// back and the light off.
fn set_mother_tree(ctx: &mut QuestCtx, spot: usize, out: bool) {
    use crate::game_loop::npc::spawn_scripts::{despawn_template_named, spawn_template_named};
    let (tree, sapling) = (
        format!("MotherTree{}", spot + 1),
        format!("Sapling{}", spot + 1),
    );
    if !out {
        ctx.world.lands_of_shadow.kill_counters[spot] = 0;
    }
    crate::game_loop::space::zones::set_zone_enabled_by_name(ctx.world, &buff_zone_name(spot), out);
    if out {
        spawn_template_named(ctx.world, &tree);
        despawn_template_named(ctx.world, &sapling);
        let event = format!("despawn{}", spot + 1);
        if !ctx.has_timer(&event, 0, 0) {
            ctx.add_timer(&event, MOTHER_TREE_MS, 0, 0);
        }
    } else {
        despawn_template_named(ctx.world, &tree);
        spawn_template_named(ctx.world, &sapling);
    }
}

pub struct LandsOfShadow;

impl QuestScript for LandsOfShadow {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LandsOfShadow"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/LandsOfShadow"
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
    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        for spot in 0..SPOTS {
            if event == format!("spawn{}", spot + 1) {
                set_mother_tree(ctx, spot, true);
            } else if event == format!("despawn{}", spot + 1) {
                set_mother_tree(ctx, spot, false);
            }
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_in_category(HIGH_ELF) {
            return;
        }
        let Some(spot) = (0..SPOTS).find(|&spot| killer_in_spot(ctx, spot)) else {
            return;
        };
        if buff_zone_enabled(ctx, spot) {
            return;
        }
        let counter = &mut ctx.world.lands_of_shadow.kill_counters[spot];
        *counter += 1;
        if *counter >= KILLS_TO_SPAWN {
            let event = format!("spawn{}", spot + 1);
            if !ctx.has_timer(&event, 0, 0) {
                ctx.add_timer(&event, SPAWN_DELAY_MS, 0, 0);
            }
        }
    }
}
