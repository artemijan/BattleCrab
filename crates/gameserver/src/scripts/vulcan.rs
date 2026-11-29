//! `ai/bosses/Vulcan`: the Ancient Ruins' fire boss.
//!
//! - `FireSpirit` (34445): the spirit at the ruins' entrance takes players
//!   to Vulcan's Furnace for 50,000 adena or its depths for 100,000. In the
//!   furnace it sends them on to Vulcan's lair, and in the lair it brings
//!   them back. Valation's death brings Vulcan (1 in 10 enraged) when
//!   neither form is in the world, and every Valation or Vulcan death leaves
//!   a spirit at the body for 30 minutes.
//! - `Vulcan`: the first hit starts six souls every 9 s, and half HP starts
//!   three more every 15 s. Each soul lives 10 s and, on spawning, marks the
//!   lair players within 300: the first kind stacks Surveillance (48989) a
//!   level per soul, up to 5, and the second gives Vulcan's Soul (49084)
//!   (see the quirks for what actually lands).
//!   Each hit has a 1 in 10 chance to pour lava on the attacker, otherwise
//!   he casts his ranged attack (60%) or his fire at his most hated.
//! - `VulcanLair`: entering the lair lights its emitter (26141130).
//!
//! # Java quirks kept
//!
//! - **The soul flags are static and never reset**: Vulcan registers a kill
//!   listener but has no `onKill`. Only the first fight after a restart
//!   summons souls.
//! - Vulcan's Soul is rolled from `getRandom(2)`, so level 3 never comes.
//! - A soul that finds a player already at Surveillance 5 stops there, and
//!   the players after them in the zone's list are not marked.
//! - Surveillance (48989) and both lava skills (48949, 48950) carry no
//!   effects in the datapack, so `applyEffects` lands nothing: the
//!   Surveillance stack always restarts at level 1 and the lava is harmless.
//!   Only Vulcan's Soul (49084, a `CallSkill`) does anything.
//! - The spirit's buttons do nothing unless its own NPC is the one talked to.
//! - A corpse still counts as "in the world", so Valation dying beside a
//!   Vulcan corpse brings no Vulcan.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const VALATION: i32 = 29246;
const VULCAN: i32 = 29247;
const ENRAGED_VULCAN: i32 = 29252;
const FIRE_SPIRIT: i32 = 34445;
const SOUL_1: i32 = 34446;
const SOUL_2: i32 = 34447;
const ENRAGED_SOUL_1: i32 = 34449;
const ENRAGED_SOUL_2: i32 = 34450;
const VULCAN_SOULS: [i32; 4] = [SOUL_1, SOUL_2, ENRAGED_SOUL_1, ENRAGED_SOUL_2];

const VULCAN_RANGE: i32 = 48901;
const VULCAN_FIRE: i32 = 48902;
const VULCAN_LAVA: i32 = 48949;
const ENRAGED_VULCAN_LAVA: i32 = 48950;
const SOUL_AREA: i32 = 48988;
const SOUL_SURVEIL: i32 = 48989;
const VULCAN_SOUL: i32 = 49084;

const ENTRANCE_ZONE: &str = "ancient_ruins_entrance_peace";
const VULKAN_FURNACE_ZONE: &str = "vulcans_furnace_thz";
const VULKAN_LAIR_ZONE: &str = "vulcans_lair_thz";
const VULKAN_LAIR_EMITTER_ID: i32 = 26141130;

const VULKAN_FURNACE: (i32, i32, i32) = (216686, -75268, -14594);
const VULKAN_FURNACE_DEPTHS: (i32, i32, i32) = (217591, -86305, -14698);
const VULKAN_LAIR: (i32, i32, i32) = (215941, -115111, -6641);
const VULKAN_SPAWN: (i32, i32, i32, i32) = (212586, -115234, -6631, 64342);
const VULKAN_FURNACE_COST: i64 = 50_000;
const VULKAN_FURNACE_DEPTHS_COST: i64 = 100_000;
const FIRE_SPIRIT_DESPAWN_DELAY_MS: u64 = 1_800_000;
const ENRAGED_SPAWN_CHANCE: i32 = 10;
const SOUL_DESPAWN_MS: u64 = 10_000;

/// `Vulcan`'s static `_firstSoul` and `_secondSoul`.
#[derive(Debug, Default)]
pub struct VulcanState {
    pub first_soul: bool,
    pub second_soul: bool,
}

