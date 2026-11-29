//! The three seed-and-nectar events: `events/SquashEvent`,
//! `events/WatermelonNinja` and `events/MerrySquashmas`. A seed item summons
//! a young plant; a nectar cast near it may grow it into a better one, which
//! is then cracked open for its drops. The large ones only yield to chrono
//! weapons.
//!
//! The plants stand still and never fight back (`setImmobilized`,
//! `disableCoreAI`), and the large ones start invulnerable.
//!
//! Java quirks kept:
//! - A nectar cast grows every plant of the event within sight of the
//!   caster (the skill-see scan), not just its target. Watermelon alone
//!   asks that the caster's target be the seed.
//! - The scripts answer whatever the dates; the seeds and nectar only come
//!   from the event's drops and multisells.
//! - Squash and Watermelon both answer Buzz the Cat's (31860) first talk;
//!   Watermelon registers second, so its page is the one that shows.
//! - A large squash's invulnerability is set by the previous hit: a chrono
//!   hit clears it after the blow (which an invulnerable squash blocks), so
//!   the next blows land, and any other weapon puts it back the same way.
//! - Merry Squashmas' grow roll under 5 spawns both the best and the middle
//!   squash.
//! - A watermelon's barks fire on any skill it sees, nectar or not.
//! - A watermelon hit without a weapon (or a honey one without a chrono
//!   weapon) loses 30 HP down to 0 without dying; the next hit kills it.
//!
//! Not kept:
//! - Java runs these listeners asynchronously; here they run in line, after
//!   the hit or cast that fired them.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::components::combat::{CoreAiDisabled, Immobilized};
use crate::world::World;

/// The chrono weapons.
const CHRONO_LIST: [i32; 5] = [4202, 5133, 5817, 7058, 8350];
/// Buzz the Cat.
const BUZZ: [i32; 1] = [31860];

/// `getRandomEntry(lines)`, said as `NPC_GENERAL`.
fn say_random(world: &World, npc: i32, lines: &[&str]) {
    let line = lines[world.roll(lines.len() as i32) as usize];
    crate::game_loop::npc::say::npc_say_text(world, npc, line);
}

/// `setInvul`.
fn set_invul(world: &mut World, npc: i32, invul: bool) {
    crate::game_loop::helpers::update_admin_flags(world, npc, |f| f.invul = invul);
}

/// `setImmobilized(true)` + `disableCoreAI(true)`.
fn freeze(world: &mut World, npc: i32) {
    world
        .objects
        .add_components(&npc, (Immobilized, CoreAiDisabled));
}

fn status_update(world: &World, npc: i32) {
    let Some(v) = world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&npc)
    else {
        return;
    };
    let pkt = crate::network::server_packets::status_update(
        npc,
        &[
            (
                crate::network::server_packets::status_update_type::MAX_HP,
                v.max_hp,
            ),
            (
                crate::network::server_packets::status_update_type::CUR_HP,
                v.cur_hp as i32,
            ),
        ],
    );
    crate::game_loop::net::broadcast::broadcast_from(world, npc, &pkt);
}

/// `getStatus().setCurrentHp(hp)`: no death, even at 0.
fn set_current_hp(world: &mut World, npc: i32, hp: f64) {
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&npc)
    {
        v.cur_hp = hp.clamp(0.0, f64::from(v.max_hp));
    }
    status_update(world, npc);
}

fn current_hp(world: &World, npc: i32) -> f64 {
    world
        .objects
        .get_component::<crate::model::components::stats::Vitals>(&npc)
        .map_or(0.0, |v| v.cur_hp)
}

/// `getStatus().reduceHp(value, attacker)`: the HP cut alone, no damage
/// events; blocked while invulnerable, and death at 0.
fn reduce_hp(world: &mut World, npc: i32, attacker: i32, value: f64) {
    if crate::game_loop::helpers::is_dead(world, npc)
        || world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&npc)
            .is_some_and(|f| f.invul)
    {
        return;
    }
    let hp = (current_hp(world, npc) - value).max(0.0);
    set_current_hp(world, npc, hp);
    if hp <= 0.0 {
        crate::game_loop::npc::npc_do_die(world, npc, attacker);
    }
}

/// `addSpawn(id, npc's spot, false, despawn)` + `npc.deleteMe()`, from a
/// spot read before the delete (Java keeps the deleted NPC's coordinates).
fn spawn_next(world: &mut World, at: (i32, i32, i32, i32), old: i32, id: i32, despawn_ms: i64) {
    let (x, y, z, heading) = at;
    if let Some(oid) = crate::game_loop::npc::spawn_npc_at(world, id, x, y, z, heading) {
        crate::game_loop::npc::introduce_npc(world, oid);
        crate::game_loop::time::schedule_in_ms(
            world,
            despawn_ms,
            crate::scheduler::ScheduledTask::DespawnNpc { npc_oid: oid },
        );
    }
    crate::game_loop::npc::despawn_npc_by_oid(world, old);
}

fn spot(world: &World, npc: i32) -> Option<(i32, i32, i32, i32)> {
    crate::game_loop::space::position::maybe_position(world, npc)
        .map(|p| (p.x, p.y, p.z, p.heading))
}

/// The squash scripts' `dropItem`: each line of the plant's, skipped on a
/// coin flip, then rolled; a graded item drops once and ends the drops, any
/// other drops 1 to 3 and ends them on another coin flip.
fn squash_drops(ctx: &mut QuestCtx, table: &[(i32, i32, i32)]) {
    for &(id, item_id, chance) in table {
        if id != ctx.npc_id {
            continue;
        }
        if ctx.world.roll(2) == 0 {
            continue;
        }
        if ctx.world.roll(100) < chance {
            let graded = ctx.world.data.item_data.get(item_id).is_some_and(|t| {
                t.crystal_type != crate::data::item_data::kinds::CrystalType::None
            });
            if graded {
                ctx.monster_drop_item(item_id, 1);
                break;
            }
            let count = 1 + ctx.world.roll(3);
            ctx.monster_drop_item(item_id, i64::from(count));
            if ctx.world.roll(2) == 0 {
                break;
            }
        }
    }
}

const SQUASH_LIST: [i32; 6] = [12774, 12775, 12776, 12777, 12778, 12779];
const LARGE_SQUASH_LIST: [i32; 2] = [12778, 12779];
const NECTAR_SKILL: i32 = 2005;
const SQUASH_NOCHRONO_TEXT: [&str; 5] = [
    "You cannot kill me without Chrono",
    "Hehe...keep trying...",
    "Nice try...",
    "Tired ?",
    "Go go ! haha...",
];
const SQUASH_CHRONO_TEXT: [&str; 5] = [
    "Arghh... Chrono weapon...",
    "My end is coming...",
    "Please leave me!",
    "Heeellpppp...",
    "Somebody help me please...",
];
const SQUASH_NECTAR_TEXT: [&str; 6] = [
    "Yummie... Nectar...",
    "Plase give me more...",
    "Hmmm.. More.. I need more...",
    "I would like you more, if you give me more...",
    "Hmmmmmmm...",
    "My favourite...",
];

