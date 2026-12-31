//! Pailaka - Injured Dragon (instance 45) — port of
//! `dist/game/data/scripts/instances/PailakaInjuredDragon/`: the Varka's hold
//! on the Ketra altar in quest 144. Ten rooms of guards, each shutting the way
//! on until they are dead; wizards who show themselves only to strike; and
//! Latana, with the scene of her waking.
//!
//! F245: the second step was given even to those the entry refused; everything
//! Latana and the wizards did hung on the player they had seen first and ended
//! when that player left; a room cleared with nobody inside never opened its
//! way; the cameras, the target of her scene and the flames she lays at a
//! player's feet were told to go and stayed; a wizard who healed another hated
//! them for it.
//!
//! Not ported: the guard against blows from afar (`LongRangeGuardRate`), which
//! none of these Varka has in the data.

use crate::game_loop::npc::{ai, cast};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones;
use crate::game_loop::world::World;
use crate::scripts::instances::pailaka_song_of_ice_and_fire::on_quest;
use network::server_packets::{quest_sounds, special_camera};

const TEMPLATE: i32 = 45;
const QUEST: &str = "Q00144_PailakaInjuredDragon";

const SHAMAN: i32 = 32499;
const OFFICER: i32 = 32509;
const SUPPORTER: i32 = 32512;
const LATANA: i32 = 18660;
const CAMERA_1: i32 = 18603;
const CAMERA_2: i32 = 18604;
const DRAGON_TARGET: i32 = 18605;
const FLAMES: i32 = 18661;
const TRAP: i32 = 18663;
pub(crate) const WARRIORS: [i32; 11] = [
    18635, 18636, 18638, 18642, 18646, 18649, 18650, 18653, 18654, 18655, 18657,
];
const WIZARDS: [i32; 10] = [
    18639, 18640, 18641, 18644, 18645, 18648, 18652, 18656, 18658, 18659,
];
const ANIMALS: [i32; 4] = [18637, 18643, 18647, 18651];

const HEAL: (i32, i32) = (4065, 7);
const HEAL_RANGE: i32 = 600;
const ELECTRIC_FLAME: (i32, i32) = (5715, 1);
const STUN: (i32, i32) = (5716, 1);
const FIRE_BREATH: (i32, i32) = (5717, 1);
const ANGER: (i32, i32) = (5719, 1);
const RISE_OF_LATANA: (i32, i32) = (5759, 1);

const SHIELD: i32 = 13032;
const HEALING_POTION: i32 = 13033;
/// What the rooms' guards held: the scroll, and the rooms any of which may
/// give it, once.
const UPGRADES: [(i32, &[i32]); 2] = [
    (13056, &[2_316_001, 2_316_002, 2_316_003]),
    (13057, &[2_316_007, 2_316_008]),
];

const TARGET_AT: (i32, i32, i32, i32) = (105_465, -41817, -1768, 0);
const SUPPORTER_AT: (i32, i32, i32, i32) = (105_974, -41794, -1784, 32768);

const SEEN: &str = "creatureSeen";

/// A shot: the timer that takes it, its eleven numbers after the camera, and
/// what comes after how long.
type Shot = (&'static str, [i32; 11], &'static str, u64);

