//! Monsters with something of their own to do — port of the small scripts of
//! `dist/game/data/scripts/ai/areas/`: Dragon Valley and the Lair of
//! Antharas, the Windy Hill, the Orc Barracks, the Enchanted Valley, the Isle
//! of Prayer, the Gardens of Genesis and of Spirits, the Mithril Mines and the
//! Bloody Swampland. With them the wisps of Anghel Waterfall and those who
//! call out to whoever comes near.
//!
//! F255: the leopard dragons were told to attack without hating anybody, and
//! stood still. A Fury Kiku came to every member of the party, wherever in
//! the world that was. Namo, Rakun and the Mercenary Captain, once they had
//! seen somebody, went on every three seconds for good. Masa took no notice of
//! those first seen from afar. The traps of the Garden of Genesis were gone
//! before their spell was cast.
//!
//! Round 20 (`parity-audit-2026-12-24-round20-dragon-valley-small-areas.md`):
//! the risen knights and the called dead go for the killing player, as Java's
//! `killer` is, not for a summon; they, and the Fury Kikus, appear as ones
//! summoned (`isSummonSpawn`).

use crate::game_loop::combat::has_attack_stance;
use crate::game_loop::npc::{despawn_npc_by_oid, minions};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::abnormal::has_abnormal_type;
use crate::game_loop::space::position::pos_of;

const NPC_SHOUT: i32 = 23;
const TOP_CENTER: i32 = 2;
const ERTHEIA: i32 = 6;
const A_POWERFUL_MONSTER_HAS_COME: i32 = 1_802_608;

// Dragon Valley
const GRAVE_WARRIORS_AND_CAVE_SERVANTS: [i32; 4] = [23441, 23442, 23436, 23437];
const THE_DEAD_ARE_CALLING: i32 = 1_802_533;
const HATCHLING: i32 = 23434;
const LEOPARD_DRAGON: i32 = 23435;
const HEY_THAT_HURT: i32 = 1_802_521;
const I_AM_GOING_TO_TRANSFORM: i32 = 1_802_522;
const VORTICES: [(i32, i32, i32); 4] = [
    (84_199, 120_022, -2944),
    (92_138, 113_735, -3076),
    (103_925, 122_422, -3776),
    (122_040, 115_493, -3648),
];

// The Lair of Antharas
const KNORIKS: i32 = 22857;
const DRAGON_KNIGHT: i32 = 22844;
const DRAGON_KNIGHT_2: i32 = 22845;
const ELITE_DRAGON_KNIGHT: i32 = 22846;
const DRAGON_GUARD: i32 = 22852;
const DRAGON_MAGE: i32 = 22853;
/// A Lair guard's or mage's spawn heading (`getSpawn().getHeading()`).
const SPAWN_HEADING: &str = "spawnHeading";
const WHOS_THERE: i32 = 1_811_137;
const SHALL_NOT_LEAVE_ALIVE: i32 = 1_911_116;
const IF_YOU_WISH_TO_SEE_HELL: i32 = 1_911_118;

// The Windy Hill and the Orc Barracks
const WIND_VORTEX: i32 = 23417;
const GIANT_WINDIMA: i32 = 23419;
const IMMENSE_WINDIMA: i32 = 23420;
const TUREK_ORC_FOOTMAN: i32 = 20499;
const TUREK_WAR_HOUND: i32 = 20494;
const CHERTUBA_MIRAGE: i32 = 23421;
const CHERTUBA_ILLUSION: i32 = 23422;
const BARRACKS: [i32; 9] = [
    TUREK_ORC_FOOTMAN,
    20495,
    20496,
    20497,
    20498,
    20500,
    20501,
    20546,
    23418,
];

// The Enchanted Valley and the Garden of Spirits
const FLOWER_BUD: i32 = 19600;
const FLOWERS: [i32; 4] = [23582, 23583, 23584, 23585];
const FURY_KIKU: i32 = 23545;
const FURY_SYLPHS: [i32; 2] = [23544, 23553];