/// `events/SquashEvent`.
pub struct SquashEvent;

impl QuestScript for SquashEvent {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SquashEvent"
    }
    fn html_dir(&self) -> &'static str {
        "events/SquashEvent"
    }
    fn start_npcs(&self) -> &[i32] {
        &BUZZ
    }
    fn talk_npcs(&self) -> &[i32] {
        &BUZZ
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &BUZZ
    }
    fn kill_npcs(&self) -> &[i32] {
        &SQUASH_LIST
    }
    fn attack_npcs(&self) -> &[i32] {
        &SQUASH_LIST
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SQUASH_LIST
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &SQUASH_LIST
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        freeze(ctx.world, ctx.npc);
        if LARGE_SQUASH_LIST.contains(&ctx.npc_id) {
            set_invul(ctx.world, ctx.npc, true);
        }
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !LARGE_SQUASH_LIST.contains(&ctx.npc_id) {
            return;
        }
        if CHRONO_LIST.contains(&ctx.equipped_weapon_id()) {
            if ctx.world.roll(100) < 20 {
                say_random(ctx.world, ctx.npc, &SQUASH_CHRONO_TEXT);
            }
            set_invul(ctx.world, ctx.npc, false);
            reduce_hp(ctx.world, ctx.npc, ctx.player, 10.0);
        } else {
            if ctx.world.roll(100) < 20 {
                say_random(ctx.world, ctx.npc, &SQUASH_NOCHRONO_TEXT);
            }
            set_invul(ctx.world, ctx.npc, true);
        }
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id != NECTAR_SKILL {
            return;
        }
        let (medium, high) = match ctx.npc_id {
            12774 => (12775, 12776),
            12777 => (12778, 12779),
            _ => return,
        };
        let Some(at) = spot(ctx.world, ctx.npc) else {
            return;
        };
        let random = ctx.world.roll(100);
        if random < 10 {
            spawn_next(ctx.world, at, ctx.npc, medium, 60_000);
        } else if random < 30 {
            spawn_next(ctx.world, at, ctx.npc, high, 60_000);
        } else if ctx.world.roll(100) < 30 {
            say_random(ctx.world, ctx.npc, &SQUASH_NECTAR_TEXT);
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        squash_drops(ctx, &SQUASH_DROPLIST);
    }
}

const SQUASHMAS_LIST: [i32; 8] = [13399, 13400, 13401, 13402, 13403, 13404, 13405, 13406];
const LARGE_SQUASHMAS_LIST: [i32; 4] = [13403, 13404, 13405, 13406];
const SNOWY_NECTAR_SKILL: i32 = 17110;
/// Santa Claus.
const SQUASHMAS_MANAGER: [i32; 1] = [33888];

/// `events/MerrySquashmas`: the Squash Event with snowy squashes and Santa.
pub struct MerrySquashmas;

impl QuestScript for MerrySquashmas {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "MerrySquashmas"
    }
    fn html_dir(&self) -> &'static str {
        "events/MerrySquashmas"
    }
    fn start_npcs(&self) -> &[i32] {
        &SQUASHMAS_MANAGER
    }
    fn talk_npcs(&self) -> &[i32] {
        &SQUASHMAS_MANAGER
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &SQUASHMAS_MANAGER
    }
    fn kill_npcs(&self) -> &[i32] {
        &SQUASHMAS_LIST
    }
    fn attack_npcs(&self) -> &[i32] {
        &SQUASHMAS_LIST
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SQUASHMAS_LIST
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &SQUASHMAS_LIST
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        freeze(ctx.world, ctx.npc);
        if LARGE_SQUASHMAS_LIST.contains(&ctx.npc_id) {
            set_invul(ctx.world, ctx.npc, true);
        }
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !LARGE_SQUASHMAS_LIST.contains(&ctx.npc_id) {
            return;
        }
        if CHRONO_LIST.contains(&ctx.equipped_weapon_id()) {
            if ctx.world.roll(100) < 20 {
                say_random(ctx.world, ctx.npc, &SQUASH_CHRONO_TEXT);
            }
            set_invul(ctx.world, ctx.npc, false);
            reduce_hp(ctx.world, ctx.npc, ctx.player, 10.0);
        } else {
            if ctx.world.roll(100) < 20 {
                say_random(ctx.world, ctx.npc, &SQUASH_NOCHRONO_TEXT);
            }
            set_invul(ctx.world, ctx.npc, true);
        }
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if skill_id != SNOWY_NECTAR_SKILL {
            return;
        }
        let (low, medium, high) = match ctx.npc_id {
            13399 => (13402, 13401, 13400),
            13403 => (13406, 13405, 13404),
            _ => return,
        };
        let Some(at) = spot(ctx.world, ctx.npc) else {
            return;
        };
        let random = ctx.world.roll(100);
        // No `else`: under 5 both the best and the middle squash come.
        if random < 5 {
            spawn_next(ctx.world, at, ctx.npc, low, 60_000);
        }
        if random < 10 {
            spawn_next(ctx.world, at, ctx.npc, medium, 60_000);
        } else if random < 30 {
            spawn_next(ctx.world, at, ctx.npc, high, 60_000);
        } else if ctx.world.roll(100) < 30 {
            say_random(ctx.world, ctx.npc, &SQUASH_NECTAR_TEXT);
        }
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        squash_drops(ctx, &SQUASHMAS_DROPLIST);
    }
}

const INITIAL_WATERMELONS: [i32; 2] = [13271, 13275];
const WATERMELONS_LIST: [i32; 3] = [13272, 13273, 13274];
const HONEY_WATERMELONS_LIST: [i32; 3] = [13276, 13277, 13278];
const ALL_WATERMELONS: [i32; 8] = [13271, 13275, 13272, 13273, 13274, 13276, 13277, 13278];
const GROWN_WATERMELONS: [i32; 6] = [13272, 13273, 13274, 13276, 13277, 13278];
const INITIAL_SPAWN_TEXT: [&str; 7] = [
    "What are you looking at?",
    "Are you my mommy?",
    "If you raise me well, you'll get prizes! Or not...",
    "Impressive, aren't?",
    "Obey me!!",
    "Ta-da! Here i am",
    "Please! Give me some nectar! I'm hungry!",
];
const EVOLVE_SPAWN_TEXT: [&str; 4] = [
    "Look at you, you managed to evolve me!",
    "Come, kill me if you can...",
    "Are you feeling lucky today?",
    "You wouldn't be able to hit a poor watermelon, would you?",
];
const DIE_TEXT: [&str; 4] = [
    "Now look at that!!, you're done!",
    "I'm not afraid of you.",
    "Better luck next time",
    "Argh, are you happy? Beating a poor watermelon...",
];
const WATERMELON_NOCHRONO_TEXT: [&str; 5] = [
    "You cannot kill me without... Chrono",
    "Hehe... keep trying...",
    "Nice try...",
    "Tired?",
    "Go go! haha...",
];
const WATERMELON_CHRONO_TEXT: [&str; 5] = [
    "Arghh... Chrono weapon...",
    "My end is coming...",
    "Please leave me!",
    "Heeellpppp...",
    "Somebody help me please...",
];
const INITIAL_WATERMELONS_TEXT: [&str; 4] = [
    "Dont hit me! Gimme a nectar!!",
    "There's no point in hitting me...\nyou know what to do...",
    "Stop hitting me, i need nectar!!",
    "God... ok, continue hitting me...",
];
const WATERMELON_TEXT: [&str; 5] = [
    "Arghh you are killing me...",
    "My end is coming...",
    "Please leave me!",
    "Heeellpppp...",
    "Somebody help me please...",
];
const WATERMELON_NECTAR_TEXT: [&str; 5] = [
    "Plase give me more...",
    "Hmmm.. More.. I need more...",
    "I would like you more, if you give me more...",
    "Hmmmmmmm...",
    "My favourite...",
];