const SHOTS: [Shot; 14] = [
    (
        "CAMERA_1_0",
        [600, 200, 5, 0, 15000, 10000, -10, 8, 1, 1, 1],
        "CAMERA_1_1",
        2000,
    ),
    (
        "CAMERA_1_1",
        [400, 200, 5, 4000, 15000, 10000, -10, 8, 1, 1, 0],
        "CAMERA_1_2",
        4000,
    ),
    (
        "CAMERA_1_2",
        [300, 195, 4, 1500, 15000, 10000, -5, 10, 1, 1, 0],
        "CAMERA_1_3",
        1700,
    ),
    (
        "CAMERA_1_3",
        [130, 2, 5, 0, 15000, 10000, 0, 0, 1, 0, 1],
        "CAMERA_1_4",
        2000,
    ),
    (
        "CAMERA_1_4",
        [220, 0, 4, 800, 15000, 10000, 5, 10, 1, 0, 0],
        "CAMERA_1_5",
        2000,
    ),
    (
        "CAMERA_1_5",
        [250, 185, 5, 4000, 15000, 10000, -5, 10, 1, 1, 0],
        "CAMERA_1_6",
        4000,
    ),
    (
        "CAMERA_1_6",
        [200, 0, 5, 2000, 15000, 10000, 0, 25, 1, 0, 0],
        "CAMERA_1_7",
        4530,
    ),
    (
        "CAMERA_1_7",
        [300, -3, 5, 3500, 15000, 6000, 0, 6, 1, 0, 0],
        GO,
        10000,
    ),
    (
        "CAMERA_2_0",
        [250, 0, 6, 0, 15000, 10000, 2, 0, 1, 0, 1],
        "CAMERA_2_1",
        2000,
    ),
    (
        "CAMERA_2_1",
        [230, 0, 5, 2000, 15000, 10000, 0, 0, 1, 0, 0],
        "CAMERA_2_2",
        2500,
    ),
    (
        "CAMERA_2_2",
        [180, 175, 2, 1500, 15000, 10000, 0, 10, 1, 1, 0],
        "CAMERA_2_3",
        1500,
    ),
    (
        "CAMERA_2_3",
        [300, 180, 5, 1500, 15000, 3000, 0, 6, 1, 1, 0],
        GO,
        3000,
    ),
    (
        "DEATH_1",
        [350, 200, 5, 5600, 15000, 10000, -15, 10, 1, 1, 0],
        "DEATH_2",
        5600,
    ),
    (
        "DEATH_2",
        [360, 200, 5, 1000, 15000, 2000, -15, 10, 1, 1, 0],
        GO,
        10000,
    ),
];
const LAST_SHOT: [i32; 11] = [450, 200, 3, 0, 15000, 10000, -15, 20, 1, 1, 1];

/// The NPC leaves.
const GO: &str = "SUICIDE";

pub struct PailakaInjuredDragon;

/// One of the two skills in the Varka's parameters, at the attacker.
fn cast_own_skill(world: &mut World, varka: i32, target: i32) {
    let name = ["Skill01_ID", "Skill02_ID"][world.roll(2) as usize];
    let skill = crate::game_loop::npc::npc_template(world, varka)
        .and_then(|t| t.ai_skill_params.get(name))
        .copied();
    if let Some((id, level)) = skill {
        cast::cast_skill(world, varka, target, id, level);
    }
}

/// A warrior struck, or called by another who was: at hand it fights on, from
/// farther it casts, one time in three.
pub(crate) fn strike_back(world: &mut World, warrior: i32, attacker: i32) {
    if crate::game_loop::space::distance::distance_2d(world, warrior, attacker)
        .is_some_and(|d| d < 40.0)
    {
        ai::seed_attack(world, warrior, attacker);
    } else if world.roll(100) < 33 {
        cast_own_skill(world, warrior, attacker);
    }
}

fn shoot(ctx: &mut QuestCtx, s: [i32; 11]) {
    let (camera, world) = (ctx.npc, ctx.npc_instance());
    let pkt = special_camera(
        camera, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10],
    );
    for player in ctx.instance_players(world) {
        crate::game_loop::helpers::send_to_player(ctx.world, player, pkt.clone());
    }
}

/// Whoever is in the instance and alive.
fn prey(ctx: &QuestCtx) -> Option<i32> {
    let world = ctx.npc_instance();
    ctx.instance_players(world)
        .into_iter()
        .find(|&p| !ctx.is_oid_dead(p))
}

/// `addSkillCastDesire` at a player.
fn cast_at(ctx: &mut QuestCtx, player: i32, skill: (i32, i32), desire: f64) {
    let npc = ctx.npc;
    ctx.npc_add_damage_hate(npc, player, 0.0, desire);
    ctx.npc_do_cast(npc, player, skill);
}

/// The room's guards are dead: its way opens, and what they held falls.
fn clear_room(ctx: &mut QuestCtx) {
    let (trap, world) = (ctx.npc, ctx.npc_instance());
    let guards = ctx.npc_param(trap, "control_maker").unwrap_or_default();
    let Some(player) = ctx.instance_first_player(world) else {
        ctx.add_timer("CHECK_FOR_DROP", 2000, trap, 0);
        return;
    };
    if ctx.instance_group_lives(world, &guards) {
        ctx.add_timer("CHECK_FOR_DROP", 2000, trap, 0);
        return;
    }
    if let Some(area) = ctx.npc_param(trap, "AreaName") {
        zones::set_teleport_zone_enabled(ctx.world, world, &area, false);
    }
    for item in [SHIELD, HEALING_POTION] {
        let count = i64::from(ctx.roll(10) + 1);
        ctx.drop_item_from_npc(item, count);
    }
    let room = ctx.npc_param_int(trap, "GM_ID", 0);
    for (upgrade, rooms) in UPGRADES {
        let given = format!("upgrade_{upgrade}");
        if rooms.contains(&room) && ctx.instance_param(world, &given) == 0 {
            ctx.set_instance_param(world, &given, 1);
            ctx.with_player_quest(player, QUEST, |quest| quest.give_items(upgrade, 1));
        }
    }
    ctx.delete_npc();
}