// The Isle of Prayer
const EVAS_GIFT_BOX: i32 = 32342;
/// What the Kiss of Eva (1073) is.
const KISS_OF_EVA: &str = "MAX_BREATH_UP";
const RED_CORAL: i32 = 9692;
const CRYSTAL_FRAGMENT: i32 = 9693;
const YELLOW_SHARD: i32 = 9593;
const GREEN_SHARD: i32 = 9594;
const BLUE_SHARD: i32 = 9595;
const RED_SHARD: i32 = 9596;
/// Whose shard, and how often in 10 000.
const SHARDS: [(i32, i32, i32); 15] = [
    (22257, YELLOW_SHARD, 2087),
    (22258, YELLOW_SHARD, 2147),
    (22259, YELLOW_SHARD, 2642),
    (22260, YELLOW_SHARD, 2292),
    (22261, GREEN_SHARD, 1171),
    (22262, GREEN_SHARD, 1173),
    (22263, GREEN_SHARD, 1403),
    (22264, GREEN_SHARD, 1207),
    (22265, RED_SHARD, 575),
    (22266, RED_SHARD, 493),
    (22267, RED_SHARD, 770),
    (22268, BLUE_SHARD, 987),
    (22269, BLUE_SHARD, 995),
    (22270, BLUE_SHARD, 1008),
    (22271, BLUE_SHARD, 1008),
];

// The Garden of Genesis, the Mithril Mines, the Bloody Swampland
const GARDEN_WATCHMAN: i32 = 22952;
const GENESIS_TRAPS: [i32; 2] = [18985, 18986];
const TRAP_SETUP: (i32, i32) = (14418, 1);
const HARMFUL_TRAPS: [i32; 2] = [14075, 14076];
const VINE: i32 = 18987;
const ROSE_VINE: i32 = 18988;
const ENTANGLE: (i32, i32) = (14092, 1);
const ROSE_POISON: (i32, i32) = (14091, 1);
const GRAVE_ROBBERS: [i32; 2] = [22678, 22679];
const CORPSE_COLLECTOR: i32 = 23171;
const COLLECTORS_SPELL: (i32, i32) = (14635, 1);

// Anghel Waterfall
const WISP: i32 = 32915;
const LARGE_WISP: i32 = 32916;
const WISP_HEAL: (i32, i32) = (14064, 1);
const LARGE_WISP_HEAL: (i32, i32) = (14065, 1);

// Who calls out to those who come near
const MERCENARY_CAPTAIN: i32 = 33970;
const RAKUN: i32 = 33972;
const NAMO: i32 = 33973;
const THE_EASTERN_PART_IS_DANGEROUS: i32 = 1_802_518;
const DRAGONS_BY_DAY_UNDEAD_BY_NIGHT: i32 = 1_802_519;
const MASA: i32 = 34257;
const MASA_SEES: f64 = 450.0;
const PLEASE_RETURN_THE_SUBJECTS: i32 = 1_802_417;
const YOU_MAY_FALL_INTO_DANGER: i32 = 1_802_418;

const DONE: &str = "done";

/// A timer that finds its way without the NPC, which is gone by then; the NPC
/// only tells it from the others'.
fn at(event: &str, (x, y, z): (i32, i32, i32), npc: i32) -> String {
    format!("{event} {x} {y} {z} {npc}")
}

/// One of another kind for an Ertheia: the first for fighters.
fn ambush_ertheia(ctx: &mut QuestCtx, (fighter, mage): (i32, i32), stays_ms: u64) {
    let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let npc = if ctx.is_mage_class() { mage } else { fighter };
    ctx.send_screen_message_npc_string(A_POWERFUL_MONSTER_HAS_COME, TOP_CENTER, 5000);
    ctx.add_spawn(npc, (x, y, z, heading), false, stays_ms, 0);
}