/// `events/WatermelonNinja`.
pub struct WatermelonNinja;

fn watermelon_drops(npc_id: i32) -> &'static [(i32, f64, i64)] {
    match npc_id {
        13272 => &WATERMELON_DROPS_13272,
        13273 => &WATERMELON_DROPS_13273,
        13274 => &WATERMELON_DROPS_13274,
        13276 => &WATERMELON_DROPS_13276,
        13277 => &WATERMELON_DROPS_13277,
        13278 => &WATERMELON_DROPS_13278,
        _ => &[],
    }
}

impl QuestScript for WatermelonNinja {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "WatermelonNinja"
    }
    fn html_dir(&self) -> &'static str {
        "events/WatermelonNinja"
    }
    fn start_npcs(&self) -> &[i32] {
        &BUZZ
    }
    fn talk_npcs(&self) -> &[i32] {
        &BUZZ
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &BUZZ
    }
    fn kill_npcs(&self) -> &[i32] {
        &GROWN_WATERMELONS
    }
    fn attack_npcs(&self) -> &[i32] {
        &ALL_WATERMELONS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &ALL_WATERMELONS
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &INITIAL_WATERMELONS
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_event(&self, _ctx: &mut QuestCtx, event: &str) -> Option<String> {
        (event == "31860-1.htm").then(|| event.to_string())
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        freeze(ctx.world, ctx.npc);
        set_invul(ctx.world, ctx.npc, true);
        if INITIAL_WATERMELONS.contains(&ctx.npc_id) {
            say_random(ctx.world, ctx.npc, &INITIAL_SPAWN_TEXT);
        } else {
            say_random(ctx.world, ctx.npc, &EVOLVE_SPAWN_TEXT);
        }
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        if INITIAL_WATERMELONS.contains(&ctx.npc_id) {
            if ctx.world.roll(100) < 80 {
                say_random(ctx.world, ctx.npc, &INITIAL_WATERMELONS_TEXT);
            }
            return;
        }
        let weapon = ctx.equipped_weapon_id();
        if weapon != 0
            && CHRONO_LIST.contains(&weapon)
            && HONEY_WATERMELONS_LIST.contains(&ctx.npc_id)
        {
            if ctx.world.roll(100) < 80 {
                say_random(ctx.world, ctx.npc, &WATERMELON_CHRONO_TEXT);
            }
            set_invul(ctx.world, ctx.npc, false);
            let hp = (current_hp(ctx.world, ctx.npc) - 30.0).max(1.0);
            set_current_hp(ctx.world, ctx.npc, hp);
        } else if weapon != 0 && WATERMELONS_LIST.contains(&ctx.npc_id) {
            if ctx.world.roll(100) < 80 {
                say_random(ctx.world, ctx.npc, &WATERMELON_TEXT);
            }
            set_invul(ctx.world, ctx.npc, false);
            let hp = (current_hp(ctx.world, ctx.npc) - 30.0).max(1.0);
            set_current_hp(ctx.world, ctx.npc, hp);
        } else {
            if ctx.world.roll(100) < 80 {
                say_random(ctx.world, ctx.npc, &WATERMELON_NOCHRONO_TEXT);
            }
            let hp = (current_hp(ctx.world, ctx.npc) - 30.0).max(0.0);
            set_current_hp(ctx.world, ctx.npc, hp);
        }
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if ctx.world.roll(100) < 80 {
            say_random(ctx.world, ctx.npc, &WATERMELON_NECTAR_TEXT);
        }
        let targeted = ctx.player_targets_npc();
        if skill_id != NECTAR_SKILL || !targeted {
            return;
        }
        let (low, medium, high) = match ctx.npc_id {
            13271 => (13274, 13273, 13272),
            13275 => (13278, 13277, 13276),
            _ => return,
        };
        let Some(at) = spot(ctx.world, ctx.npc) else {
            return;
        };
        let random = ctx.world.roll(100);
        let next = if random < 5 {
            low
        } else if random < 10 {
            medium
        } else if random < 30 {
            high
        } else {
            return;
        };
        let despawn = if next == 13274 || next == 13278 {
            30_000
        } else {
            180_000
        };
        spawn_next(ctx.world, at, ctx.npc, next, despawn);
        crate::game_loop::helpers::send_to_client(
            ctx.world,
            ctx.client_id,
            crate::network::server_packets::play_sound("ItemSound3.sys_sow_success"),
        );
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        let drops = watermelon_drops(ctx.npc_id);
        if drops.is_empty() {
            return;
        }
        let size = drops.len() as i32;
        let start = ctx.world.roll(size);
        // `Rnd.get(1, MAX_DROP_COUNT)` with a cap of 1.
        let max_drops = 1 + ctx.world.roll(1);
        let mut dropped = 0;
        for i in 0..size {
            if dropped >= max_drops {
                break;
            }
            let (item_id, chance, count) = drops[((start + i) % size) as usize];
            if f64::from(ctx.world.roll(100)) < chance {
                ctx.monster_drop_item(item_id, count);
                dropped += 1;
            }
        }
        say_random(ctx.world, ctx.npc, &DIE_TEXT);
    }
}