fn in_zone_named(ctx: &QuestCtx, oid: i32, name: &str) -> bool {
    ctx.world
        .data
        .zone_data
        .zones
        .iter()
        .find(|z| z.name == name)
        .is_some_and(|z| crate::game_loop::helpers::in_zone(ctx.world, oid, z))
}

/// `ai/bosses/Vulcan/VulcanLair`.
pub struct VulcanLair;

impl QuestScript for VulcanLair {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "VulcanLair"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Vulcan"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn enter_zone_names(&self) -> &[&'static str] {
        &[VULKAN_LAIR_ZONE]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        let player = ctx.player;
        if player != 0 {
            let pkt = crate::network::enter_world::event_trigger(VULKAN_LAIR_EMITTER_ID, true);
            crate::game_loop::helpers::send_to_player(ctx.world, player, pkt);
        }
    }
}

/// Six first-kind or three second-kind souls around Vulcan.
const FIRST_SOUL_OFFSETS: [(i32, i32); 6] = [
    (275, 225),
    (275, -225),
    (-275, 225),
    (-275, -225),
    (0, 275),
    (0, -275),
];
const SECOND_SOUL_OFFSETS: [(i32, i32); 3] = [(225, -275), (-225, -275), (0, 225)];

fn summon_souls(ctx: &mut QuestCtx, npc: i32, soul: i32, offsets: &[(i32, i32)]) {
    let Some((x, y, z, _)) = ctx.npc_location(npc) else {
        return;
    };
    for &(dx, dy) in offsets {
        ctx.add_spawn(soul, (x + dx, y + dy, z + 10, 0), false, SOUL_DESPAWN_MS, 0);
    }
}

/// `ai/bosses/Vulcan/Vulcan`.
pub struct Vulcan;