fn nearest_vortex(ctx: &QuestCtx) -> Option<((i32, i32, i32), f64)> {
    let (x, y, ..) = ctx.npc_location(ctx.npc)?;
    VORTICES
        .iter()
        .map(|&to| (to, f64::from(to.0 - x).hypot(f64::from(to.1 - y))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// `addSpawn(…, isSummonSpawn = true)`: those near see `npc` appear as one
/// summoned.
pub(crate) fn appears_summoned(ctx: &mut QuestCtx, npc: i32) {
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::Npc>(&npc)
    {
        n.show_summon_animation = true;
    }
    ctx.npc_broadcast_info(npc);
}

/// A knight falls, a stronger one stands up in their place and goes for the
/// player whose side killed it (Java's `killer`, the owner when a summon
/// struck).
fn rises_again(ctx: &mut QuestCtx, as_npc: i32, line: i32) {
    let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    if ctx.roll(100) <= 30 {
        return;
    }
    ctx.add_timer("GONE", 100, ctx.npc, 0);
    if let Some(knight) = ctx.add_spawn(as_npc, (x, y, z, heading), false, 0, 0) {
        appears_summoned(ctx, knight);
        ctx.npc_say_typed(knight, NPC_SHOUT, line);
        ctx.npc_attack_player_desire(knight, ctx.player);
    }
}

const KILLED: [i32; 34] = [
    23441, 23442, 23436, 23437, 22844, 22845, 20499, 20495, 20496, 20497, 20498, 20500, 20501,
    20546, 23418, 19600, 23544, 23553, 32342, 22257, 22258, 22259, 22260, 22261, 22262, 22263,
    22264, 22265, 22266, 22267, 22268, 22269, 22270, 22271,
];

pub struct AreaMonsters;

impl QuestScript for AreaMonsters {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "AreaMonsters"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &KILLED
    }

    fn attack_npcs(&self) -> &[i32] {
        &[HATCHLING, WIND_VORTEX, CORPSE_COLLECTOR]
    }

    fn aggro_enter_npcs(&self) -> &[i32] {
        &[KNORIKS]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[
            WISP,
            LARGE_WISP,
            GENESIS_TRAPS[0],
            GENESIS_TRAPS[1],
            MERCENARY_CAPTAIN,
            RAKUN,
            NAMO,
            MASA,
        ]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[
            DRAGON_GUARD,
            DRAGON_MAGE,
            TUREK_ORC_FOOTMAN,
            FURY_KIKU,
            GARDEN_WATCHMAN,
            VINE,
            ROSE_VINE,
            GRAVE_ROBBERS[0],
            GRAVE_ROBBERS[1],
            WISP,
        ]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        match ctx.npc_id {
            DRAGON_GUARD | DRAGON_MAGE => {
                // `getSpawn().getHeading()`, kept for the home check.
                let heading = ctx.npc_heading(npc);
                ctx.set_npc_var_int(SPAWN_HEADING, heading);
                ctx.add_repeating_timer("CHECK_HOME", 10_000, npc, 0);
            }
            TUREK_ORC_FOOTMAN => {
                if ctx.npc_param(npc, "hasMinions").as_deref() == Some("true") {
                    for _ in 0..2 {
                        minions::add_minion(ctx.world, npc, TUREK_WAR_HOUND);
                    }
                }
            }
            FURY_KIKU => ctx.add_timer("FURY", 1000, npc, 0),
            GARDEN_WATCHMAN => ctx.add_timer("SET_TRAP", 50_000, npc, 0),
            VINE | ROSE_VINE => {
                ctx.npc_disable_core_ai(npc);
                ctx.add_repeating_timer("VINE", 3000, npc, 0);
                ctx.add_timer("GONE", 150_000, npc, 0);
            }
            WISP => {
                if ctx.roll(100) < 10 {
                    ctx.add_timer("GROW", 100, npc, 0);
                }
            }
            _ => {
                let group = format!("Privates{}", 1 + ctx.roll(2));
                minions::spawn_minion_group(ctx.world, npc, &group);
            }
        }
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        if ctx.npc_var_int(DONE) == 0 && ctx.roll(100) < 60 {
            if ctx.roll(100) < 50 {
                ctx.set_npc_var_int(DONE, 1);
            }
            ctx.npc_say_typed(ctx.npc, NPC_SHOUT, WHOS_THERE);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_var_int(DONE) == 1 || ctx.is_oid_dead(npc) {
            return;
        }
        match ctx.npc_id {
            HATCHLING => {
                ctx.set_npc_var_int(DONE, 1);
                ctx.npc_say_known_of(npc, HEY_THAT_HURT);
                ctx.npc_disable_core_ai(npc);
                ctx.npc_set_running(npc);
                if let Some((to, _)) = nearest_vortex(ctx) {
                    ctx.npc_move_to(npc, to);
                }
                ctx.add_repeating_timer("TO_THE_VORTEX", 1000, npc, ctx.player);
            }
            WIND_VORTEX => {
                ctx.set_npc_var_int(DONE, 1);
                if ctx.player_race() == ERTHEIA {
                    ambush_ertheia(ctx, (GIANT_WINDIMA, IMMENSE_WINDIMA), 120_000);
                }
            }
            CORPSE_COLLECTOR if ctx.npc_hp_ratio() < 0.3 => {
                let cast = ctx.npc_do_cast(npc, ctx.player, COLLECTORS_SPELL);
                ctx.set_npc_var_int(DONE, i32::from(cast));
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let id = ctx.npc_id;
        let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        match id {
            DRAGON_KNIGHT => rises_again(ctx, DRAGON_KNIGHT_2, SHALL_NOT_LEAVE_ALIVE),
            DRAGON_KNIGHT_2 => rises_again(ctx, ELITE_DRAGON_KNIGHT, IF_YOU_WISH_TO_SEE_HELL),
            FLOWER_BUD => ctx.add_timer(&at("BLOOM", (x, y, z), ctx.npc), 3000, 0, ctx.player),
            EVAS_GIFT_BOX => {
                if has_abnormal_type(ctx.world, ctx.player, KISS_OF_EVA) {
                    if ctx.roll(2) == 0 {
                        ctx.drop_item_from_npc(CRYSTAL_FRAGMENT, 1);
                    }
                    if ctx.roll(100) < 33 {
                        ctx.drop_item_from_npc(RED_CORAL, 1);
                    }
                }
            }
            _ if FURY_SYLPHS.contains(&id) => {
                if ctx.roll(10) < 5 {
                    ctx.add_timer(&at("KIKUS", (x, y, z), ctx.npc), 2000, 0, ctx.player);
                }
            }
            _ if BARRACKS.contains(&id) => {
                if ctx.player_race() == ERTHEIA && ctx.roll(100) < 80 {
                    ambush_ertheia(ctx, (CHERTUBA_MIRAGE, CHERTUBA_ILLUSION), 180_000);
                }
            }
            _ if GRAVE_WARRIORS_AND_CAVE_SERVANTS.contains(&id) => {
                if ctx.roll(100) < 15 {
                    let place = (x + 40, y + 40, z, heading);
                    if let Some(summoned) = ctx.add_spawn(id, place, false, 120_000, 0) {
                        appears_summoned(ctx, summoned);
                        ctx.npc_attack_player_desire(summoned, ctx.player);
                    }
                    ctx.npc_say(THE_DEAD_ARE_CALLING);
                }
            }
            _ => {
                if let Some(&(_, shard, chance)) = SHARDS.iter().find(|s| s.0 == id)
                    && ctx.roll(10_000) <= chance
                {
                    ctx.drop_item_from_npc(shard, 1);
                }
            }
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        // `Wisp.onCreatureSee`: `creature.isPlayer() || creature.isFakePlayer()`;
        // the others see players only.
        let seen = if ctx.player != 0 {
            ctx.player
        } else if matches!(ctx.npc_id, WISP | LARGE_WISP)
            && crate::game_loop::npc::fake_player::is_fake(ctx.world, creature)
        {
            creature
        } else {
            return;
        };
        let (npc, player) = (ctx.npc, seen);
        match ctx.npc_id {
            WISP | LARGE_WISP => {
                let heal = if ctx.npc_id == WISP {
                    WISP_HEAL
                } else {
                    LARGE_WISP_HEAL
                };
                ctx.npc_do_cast(npc, player, heal);
                ctx.add_timer("FADE", 5000, npc, 0);
            }
            MASA => {
                let near = match (pos_of(ctx.world, npc), pos_of(ctx.world, player)) {
                    (Some((x, y, z)), Some((px, py, pz))) => {
                        let flat = f64::from(px - x).hypot(f64::from(py - y));
                        flat.hypot(f64::from(pz - z)) <= MASA_SEES
                    }
                    _ => false,
                };
                if !near {
                    ctx.npc_forget_seen(npc, player);
                } else if !ctx.has_timer("FORGET", npc, player) {
                    ctx.npc_say(PLEASE_RETURN_THE_SUBJECTS);
                    ctx.add_timer("MASA", 5000, npc, player);
                    ctx.add_timer("FORGET", 10_000, npc, player);
                }
            }
            MERCENARY_CAPTAIN | RAKUN | NAMO => {
                if !ctx.has_timer("CALL", npc, 0) {
                    ctx.add_repeating_timer("CALL", 3000, npc, 0);
                }
            }
            _ => {
                if !ctx.has_timer("SPRING", npc, 0) {
                    ctx.add_repeating_timer("SPRING", 3000, npc, 0);
                }
            }
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let mut parts = event.split(' ');
        let event = parts.next().unwrap_or("");
        let mut coordinate = || parts.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let place = (coordinate(), coordinate(), coordinate(), 0);
        match event {
            "BLOOM" => {
                let flower = FLOWERS[ctx.roll(4) as usize];
                if let Some(flower) = ctx.add_spawn(flower, place, false, 120_000, 0) {
                    ctx.npc_attack_player_desire(flower, ctx.player);
                }
                return;
            }
            "KIKUS" => {
                let party = ctx.party_members();
                let mut prey = ctx.visible_players(ctx.player, 1500);
                prey.retain(|p| party.contains(p));
                prey.push(ctx.player);
                for player in prey {
                    if let Some((x, y, z)) = pos_of(ctx.world, player)
                        && let Some(kiku) = ctx.add_spawn(FURY_KIKU, (x, y, z, 0), true, 180_000, 0)
                    {
                        appears_summoned(ctx, kiku);
                    }
                }
                return;
            }
            "WISP" => {
                ctx.add_spawn(WISP, place, false, 0, 0);
                return;
            }
            "GONE" => return ctx.delete_npc(),
            _ => {}
        }
        let Some((x, y, z, heading)) = ctx.npc_location(npc) else {
            return;
        };
        if ctx.is_oid_dead(npc) {
            return ctx.cancel_timer(event, npc, ctx.player);
        }
        match event {
            "CHECK_HOME" => {
                let Some(home) = ctx.npc_spawn_point(npc) else {
                    return;
                };
                let away = f64::from(home.0 - x).hypot(f64::from(home.1 - y));
                let spawn_heading = ctx.npc_var_int(SPAWN_HEADING);
                if has_attack_stance(ctx.world, npc) {
                    return;
                }
                if away > 10.0 {
                    // `npc.asAttackable().returnHome()`: no change of gait.
                    ctx.npc_return_home(npc);
                } else if heading != spawn_heading {
                    // `setHeading(spawn heading)` + `ValidateLocation`.
                    ctx.npc_set_heading(npc, spawn_heading);
                    let pkt = crate::network::server_packets::validate_location(
                        npc,
                        x,
                        y,
                        z,
                        spawn_heading,
                    );
                    crate::game_loop::net::broadcast::broadcast_including_self(
                        ctx.world, npc, &pkt,
                    );
                }
            }
            "TO_THE_VORTEX" => match nearest_vortex(ctx) {
                Some((_, left)) if left < 100.0 => {
                    for _ in 0..ctx.roll(4) {
                        let place = (x, y, z, heading);
                        if let Some(leopard) =
                            ctx.add_spawn(LEOPARD_DRAGON, place, true, 300_000, 0)
                        {
                            ctx.npc_say_known_of(leopard, I_AM_GOING_TO_TRANSFORM);
                            ctx.npc_attack_player_desire(leopard, ctx.player);
                        }
                    }
                    ctx.cancel_timer(event, npc, ctx.player);
                    ctx.delete_npc();
                }
                Some((to, _)) => ctx.npc_move_to(npc, to),
                None => {}
            },
            "FURY" => {
                ctx.npc_set_running(npc);
                for player in ctx.visible_players(npc, 300) {
                    if !ctx.is_oid_dead(player) {
                        ctx.npc_attack_player_desire(npc, player);
                    }
                }
            }
            "SET_TRAP" => {
                if !has_attack_stance(ctx.world, npc) {
                    ctx.npc_do_cast(npc, npc, TRAP_SETUP);
                    let trap = GENESIS_TRAPS[ctx.roll(2) as usize];
                    let place = (x, y, z, heading);
                    if let Some(trap) = ctx.add_spawn(trap, place, true, 90_000, 0) {
                        ctx.npc_set_display_effect(trap, 1);
                    }
                }
                let wait = 50_000 + ctx.roll(50_001) as u64;
                ctx.add_timer("SET_TRAP", wait, npc, 0);
            }
            "SPRING" => {
                let near = ctx.visible_players(npc, 100);
                if let Some(&prey) = near.iter().find(|&&p| ctx.can_see(npc, p)) {
                    let skill = HARMFUL_TRAPS[ctx.roll(2) as usize];
                    ctx.npc_trigger_cast(prey, skill, 1);
                    ctx.cancel_timer("SPRING", npc, 0);
                    ctx.add_timer("GONE", 500, npc, 0);
                }
            }
            "VINE" => {
                let spell = if ctx.npc_id == VINE {
                    ENTANGLE
                } else {
                    ROSE_POISON
                };
                ctx.npc_do_cast(npc, npc, spell);
            }
            "GROW" => {
                ctx.add_spawn(LARGE_WISP, (x, y, z, heading), false, 0, 0);
                despawn_npc_by_oid(ctx.world, npc);
            }
            "FADE" => {
                let wait = 60_000 + ctx.roll(60_001) as u64;
                ctx.add_timer(&at("WISP", (x, y, z), npc), wait, 0, 0);
                despawn_npc_by_oid(ctx.world, npc);
            }
            "CALL" => {
                if ctx.visible_players(npc, 1500).is_empty() {
                    return ctx.cancel_timer("CALL", npc, 0);
                }
                let line = if ctx.npc_id == MERCENARY_CAPTAIN {
                    THE_EASTERN_PART_IS_DANGEROUS
                } else {
                    DRAGONS_BY_DAY_UNDEAD_BY_NIGHT
                };
                ctx.npc_say_known_of(npc, line);
            }
            "MASA" => ctx.npc_say(YOU_MAY_FALL_INTO_DANGER),
            _ => {}
        }
    }
}