/// Latana meets a player of the quest: the scene, or, for one who has killed
/// her before, the supporter in her place.
fn wake(ctx: &mut QuestCtx, player: i32, first_shot: &str) {
    let latana = ctx.npc;
    if ctx.npc_var_int(SEEN) != 0 {
        return;
    }
    let cond = ctx.with_player_quest(player, QUEST, |quest| on_quest(quest).then(|| quest.cond()));
    let Some(Some(cond)) = cond else {
        return;
    };
    ctx.set_npc_var_int(SEEN, 1);
    if cond == 4 {
        ctx.set_npc_script_value(1);
        ctx.add_timer("SPAWN_REWARD_NPC", 1000, latana, 0);
        return;
    }
    ctx.play_sound(quest_sounds::BS08_A);
    ctx.add_timer("SPAWN_DRAGON_TARGET", 1000, latana, 0);
    let world = ctx.npc_instance();
    if let Some(camera) = ctx.instance_npc(world, CAMERA_1) {
        ctx.add_timer(first_shot, 10, camera, 0);
    }
}

fn latana_attacks(ctx: &mut QuestCtx) {
    let (latana, world) = (ctx.npc, ctx.npc_instance());
    ctx.add_timer("ATTACK", 6000, latana, 0);
    let Some(player) = prey(ctx) else {
        return;
    };
    let near = crate::game_loop::space::distance::distance_2d(ctx.world, latana, player)
        .is_some_and(|d| d < 100.0);
    if near {
        if ctx.roll(100) < 30 {
            cast_at(ctx, player, ELECTRIC_FLAME, 500_000.0);
        } else {
            ctx.npc_attack_player_desire(latana, player);
        }
    } else if ctx.roll(2) == 0 {
        let Some(at) = ctx.npc_location(player) else {
            return;
        };
        if let Some(flames) = ctx.spawn_in_instance(world, FLAMES, at) {
            if crate::game_loop::space::distance::within_2d(ctx.world, latana, player, 900.0) {
                ctx.npc_do_cast(flames, player, STUN);
            }
            ctx.add_timer(GO, 5000, flames, 0);
        }
    } else {
        cast_at(ctx, player, FIRE_BREATH, 500_000.0);
    }
}