impl QuestScript for Vulcan {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Vulcan"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Vulcan"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &VULCAN_SOULS
    }
    fn attack_npcs(&self) -> &[i32] {
        &[VULCAN, ENRAGED_VULCAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[VULCAN, ENRAGED_VULCAN]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        if npc == 0 {
            return None;
        }
        let normal = ctx.npc_id == VULCAN;
        match event {
            "summonFirstSoul" => {
                let soul = if normal { SOUL_1 } else { ENRAGED_SOUL_1 };
                summon_souls(ctx, npc, soul, &FIRST_SOUL_OFFSETS);
                ctx.start_quest_timer_for("summonFirstSoul", 9000, npc, 0, false);
            }
            "summonSecondSoul" => {
                let soul = if normal { SOUL_2 } else { ENRAGED_SOUL_2 };
                summon_souls(ctx, npc, soul, &SECOND_SOUL_OFFSETS);
                ctx.start_quest_timer_for("summonSecondSoul", 15000, npc, 0, false);
            }
            _ => {}
        }
        None
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        self.on_event(ctx, event);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let players =
            crate::game_loop::space::zones::players_in_zone_named(ctx.world, VULKAN_LAIR_ZONE);
        ctx.npc_do_cast(npc, SOUL_AREA, 1);
        let Some((x, y, _, _)) = ctx.npc_location(npc) else {
            return;
        };
        let near = |ctx: &QuestCtx, p: i32| {
            crate::game_loop::space::position::pos_of(ctx.world, p)
                .is_some_and(|(px, py, _)| f64::from(px - x).hypot(f64::from(py - y)) <= 300.0)
        };
        match ctx.npc_id {
            SOUL_1 | ENRAGED_SOUL_1 => {
                for p in players {
                    if !near(ctx, p) {
                        continue;
                    }
                    let level = ctx.buff_level(p, SOUL_SURVEIL).unwrap_or(0);
                    if level == 5 {
                        return;
                    }
                    let next = if (1..=4).contains(&level) {
                        level + 1
                    } else {
                        1
                    };
                    ctx.apply_skill_effects(SOUL_SURVEIL, next, p, p);
                }
            }
            SOUL_2 | ENRAGED_SOUL_2 => {
                for p in players {
                    if near(ctx, p) {
                        let level = ctx.world.roll(2) + 1;
                        ctx.apply_skill_effects(VULCAN_SOUL, level, p, p);
                    }
                }
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, attacker) = (ctx.npc, ctx.player);
        let most_hated = ctx
            .world
            .objects
            .get_component::<crate::model::npc::AggroList>(&npc)
            .and_then(|a| a.most_hated());
        if !ctx.world.vulcan.first_soul {
            ctx.world.vulcan.first_soul = true;
            ctx.start_quest_timer_for("summonFirstSoul", 1000, npc, 0, false);
        } else if !ctx.world.vulcan.second_soul && ctx.npc_hp_ratio() <= 0.5 {
            ctx.world.vulcan.second_soul = true;
            ctx.start_quest_timer_for("summonSecondSoul", 1000, npc, 0, false);
        }
        let cast = |ctx: &mut QuestCtx, skill_id: i32| {
            let usable =
                crate::game_loop::skills::skill_by_id(ctx.world, skill_id, 1).is_some_and(|s| {
                    crate::game_loop::npc::cast::check_use_conditions(ctx.world, npc, &s)
                });
            if usable {
                ctx.world.objects.add_components(
                    &npc,
                    crate::model::components::combat::TargetRef(most_hated),
                );
                ctx.npc_do_cast(npc, skill_id, 1);
            }
        };
        if ctx.world.roll(100) < 10 {
            let lava = if ctx.npc_id == VULCAN {
                VULCAN_LAVA
            } else {
                ENRAGED_VULCAN_LAVA
            };
            ctx.apply_skill_effects(lava, 1, attacker, attacker);
        } else if ctx.world.roll(100) < 60 {
            cast(ctx, VULCAN_RANGE);
        } else {
            cast(ctx, VULCAN_FIRE);
        }
    }
}

/// `ai/bosses/Vulcan/FireSpirit`.
pub struct FireSpirit;

impl FireSpirit {
    fn paid_passage(ctx: &mut QuestCtx, cost: i64, to: (i32, i32, i32)) {
        let (client_id, player) = (ctx.client_id, ctx.player);
        let adena = crate::game_loop::character::inventory::count_of(ctx.world, player, 57);
        if adena >= cost {
            crate::game_loop::character::inventory::destroy_item_by_item_id(
                ctx.world, client_id, player, 57, cost, true,
            );
            crate::game_loop::combat::death::teleport_player(ctx.world, player, to.0, to.1, to.2);
        } else {
            crate::game_loop::helpers::send_sm_bare_to_client(
                ctx.world,
                client_id,
                crate::network::server_packets::sm_ids::NOT_ENOUGH_ADENA_2,
            );
        }
    }
}

impl QuestScript for FireSpirit {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FireSpirit"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Vulcan"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[FIRE_SPIRIT]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[VALATION, VULCAN, ENRAGED_VULCAN]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc == 0 || ctx.npc_id != FIRE_SPIRIT {
            return None;
        }
        let player = ctx.player;
        match event {
            "ENTER_FURNACE" => Self::paid_passage(ctx, VULKAN_FURNACE_COST, VULKAN_FURNACE),
            "ENTER_FURNACE_DEPTHS" => {
                Self::paid_passage(ctx, VULKAN_FURNACE_DEPTHS_COST, VULKAN_FURNACE_DEPTHS);
            }
            "FIGHT_VULCAN" if in_zone_named(ctx, player, VULKAN_FURNACE_ZONE) => {
                let (x, y, z) = VULKAN_LAIR;
                crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
            }
            "EXIT_VULCAN" if in_zone_named(ctx, player, VULKAN_LAIR_ZONE) => {
                let (x, y, z) = VULKAN_FURNACE;
                crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
            }
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let player = ctx.player;
        Some(
            if in_zone_named(ctx, player, ENTRANCE_ZONE) {
                "34445-01.htm"
            } else if in_zone_named(ctx, player, VULKAN_LAIR_ZONE) {
                "34445-03.htm"
            } else {
                "34445-02.htm"
            }
            .to_string(),
        )
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == VALATION
            && ctx.world.npcs_with_id(VULCAN).is_empty()
            && ctx.world.npcs_with_id(ENRAGED_VULCAN).is_empty()
        {
            let boss = if ctx.world.roll(100) < ENRAGED_SPAWN_CHANCE {
                ENRAGED_VULCAN
            } else {
                VULCAN
            };
            ctx.add_spawn(boss, VULKAN_SPAWN, false, 0, 0);
        }
        if let Some(loc) = ctx.npc_location(npc) {
            ctx.add_spawn(FIRE_SPIRIT, loc, true, FIRE_SPIRIT_DESPAWN_DELAY_MS, 0);
        }
    }
}