/// `SQUASH_DROPLIST` (npc, item, chance %), in Java's order.
const SQUASH_DROPLIST: [(i32, i32, i32); 125] = [
    (12775, 29011, 70), // Class_Buff_Scroll_1st
    (12775, 29584, 60), // Angel_Cat_Blessing_Chest
    (12775, 1539, 70),  // Major_Healing_Potion
    (12775, 49080, 60), // Rice_Cake_of_Fighting_Spirit
    (12775, 29648, 50), // XP_SP_Scroll_Normal
    (12775, 29519, 40), // XP_SP_Scroll_Medium
    (12775, 1880, 50),  // Steel
    (12775, 1877, 50),  // Adamantite_Nugget
    (12775, 1876, 50),  // Mithril_Ore
    (12775, 1882, 50),  // Leather
    (12775, 1879, 50),  // Cokes
    (12775, 1881, 50),  // Coarse_Bone_Powder
    (12775, 1875, 50),  // Stone_of_Purity
    (12775, 2060, 50),  // Stormbringer_Blade
    (12775, 2068, 50),  // Stick_of_Faith_Shaft
    (12775, 4096, 50),  // Sealed_Blue_Wolf_Glove_Fabric
    (12775, 4090, 50),  // Sealed_Blue_Wolf_Boot_Design
    (12775, 4073, 50),  // Sealed_Avadon_Glove_Fragment
    (12775, 4098, 50),  // Sealed_Avadon_Boot_Design
    (12775, 2075, 50),  // Orcish_Glaive_Blade
    (12775, 2059, 50),  // Flamberge_Blade
    (12775, 2074, 50),  // Crystallized_Ice_Bow_Shaft
    (12775, 2067, 50),  // Crystal_Staff_Head
    (12775, 4080, 50),  // Blue_Wolf_Gaiter_Material
    (12775, 2063, 50),  // Battle_Axe_Head
    (12775, 2301, 50),  // Recipe_Battle_Axe
    (12775, 4982, 50),  // Recipe_Blue_Wolf_Gaiters
    (12775, 2305, 50),  // Recipe_Crystal_Staff
    (12775, 2312, 50),  // Recipe_Crystallized_Ice_Bow
    (12775, 3017, 50),  // Recipe_Divine_Gloves
    (12775, 2234, 50),  // Recipe_Divine_Stockings
    (12775, 2297, 50),  // Recipe_Flamberge
    (12775, 3012, 50),  // Recipe_Full_Plate_Helmet
    (12775, 3019, 50),  // Recipe_Full_Plate_Shield
    (12775, 2317, 50),  // Recipe_Orcish_Glaive
    (12775, 4959, 50),  // Recipe_Sealed_Avadon_Boots
    (12775, 4953, 50),  // Recipe_Sealed_Avadon_Gloves
    (12775, 4992, 50),  // Recipe_Sealed_Blue_Wolf_Boots
    (12775, 4998, 50),  // Recipe_Sealed_Blue_Wolf_Gloves
    (12775, 2306, 50),  // Recipe_Stick_of_Faith
    (12775, 2298, 50),  // Recipe_Stormbringer
    (12776, 29011, 70), // Class_Buff_Scroll_1st
    (12776, 29584, 60), // Angel_Cat_Blessing_Chest
    (12776, 1539, 70),  // Major_Healing_Potion
    (12776, 49080, 60), // Rice_Cake_of_Fighting_Spirit
    (12776, 29648, 50), // XP_SP_Scroll_Normal
    (12776, 1870, 50),  // Coal
    (12776, 1872, 50),  // Animal_Bone
    (12776, 1865, 50),  // Varnish
    (12776, 2287, 50),  // Recipe_Atuba_Hammer
    (12776, 2267, 50),  // Recipe_Gastraphetes
    (12776, 2276, 50),  // Recipe_Maingauche
    (12776, 2289, 50),  // Recipe_Staff_of_Life
    (12776, 2272, 50),  // Recipe_Sword_of_Revolution
    (12776, 2049, 50),  // Atuba_Hammer_Head
    (12776, 2029, 50),  // Gastraphetes_Shaft
    (12776, 2038, 50),  // Maingauche_Edge
    (12776, 2051, 50),  // Staff_of_Life_Shaft
    (12776, 2034, 50),  // Sword_of_Revolution_Blade
    (12778, 160, 5),    // Battle_Axe
    (12778, 192, 5),    // Crystal_Staff
    (12778, 281, 5),    // Crystallized_Ice_Bow
    (12778, 71, 5),     // Flamberge
    (12778, 298, 5),    // Orcish_Glaive
    (12778, 193, 5),    // Stick_of_Faith
    (12778, 72, 5),     // Stormbringer
    (12778, 2463, 5),   // Divine_Gloves
    (12778, 473, 5),    // Divine_Stockings
    (12778, 442, 5),    // Divine_Tunic
    (12778, 401, 5),    // Drake_Leather_Armor
    (12778, 2437, 5),   // Drake_Leather_Boots
    (12778, 356, 5),    // Full_Plate_Armor
    (12778, 2414, 5),   // Full_Plate_Helmet
    (12778, 2497, 5),   // Full_Plate_Shield
    (12778, 29698, 50), // Class_Buff_Scroll_2nd
    (12778, 29584, 50), // Angel_Cat_Blessing_Chest
    (12778, 1538, 50),  // Blessed_Scroll_of_Escape
    (12778, 3936, 50),  // Blessed_Scroll_of_Resurrection
    (12778, 5592, 50),  // Greater_CP_Potion
    (12778, 1540, 50),  // Quick_Healing_Potion
    (12778, 49081, 50), // Rice_Cake_of_Flaming_Fighting_Spirit
    (12778, 49518, 50), // Special_Pirate_Fruit
    (12778, 29010, 50), // XP_SP_Scroll_High
    (12778, 29519, 50), // XP_SP_Scroll_Medium
    (12778, 1459, 50),  // Crystal_C
    (12778, 952, 50),   // Scroll_Enchant_Armor_C
    (12778, 951, 50),   // Scroll_Enchant_Weapon_C
    (12778, 29014, 70), // Scroll_Dance_of_Fire
    (12778, 29013, 70), // Scroll_Hunter_Song
    (12778, 1890, 50),  // Mithril_Alloy
    (12778, 4041, 50),  // Mold_Hardener
    (12778, 1893, 50),  // Oriharukon
    (12778, 1886, 50),  // Silver_Mold
    (12779, 187, 20),   // Atuba_Hammer
    (12779, 278, 20),   // Gastraphetes
    (12779, 224, 20),   // Maingauche
    (12779, 189, 20),   // Staff_of_Life
    (12779, 129, 20),   // Sword_of_Revolution
    (12779, 294, 20),   // War_Pick
    (12779, 29011, 50), // Class_Buff_Scroll_1st
    (12779, 29698, 50), // Class_Buff_Scroll_2nd
    (12779, 29584, 50), // Angel_Cat_Blessing_Chest
    (12779, 5592, 50),  // Greater_CP_Potion
    (12779, 49080, 50), // Rice_Cake_of_Fighting_Spirit
    (12779, 49518, 50), // Special_Pirate_Fruit
    (12779, 29010, 50), // XP_SP_Scroll_High
    (12779, 29519, 50), // XP_SP_Scroll_Medium
    (12779, 1458, 50),  // Crystal_D
    (12779, 956, 50),   // Scroll_Enchant_Armor_D
    (12779, 955, 50),   // Scroll_Enchant_Weapon_D
    (12779, 3929, 70),  // Scroll_Acumen
    (12779, 49435, 70), // Scroll_Berserker_Spirit
    (12779, 29690, 70), // Scroll_Blessed_Body
    (12779, 3927, 70),  // Scroll_Death_Whisper
    (12779, 3926, 70),  // Scroll_Guidance
    (12779, 3930, 70),  // Scroll_Haste
    (12779, 29689, 70), // Scroll_Magic_Barrier
    (12779, 4218, 70),  // Scroll_Mana_Regeneration
    (12779, 29688, 70), // Scroll_Regeneration
    (12779, 4042, 50),  // Enria
    (12779, 1890, 50),  // Mithril_Alloy
    (12779, 4041, 50),  // Mold_Hardener
    (12779, 4040, 50),  // Mold_Lubricant
    (12779, 1886, 50),  // Silver_Mold
    (12779, 1887, 50),  // Varnish_of_Purity
];
/// `SQUASHMAS_DROPLIST` (npc, item, chance %), in Java's order.
const SQUASHMAS_DROPLIST: [(i32, i32, i32); 216] = [
    (13401, 29011, 70), // Class_Buff_Scroll_1st
    (13401, 29584, 60), // Angel_Cat_Blessing_Chest
    (13401, 1539, 70),  // Major_Healing_Potion
    (13401, 49080, 60), // Rice_Cake_of_Fighting_Spirit
    (13401, 29648, 50), // XP_SP_Scroll_Normal
    (13401, 29519, 40), // XP_SP_Scroll_Medium
    (13401, 1880, 50),  // Steel
    (13401, 1877, 50),  // Adamantite_Nugget
    (13401, 1876, 50),  // Mithril_Ore
    (13401, 1882, 50),  // Leather
    (13401, 1879, 50),  // Cokes
    (13401, 1881, 50),  // Coarse_Bone_Powder
    (13401, 1875, 50),  // Stone_of_Purity
    (13401, 2060, 50),  // Stormbringer_Blade
    (13401, 2068, 50),  // Stick_of_Faith_Shaft
    (13401, 4096, 50),  // Sealed_Blue_Wolf_Glove_Fabric
    (13401, 4090, 50),  // Sealed_Blue_Wolf_Boot_Design
    (13401, 4073, 50),  // Sealed_Avadon_Glove_Fragment
    (13401, 4098, 50),  // Sealed_Avadon_Boot_Design
    (13401, 2075, 50),  // Orcish_Glaive_Blade
    (13401, 2059, 50),  // Flamberge_Blade
    (13401, 2074, 50),  // Crystallized_Ice_Bow_Shaft
    (13401, 2067, 50),  // Crystal_Staff_Head
    (13401, 4080, 50),  // Blue_Wolf_Gaiter_Material
    (13401, 2063, 50),  // Battle_Axe_Head
    (13401, 2301, 50),  // Recipe_Battle_Axe
    (13401, 4982, 50),  // Recipe_Blue_Wolf_Gaiters
    (13401, 2305, 50),  // Recipe_Crystal_Staff
    (13401, 2312, 50),  // Recipe_Crystallized_Ice_Bow
    (13401, 3017, 50),  // Recipe_Divine_Gloves
    (13401, 2234, 50),  // Recipe_Divine_Stockings
    (13401, 2297, 50),  // Recipe_Flamberge
    (13401, 3012, 50),  // Recipe_Full_Plate_Helmet
    (13401, 3019, 50),  // Recipe_Full_Plate_Shield
    (13401, 2317, 50),  // Recipe_Orcish_Glaive
    (13401, 4959, 50),  // Recipe_Sealed_Avadon_Boots
    (13401, 4953, 50),  // Recipe_Sealed_Avadon_Gloves
    (13401, 4992, 50),  // Recipe_Sealed_Blue_Wolf_Boots
    (13401, 4998, 50),  // Recipe_Sealed_Blue_Wolf_Gloves
    (13401, 2306, 50),  // Recipe_Stick_of_Faith
    (13401, 2298, 50),  // Recipe_Stormbringer
    (13400, 29011, 70), // Class_Buff_Scroll_1st
    (13400, 29584, 60), // Angel_Cat_Blessing_Chest
    (13400, 1539, 70),  // Major_Healing_Potion
    (13400, 49080, 60), // Rice_Cake_of_Fighting_Spirit
    (13400, 29648, 50), // XP_SP_Scroll_Normal
    (13400, 1870, 50),  // Coal
    (13400, 1872, 50),  // Animal_Bone
    (13400, 1865, 50),  // Varnish
    (13400, 2287, 50),  // Recipe_Atuba_Hammer
    (13400, 2267, 50),  // Recipe_Gastraphetes
    (13400, 2276, 50),  // Recipe_Maingauche
    (13400, 2289, 50),  // Recipe_Staff_of_Life
    (13400, 2272, 50),  // Recipe_Sword_of_Revolution
    (13400, 2049, 50),  // Atuba_Hammer_Head
    (13400, 2029, 50),  // Gastraphetes_Shaft
    (13400, 2038, 50),  // Maingauche_Edge
    (13400, 2051, 50),  // Staff_of_Life_Shaft
    (13400, 2034, 50),  // Sword_of_Revolution_Blade
    (13402, 160, 5),    // Battle_Axe
    (13402, 192, 5),    // Crystal_Staff
    (13402, 281, 5),    // Crystallized_Ice_Bow
    (13402, 71, 5),     // Flamberge
    (13402, 298, 5),    // Orcish_Glaive
    (13402, 193, 5),    // Stick_of_Faith
    (13402, 72, 5),     // Stormbringer
    (13402, 2463, 5),   // Divine_Gloves
    (13402, 473, 5),    // Divine_Stockings
    (13402, 442, 5),    // Divine_Tunic
    (13402, 401, 5),    // Drake_Leather_Armor
    (13402, 2437, 5),   // Drake_Leather_Boots
    (13402, 356, 5),    // Full_Plate_Armor
    (13402, 2414, 5),   // Full_Plate_Helmet
    (13402, 2497, 5),   // Full_Plate_Shield
    (13402, 29698, 50), // Class_Buff_Scroll_2nd
    (13402, 29584, 50), // Angel_Cat_Blessing_Chest
    (13402, 1538, 50),  // Blessed_Scroll_of_Escape
    (13402, 3936, 50),  // Blessed_Scroll_of_Resurrection
    (13402, 5592, 50),  // Greater_CP_Potion
    (13402, 1540, 50),  // Quick_Healing_Potion
    (13402, 49081, 50), // Rice_Cake_of_Flaming_Fighting_Spirit
    (13402, 49518, 50), // Special_Pirate_Fruit
    (13402, 29010, 50), // XP_SP_Scroll_High
    (13402, 29519, 50), // XP_SP_Scroll_Medium
    (13402, 1459, 50),  // Crystal_C
    (13402, 952, 50),   // Scroll_Enchant_Armor_C
    (13402, 951, 50),   // Scroll_Enchant_Weapon_C
    (13402, 29014, 70), // Scroll_Dance_of_Fire
    (13402, 29013, 70), // Scroll_Hunter_Song
    (13402, 1890, 50),  // Mithril_Alloy
    (13402, 4041, 50),  // Mold_Hardener
    (13402, 1893, 50),  // Oriharukon
    (13402, 1886, 50),  // Silver_Mold
    (13404, 187, 20),   // Atuba_Hammer
    (13404, 278, 20),   // Gastraphetes
    (13404, 224, 20),   // Maingauche
    (13404, 189, 20),   // Staff_of_Life
    (13404, 129, 20),   // Sword_of_Revolution
    (13404, 294, 20),   // War_Pick
    (13404, 29011, 50), // Class_Buff_Scroll_1st
    (13404, 29698, 50), // Class_Buff_Scroll_2nd
    (13404, 29584, 50), // Angel_Cat_Blessing_Chest
    (13404, 5592, 50),  // Greater_CP_Potion
    (13404, 49080, 50), // Rice_Cake_of_Fighting_Spirit
    (13404, 49518, 50), // Special_Pirate_Fruit
    (13404, 29010, 50), // XP_SP_Scroll_High
    (13404, 29519, 50), // XP_SP_Scroll_Medium
    (13404, 1458, 50),  // Crystal_D
    (13404, 956, 50),   // Scroll_Enchant_Armor_D
    (13404, 955, 50),   // Scroll_Enchant_Weapon_D
    (13404, 3929, 70),  // Scroll_Acumen
    (13404, 49435, 70), // Scroll_Berserker_Spirit
    (13404, 29690, 70), // Scroll_Blessed_Body
    (13404, 3927, 70),  // Scroll_Death_Whisper
    (13404, 3926, 70),  // Scroll_Guidance
    (13404, 3930, 70),  // Scroll_Haste
    (13404, 29689, 70), // Scroll_Magic_Barrier
    (13404, 4218, 70),  // Scroll_Mana_Regeneration
    (13404, 29688, 70), // Scroll_Regeneration
    (13404, 4042, 50),  // Enria
    (13404, 1890, 50),  // Mithril_Alloy
    (13404, 4041, 50),  // Mold_Hardener
    (13404, 4040, 50),  // Mold_Lubricant
    (13404, 1886, 50),  // Silver_Mold
    (13404, 1887, 50),  // Varnish_of_Purity
    (13405, 29011, 70), // Class_Buff_Scroll_1st
    (13405, 29584, 60), // Angel_Cat_Blessing_Chest
    (13405, 5592, 60),  // Greater_CP_Potion
    (13405, 1540, 60),  // Quick_Healing_Potion
    (13405, 49080, 60), // Rice_Cake_of_Fighting_Spirit
    (13405, 1877, 50),  // Adamantite_Nugget
    (13405, 4043, 50),  // Asofe
    (13405, 1881, 50),  // Coarse_Bone_Powder
    (13405, 1879, 50),  // Cokes
    (13405, 1885, 50),  // High_grade_Suede
    (13405, 1876, 50),  // Mithril_Ore
    (13405, 4039, 50),  // Mold_Glue
    (13405, 1874, 50),  // Oriharukon_Ore
    (13405, 1880, 50),  // Steel
    (13405, 1883, 50),  // Steel_Mold
    (13405, 1875, 50),  // Stone_of_Purity
    (13405, 1889, 50),  // Synthetic_Braid
    (13405, 1888, 50),  // Synthetic_Cokes
    (13405, 1887, 50),  // Varnish_of_Purity
    (13405, 4071, 50),  // Avadon_Robe_Fabric
    (13405, 5530, 50),  // Berserker_Blade_Edge
    (13405, 4078, 50),  // Blue_Wolf_Breastplate_Part
    (13405, 2107, 50),  // Dark_Screamer_Edge
    (13405, 1988, 50),  // Divine_Tunic_Fabric
    (13405, 2121, 50),  // Eminence_Bow_Shaft
    (13405, 2108, 50),  // Fisted_Blade_Piece
    (13405, 1986, 50),  // Full_Plate_Armor_Temper
    (13405, 2093, 50),  // Poleaxe_Blade
    (13405, 2109, 50),  // Sage_Staff_Head
    (13405, 4072, 50),  // Sealed_Avadon_Circlet_Pattern
    (13405, 4088, 50),  // Sealed_Blue_Wolf_Helmet_Design
    (13405, 4089, 50),  // Sealed_Doom_Helmet_Design
    (13405, 2095, 50),  // Sword_of_Nightmare_Blade
    (13405, 4951, 50),  // Recipe_Avadon_Robe
    (13405, 5436, 50),  // Recipe_Berserker_Blade
    (13405, 4981, 50),  // Recipe_Blue_Wolf_Breastplate
    (13405, 2345, 50),  // Recipe_Dark_Screamer
    (13405, 2233, 50),  // Recipe_Divine_Tunic
    (13405, 2359, 50),  // Recipe_Eminence_Bow
    (13405, 2346, 50),  // Recipe_Fisted_Blade
    (13405, 2231, 50),  // Recipe_Full_Plate_Armor
    (13405, 2330, 50),  // Recipe_Homunkulus_Sword
    (13405, 4985, 50),  // Recipe_Leather_Armor_of_Doom
    (13405, 2331, 50),  // Recipe_Poleaxe
    (13405, 2341, 50),  // Recipe_Sage_Staff
    (13405, 4952, 50),  // Recipe_Sealed_Avadon_Circlet
    (13405, 4990, 50),  // Recipe_Sealed_Blue_Wolf_Helmet
    (13405, 4991, 50),  // Recipe_Sealed_Doom_Helmet
    (13405, 2333, 50),  // Recipe_Sword_of_Nightmare
    (13406, 5286, 5),   // Berserker_Blade
    (13406, 233, 5),    // Dark_Screamer
    (13406, 286, 5),    // Eminence_Bow
    (13406, 265, 5),    // Fisted_Blade
    (13406, 84, 5),     // Homunkulus_Sword
    (13406, 95, 5),     // Poleaxe
    (13406, 200, 5),    // Sage_Staff
    (13406, 134, 5),    // Sword_of_Nightmare
    (13406, 2406, 5),   // Avadon_Robe
    (13406, 358, 5),    // Blue_Wolf_Breastplate
    (13406, 2380, 5),   // Blue_Wolf_Gaiters
    (13406, 2392, 5),   // Leather_Armor_of_Doom
    (13406, 600, 10),   // Sealed_Avadon_Boots
    (13406, 2415, 10),  // Sealed_Avadon_Circlet
    (13406, 2464, 10),  // Sealed_Avadon_Gloves
    (13406, 2439, 10),  // Sealed_Blue_Wolf_Boots
    (13406, 2487, 10),  // Sealed_Blue_Wolf_Gloves
    (13406, 2416, 10),  // Sealed_Blue_Wolf_Helmet
    (13406, 601, 10),   // Sealed_Doom_Boots
    (13406, 2475, 10),  // Sealed_Doom_Gloves
    (13406, 2417, 10),  // Sealed_Doom_Helmet
    (13406, 29698, 50), // Class_Buff_Scroll_2nd
    (13406, 29584, 50), // Angel_Cat_Blessing_Chest
    (13406, 1538, 50),  // Blessed_Scroll_of_Escape
    (13406, 3936, 50),  // Blessed_Scroll_of_Resurrection
    (13406, 29022, 30), // Blessed_Scroll_Enchant_Armor_C
    (13406, 29020, 30), // Blessed_Scroll_Enchant_Armor_D
    (13406, 29021, 20), // Blessed_Scroll_Enchant_Weapon_C
    (13406, 29019, 20), // Blessed_Scroll_Enchant_Weapon_D
    (13406, 1460, 50),  // Crystal_B
    (13406, 1459, 50),  // Crystal_C
    (13406, 5592, 50),  // Greater_CP_Potion
    (13406, 1539, 50),  // Major_Healing_Potion
    (13406, 1540, 70),  // Quick_Healing_Potion
    (13406, 49081, 60), // Rice_Cake_of_Flaming_Fighting_Spirit
    (13406, 29014, 60), // Scroll_Dance_of_Fire
    (13406, 29013, 60), // Scroll_Hunter_Song
    (13406, 952, 50),   // Scroll_Enchant_Armor_C
    (13406, 951, 40),   // Scroll_Enchant_Weapon_C
    (13406, 49518, 60), // Special_Pirate_Fruit
    (13406, 29010, 60), // XP_SP_Scroll_High
    (13406, 29519, 60), // XP_SP_Scroll_Medium
];
/// Watermelon 13272's drops: (item, chance %, count).
const WATERMELON_DROPS_13272: [(i32, f64, i64); 15] = [
    (1539, 70.0, 1),  // Top-grade HP Replenishing Potion
    (49080, 60.0, 1), // Rice Cake of Fighting Spirit
    (1870, 50.0, 1),  // Coal
    (1872, 50.0, 1),  // Animal Bone
    (1865, 50.0, 1),  // Varnish
    (2287, 50.0, 1),  // Recipe: Atuba Hammer (100%)
    (2267, 50.0, 1),  // Recipe: Gastraphetes (100%)
    (2276, 50.0, 1),  // Recipe: Maingauche (100%)
    (2289, 50.0, 1),  // Recipe: Staff of Life (100%)
    (2272, 50.0, 1),  // Recipe: Sword of Revolution (100%)
    (2049, 50.0, 1),  // Atuba Hammer Head
    (2029, 50.0, 1),  // Gastraphetes Shaft
    (2038, 50.0, 1),  // Maingauche Edge
    (2051, 50.0, 1),  // Staff of Life Shaft
    (2034, 50.0, 1),  // Sword of Revolution Blade
];
/// Watermelon 13273's drops: (item, chance %, count).
const WATERMELON_DROPS_13273: [(i32, f64, i64); 37] = [
    (1539, 70.0, 1),  // Top-grade HP Replenishing Potion
    (49080, 60.0, 1), // Rice Cake of Fighting Spirit
    (1880, 50.0, 1),  // Steel
    (1877, 50.0, 1),  // Adamantite Nugget
    (1876, 50.0, 1),  // Mithril Ore
    (1882, 50.0, 1),  // Leather
    (1879, 50.0, 1),  // Cokes
    (1881, 50.0, 1),  // Coarse Bone Powder
    (1875, 50.0, 1),  // Stone of Purity
    (2060, 50.0, 1),  // Stormbringer Blade
    (2068, 50.0, 1),  // Stick of Faith Shaft
    (4096, 50.0, 1),  // Sealed Blue Wolf Glove Fabric
    (4090, 50.0, 1),  // Sealed Blue Wolf Boot Design
    (4073, 50.0, 1),  // Sealed Avadon Glove Fragment
    (4098, 50.0, 1),  // Sealed Avadon Boots Design
    (2075, 50.0, 1),  // Orcish Glaive Blade
    (2059, 50.0, 1),  // Flamberge Blade
    (2074, 50.0, 1),  // Frozen Bow Shaft
    (2067, 50.0, 1),  // Crystal Staff Head
    (4080, 50.0, 1),  // Blue Wolf Gaiter Material
    (2063, 50.0, 1),  // Battle Axe Head
    (2301, 50.0, 1),  // Recipe: Battle Axe (100%)
    (4982, 50.0, 1),  // Recipe: Blue Wolf Gaiters (60%)
    (2305, 50.0, 1),  // Recipe: Crystal Staff (100%)
    (2312, 50.0, 1),  // Recipe: Frozen Bow (100%)
    (3017, 50.0, 1),  // Recipe: Divine Gloves (100%)
    (2234, 50.0, 1),  // Recipe: Divine Stockings (100%)
    (2297, 50.0, 1),  // Recipe: Flamberge (100%)
    (3012, 50.0, 1),  // Recipe: Full Plate Helmet (100%)
    (3019, 50.0, 1),  // Recipe: Full Plate Shield (100%)
    (2317, 50.0, 1),  // Recipe: Bec de Corbin (100%)
    (4959, 50.0, 1),  // Recipe: Sealed Avadon Boots (60%)
    (4953, 50.0, 1),  // Recipe: Sealed Avadon Gloves (60%)
    (4992, 50.0, 1),  // Recipe: Sealed Blue Wolf Boots (60%)
    (4998, 50.0, 1),  // Recipe: Sealed Blue Wolf Gloves (60%)
    (2306, 50.0, 1),  // Recipe: Stick of Faith (100%)
    (2298, 50.0, 1),  // Recipe: Stormbringer (100%)
];
/// Watermelon 13274's drops: (item, chance %, count).
const WATERMELON_DROPS_13274: [(i32, f64, i64); 28] = [
    (160, 5.0, 1),    // Battle Axe
    (192, 5.0, 1),    // Crystal Staff
    (281, 5.0, 1),    // Frozen Bow
    (71, 5.0, 1),     // Flamberge
    (298, 5.0, 1),    // Orcish Glaive
    (193, 5.0, 1),    // Stick of Faith
    (72, 5.0, 1),     // Stormbringer
    (2463, 5.0, 1),   // Divine Gloves
    (473, 5.0, 1),    // Divine Stockings
    (442, 5.0, 1),    // Divine Tunic
    (401, 5.0, 1),    // Drake Leather Armor
    (2437, 5.0, 1),   // Drake Leather Boots
    (356, 5.0, 1),    // Full Plate Armor
    (2414, 5.0, 1),   // Full Plate Helmet
    (2497, 5.0, 1),   // Full Plate Shield
    (1538, 50.0, 1),  // Improved Scroll of Escape
    (3936, 50.0, 1),  // Blessed Scroll of Resurrection
    (5592, 50.0, 1),  // Greater CP Potion
    (1540, 50.0, 1),  // High-grade HP Recovery Potion
    (49081, 50.0, 1), // XP Growth Scroll
    (49518, 50.0, 1), // Special Pirate Fruit
    (1459, 50.0, 1),  // C-grade Crystal
    (952, 50.0, 1),   // Scroll: Enchant C-grade Armor
    (951, 50.0, 1),   // Scroll: Enchant C-grade Weapon
    (1890, 50.0, 1),  // Mithril Alloy
    (4041, 50.0, 1),  // Mold Hardener
    (1893, 50.0, 1),  // Oriharukon
    (1886, 50.0, 1),  // Silver Mold
];
/// Watermelon 13276's drops: (item, chance %, count).
const WATERMELON_DROPS_13276: [(i32, f64, i64); 24] = [
    (187, 20.0, 1),   // Atuba Hammer
    (278, 20.0, 1),   // Gastraphetes
    (224, 20.0, 1),   // Maingauche
    (189, 20.0, 1),   // Staff of Life
    (129, 20.0, 1),   // Sword of Revolution
    (294, 20.0, 1),   // War Pick
    (5592, 50.0, 1),  // Greater CP Potion
    (49080, 50.0, 1), // Rice Cake of Fighting Spirit
    (49518, 50.0, 1), // Special Pirate Fruit
    (1458, 50.0, 1),  // D-grade Crystal
    (956, 50.0, 1),   // Scroll: Enchant D-grade Armor
    (955, 50.0, 1),   // Scroll: Enchant D-grade Weapon
    (3929, 70.0, 1),  // Scroll: Acumen
    (49435, 70.0, 1), // Scroll: Berserker Spirit
    (3927, 70.0, 1),  // Scroll: Death Whisper
    (3926, 70.0, 1),  // Scroll: Guidance
    (3930, 70.0, 1),  // Scroll: Haste
    (4218, 70.0, 1),  // Scroll: Mana Regeneration
    (4042, 50.0, 1),  // Enria
    (1890, 50.0, 1),  // Mithril Alloy
    (4041, 50.0, 1),  // Mold Hardener
    (4040, 50.0, 1),  // Mold Lubricant
    (1886, 50.0, 1),  // Silver Mold
    (1887, 50.0, 1),  // Varnish of Purity
];
/// Watermelon 13277's drops: (item, chance %, count).
const WATERMELON_DROPS_13277: [(i32, f64, i64); 47] = [
    (5592, 60.0, 1),  // Greater CP Potion
    (1540, 60.0, 1),  // High-grade HP Recovery Potion
    (49080, 60.0, 1), // Rice Cake of Fighting Spirit
    (1877, 50.0, 1),  // Adamantite Nugget
    (4043, 50.0, 1),  // Asofe
    (1881, 50.0, 1),  // Coarse Bone Powder
    (1879, 50.0, 1),  // Cokes
    (1885, 50.0, 1),  // High-grade Suede
    (1876, 50.0, 1),  // Mithril Ore
    (4039, 50.0, 1),  // Mold Glue
    (1874, 50.0, 1),  // Oriharukon Ore
    (1880, 50.0, 1),  // Steel
    (1883, 50.0, 1),  // Steel Mold
    (1875, 50.0, 1),  // Stone of Purity
    (1889, 50.0, 1),  // Synthetic Braid
    (1888, 50.0, 1),  // Synthetic Cokes
    (1887, 50.0, 1),  // Varnish of Purity
    (4071, 50.0, 1),  // Avadon Robe Fabric
    (5530, 50.0, 1),  // Berserker Blade Edge
    (4078, 50.0, 1),  // Blue Wolf Breastplate Part
    (2107, 50.0, 1),  // Dark Screamer Edge
    (1988, 50.0, 1),  // Divine Tunic Fabric
    (2121, 50.0, 1),  // Eminence Bow Shaft
    (2108, 50.0, 1),  // Fisted Blade Piece
    (1986, 50.0, 1),  // Full Plate Armor Temper
    (2093, 50.0, 1),  // Poleaxe Blade
    (2109, 50.0, 1),  // Akat Longbow Shaft
    (4072, 50.0, 1),  // Sealed Avadon Circlet Pattern
    (4088, 50.0, 1),  // Sealed Blue Wolf Helmet Design
    (4089, 50.0, 1),  // Sealed Doom Helmet Pattern
    (2095, 50.0, 1),  // Sword of Nightmare Blade
    (4951, 50.0, 1),  // Recipe: Avadon Robe (60%)
    (5436, 50.0, 1),  // Recipe: Berserker Blade (100%)
    (4981, 50.0, 1),  // Recipe: Blue Wolf Breastplate (60%)
    (2345, 50.0, 1),  // Recipe: Dark Screamer (100%)
    (2233, 50.0, 1),  // Recipe: Divine Tunic (100%)
    (2359, 50.0, 1),  // Recipe: Eminence Bow (100%)
    (2346, 50.0, 1),  // Recipe: Fisted Blade (100%)
    (2231, 50.0, 1),  // Recipe: Full Plate Armor (100%)
    (2330, 50.0, 1),  // Recipe: Homunkulus' Sword (100%)
    (4985, 50.0, 1),  // Recipe: Doom Leather Armor (60%)
    (2331, 50.0, 1),  // Recipe: Poleaxe (100%)
    (2341, 50.0, 1),  // Recipe: Sage's Staff (100%)
    (4952, 50.0, 1),  // Recipe: Sealed Avadon Circlet (60%)
    (4990, 50.0, 1),  // Recipe: Sealed Blue Wolf Helmet (60%)
    (4991, 50.0, 1),  // Recipe: Sealed Doom Helmet (60%)
    (2333, 50.0, 1),  // Recipe: Sword of Nightmare (100%)
];
/// Watermelon 13278's drops: (item, chance %, count).
const WATERMELON_DROPS_13278: [(i32, f64, i64); 32] = [
    (5286, 5.0, 1),   // Berserker Blade
    (233, 5.0, 1),    // Dark Screamer
    (286, 5.0, 1),    // Eminence Bow
    (265, 5.0, 1),    // Fisted Blade
    (84, 5.0, 1),     // Homunkulus' Sword
    (95, 5.0, 1),     // Poleaxe
    (200, 5.0, 1),    // Sage's Staff
    (134, 5.0, 1),    // Sword of Nightmare
    (2406, 5.0, 1),   // Avadon Robe
    (358, 5.0, 1),    // Blue Wolf Breastplate
    (2380, 5.0, 1),   // Blue Wolf Gaiters
    (2392, 5.0, 1),   // Doom Leather Armor
    (600, 10.0, 1),   // Sealed Avadon Boots
    (2415, 10.0, 1),  // Sealed Avadon Circlet
    (2464, 10.0, 1),  // Sealed Avadon Gloves
    (2439, 10.0, 1),  // Sealed Blue Wolf Boots
    (2487, 10.0, 1),  // Sealed Blue Wolf Gloves
    (2416, 10.0, 1),  // Sealed Blue Wolf Helmet
    (601, 10.0, 1),   // Sealed Doom Boots
    (2475, 10.0, 1),  // Sealed Doom Gloves
    (2417, 10.0, 1),  // Sealed Doom Helmet
    (1538, 50.0, 1),  // Improved Scroll of Escape
    (3936, 50.0, 1),  // Blessed Scroll of Resurrection
    (1460, 50.0, 1),  // B-grade Crystal
    (1459, 50.0, 1),  // C-grade Crystal
    (5592, 50.0, 1),  // Greater CP Potion
    (1539, 50.0, 1),  // Top-grade HP Replenishing Potion
    (1540, 70.0, 1),  // High-grade HP Recovery Potion
    (49081, 60.0, 1), // XP Growth Scroll
    (952, 50.0, 1),   // Scroll: Enchant C-grade Armor
    (951, 40.0, 1),   // Scroll: Enchant C-grade Weapon
    (49518, 60.0, 1), // Special Pirate Fruit
];