impl QuestScript for PailakaInjuredDragon {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "PailakaInjuredDragon"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PailakaInjuredDragon"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHAMAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHAMAN, OFFICER]
    }
    fn attack_npcs(&self) -> &[i32] {
        const STRUCK: [i32; 12] = {
            let mut all = [LATANA; 12];
            let mut i = 0;
            while i < WARRIORS.len() {
                all[i] = WARRIORS[i];
                i += 1;
            }
            all
        };
        &STRUCK
    }
    fn spawn_npcs(&self) -> &[i32] {
        const SPAWNED: [i32; 11] = {
            let mut all = [TRAP; 11];
            let mut i = 0;
            while i < WIZARDS.len() {
                all[i] = WIZARDS[i];
                i += 1;
            }
            all
        };
        &SPAWNED
    }
    fn creature_see_npcs(&self) -> &[i32] {
        const WATCHERS: [i32; 11] = {
            let mut all = [LATANA; 11];
            let mut i = 0;
            while i < WIZARDS.len() {
                all[i] = WIZARDS[i];
                i += 1;
            }
            all
        };
        &WATCHERS
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ANIMALS[0], ANIMALS[1], ANIMALS[2], ANIMALS[3], LATANA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.with_other_quest(QUEST, on_quest)? {
            return None;
        }
        match event {
            "enterInstance" | "reEnterInstance" if ctx.npc_id == SHAMAN => {
                ctx.enter_instance(TEMPLATE)?;
                let first = ctx.with_other_quest(QUEST, |quest| {
                    let first = quest.is_cond(1);
                    if first {
                        quest.set_cond(2, true);
                    }
                    first
                });
                let page = if first == Some(true) {
                    "32499-01.html"
                } else {
                    "32499-02.html"
                };
                Some(page.to_string())
            }
            "exitInstance" => {
                let world = ctx.player_instance();
                if ctx.instance_template(world) == TEMPLATE {
                    ctx.finish_instance(world, 0);
                }
                None
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE || ctx.is_oid_dead(npc) {
            return;
        }
        if let Some((_, shot, next, after)) = SHOTS.iter().find(|s| s.0 == event) {
            shoot(ctx, *shot);
            ctx.add_timer(next, *after, npc, 0);
            return;
        }
        match event {
            GO => ctx.delete_npc(),
            "SET_VISIBLE" => {
                ctx.npc_set_invisible(npc, false);
                ctx.add_timer("CAST_SKILL", 5000, npc, 0);
            }
            "CAST_SKILL" => {
                if let Some(player) = prey(ctx)
                    && crate::game_loop::space::distance::within_2d(ctx.world, npc, player, 1500.0)
                {
                    cast_own_skill(ctx.world, npc, player);
                }
                ctx.add_timer("CAST_SKILL", 10_000, npc, 0);
            }
            "LOOK_NEIGHBOR" => {
                let hurt = ctx
                    .visible_npcs(npc, Some(HEAL_RANGE))
                    .into_iter()
                    .filter(|&n| ctx.npc_is_attackable_class(n) && !ctx.is_oid_dead(n))
                    .find(|&n| ctx.hp_fraction_of(n) < 0.7 && ctx.roll(100) < 10);
                if let Some(hurt) = hurt {
                    ctx.npc_do_cast(npc, hurt, HEAL);
                }
                ctx.add_timer("LOOK_NEIGHBOR", 5000, npc, 0);
            }
            "CHECK_FOR_DROP" => clear_room(ctx),
            "SPAWN_REWARD_NPC" => {
                if let Some(at) = ctx.npc_location(npc) {
                    ctx.spawn_in_instance(world, SUPPORTER, at);
                }
                ctx.delete_npc();
            }
            "SPAWN_DRAGON_TARGET" => {
                if let Some(target) = ctx.spawn_in_instance(world, DRAGON_TARGET, TARGET_AT) {
                    ctx.add_timer(GO, 60_000, target, 0);
                }
                ctx.add_timer("SOCIAL_ACTION", 3000, npc, 0);
            }
            "SOCIAL_ACTION" => {
                ctx.npc_social_action(npc, 0);
                ctx.add_timer("DISPLAY_SKILL", 3000, npc, 0);
            }
            "DISPLAY_SKILL" => {
                ctx.npc_do_cast(npc, npc, RISE_OF_LATANA);
                ctx.add_timer("LATANA_CAST", 9700, npc, 0);
            }
            "LATANA_CAST" => {
                if let Some(target) = ctx.instance_npc(world, DRAGON_TARGET) {
                    ctx.npc_do_cast(npc, target, STUN);
                }
                ctx.add_timer("ATTACK", 11_030, npc, 0);
            }
            "ATTACK" => latana_attacks(ctx),
            "LATANA_ANGER_RESET" => ctx.set_npc_script_value(0),
            _ => {}
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == TRAP {
            ctx.add_timer("CHECK_FOR_DROP", 2000, npc, 0);
        } else {
            ctx.npc_set_invisible(npc, true);
            ctx.add_timer("LOOK_NEIGHBOR", 1000, npc, 0);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if creature != ctx.player {
            return;
        }
        if ctx.npc_id == LATANA {
            wake(ctx, creature, "CAMERA_1_0");
        } else if ctx.npc_script_value() == 0 {
            ctx.set_npc_script_value(1);
            let npc = ctx.npc;
            ctx.add_timer("SET_VISIBLE", 1000, npc, 0);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.is_oid_dead(npc) {
            return;
        }
        if ctx.npc_id != LATANA {
            strike_back(ctx.world, npc, player);
            return;
        }
        wake(ctx, player, "CAMERA_2_0");
        if ctx.npc_hp_ratio() < 0.3 && ctx.npc_script_value() == 0 {
            ctx.npc_do_cast(npc, npc, ANGER);
            ctx.set_npc_script_value(1);
            ctx.add_timer("LATANA_ANGER_RESET", 120_000, npc, 0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if ctx.npc_id != LATANA {
            let item = [SHIELD, HEALING_POTION][ctx.roll(2) as usize];
            let count = i64::from(ctx.roll(10) + 1);
            ctx.drop_item_from_npc(item, count);
            return;
        }
        ctx.spawn_in_instance(world, SUPPORTER, SUPPORTER_AT);
        let Some(at) = ctx.npc_location(npc) else {
            return;
        };
        if let Some(camera) = ctx.spawn_in_instance(world, CAMERA_2, at) {
            ctx.npc = camera;
            shoot(ctx, LAST_SHOT);
            ctx.npc = npc;
            ctx.add_timer("DEATH_1", 100, camera, 0);
        }
    }
}
