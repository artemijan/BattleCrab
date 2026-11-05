//! `ai/others/TalkingGuards` and `ai/others/SiegeGuards`.
//!
//! `TalkingGuards`: clicking one of the town guards gets one of three lines
//! whispered to the player (`NPC_GENERAL`, to that player only) and no
//! window. Java quirk kept: six guards (30040-30042, 30044-30046) are in
//! the array twice, so each registers two listeners and whispers twice.
//!
//! `SiegeGuards`, for the castle guards and the two kinds of mercenaries:
//! - On spawn a guard stops random walking, and one whose template attack is
//!   neither SWORD nor POLE is rooted.
//! - Its script value is its residence: `Npc.getFort()` if any, else the
//!   castle. `getFort()` is `findNearestFort` with no distance bound, so
//!   with the Orc Fortress (122) loaded every guard gets 122.
//! - A hit from a player on a siege's defending side who is not registered
//!   on that residence's field makes the guard stop hating them.
//! - The 3-second `AggroCheckTask`, one per residence list (0 for guards
//!   with no residence list, then each castle, started `id * 100` ms
//!   apart): a living guard that is not in combat and has no live,
//!   visible, vulnerable target inside its aggro range takes 999 hate on
//!   the first living, visible, vulnerable playable in range that it can
//!   see, unless that playable's player defends the guard's field.
//! - The per-residence lists: a guard joins its residence's list, or list 0
//!   when the residence has none. A castle siege's end deletes the guards
//!   on that castle's list and clears it; a death takes a guard off list 0.
//!
//! Java quirks kept:
//! - With Orc Fortress loaded every guard's residence is 122, which has no
//!   list, so every guard sits on list 0 and the castle lists stay empty.
//!   The sweep then checks registration against field 122: a castle's own
//!   defenders are not registered there and get attacked.
//! - A player who is not in the siege is not a defender, so a guard takes
//!   them as a target too.
//!
//! Here `guard.getTarget()` is the guard's most hated living creature: the
//! monster AI picks its victim from the hate list. Java's `RESIDENCE_WORKING`
//! guard has nothing to guard on one thread and is left out. Siege guards
//! here come from the siege, not from respawning spawns, so the siege-end
//! clean-up deletes them without a respawn to stop.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct TalkingGuards;

const TALKING_GUARDS: &[i32] = &[
    30042, 30041, 30039, 30040, 30046, 30045, 30044, 30043, // Talking Island Village
    30708, 30709, 30710, 30711, 30712, 30713, 30714, 30872, 30873, 30871, 30874, 30875, 30877,
    30876, // Aden
    30071, 30072, 30466, 30465, 30075, 30076, 30074, 30073, // Dion
    34149, 34150, // Dion - Execution Grounds
    30128, 30478, 30126, 30125, 30123, 30124, 30452, 30122, // Giran
    30380, 30381, 30382, 30383, 30384, 30385, 30386, // Gludin
    30733, 31032, 30045, 30046, 30044, 30041, 30042, 30040, 30337, 30338, 30331, 30332, 30333,
    30334, 30335, 30336, // Gludio
    30726, 30725, 30724, 30197, 30199, 30198, 30201, 30200, // Oren
    34214, 34215, // Wind Village
    30224, 30346, 30347, 30348, 30349, 30355, 30356, 30357, // Dark Elf Village
    30541, 30542, 30543, 30544, 30545, 30546, 30547, 30548, // Dwarven Village
    34468, 34467, // Mother Tree Village
    34556, 34569, // Warg Settlement
    30218, 30219, 30220, 30221, 30284, 30285, 30216, 30217, // Elven Village
    30582, 30581, 30584, 30583, 30577, 30580, 30578, 30579, // Orc Village
    31035, 31036, // Others
    34113, 34114, 34115, 34116, // Kamael Village
    31292, 31293, 31674, 31298, 31299, 31296, 31297, 31294, 31295, // Goddard
];

/// `THE_BORDER_IS_CLOSED_ALL_IS_WELL`, `WE_DO_EVERYTHING_IN_OUR_POWER_TO_
/// MAKE_IT_FULLY_SAFE_HERE`, `DON_T_WORRY_WE_LL_ALWAYS_PROTECT_YOU`.
const MESSAGES: [i32; 3] = [40001, 40002, 40003];

impl QuestScript for TalkingGuards {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TalkingGuards"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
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
    fn first_talk_npcs(&self) -> &[i32] {
        TALKING_GUARDS
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let message = MESSAGES[ctx.roll(MESSAGES.len() as i32) as usize];
        ctx.npc_say_to_player(message);
        None
    }
}

pub struct SiegeGuards;

const SIEGE_GUARDS: &[i32] = &[
    // CASTLE_GUARDS
    35064, 35065, 35066, 35067, 35068, 35069, 35071, 35072, 35079, 35080, 35081, 35082, 35083,
    35084, 35085, // Gludio
    35106, 35107, 35108, 35109, 35110, 35111, 35113, 35114, 35121, 35122, 35123, 35124, 35125,
    35126, 35127, // Dion
    35150, 35151, 35152, 35153, 35155, 35156, 35163, 35164, 35165, 35166, 35167, 35168,
    35169, // Giran
    35192, 35193, 35194, 35195, 35197, 35198, 35205, 35206, 35207, 35208, 35209, 35210,
    35211, // Oren
    35234, 35239, 35240, 35248, 35249, 35250, 35251, 35252, 35253, 35254, // Aden
    35280, 35281, 35282, 35283, 35284, 35285, 35287, 35288, 35295, 35296, 35297, 35298, 35299,
    35300, 35301, // Innadril
    35324, 35325, 35326, 35327, 35328, 35330, 35339, 35340, 35341, 35343, 35350,
    35351, // Goddard
    35475, 35477, 35480, 35484, 35486, 35487, 35488, 35489, 35490, // Rune
    35516, 35517, 35518, 35519, 35520, 35522, 35531, 35532, 35533, 35535, 35542,
    35543, // Schuttgart
    // MERCENARIES
    35015, 35016, 35017, 35018, 35019, 35025, 35026, 35027, 35028, 35029, 35035, 35036, 35037,
    35038, 35039, 35045, 35046, 35047, 35048, 35049, 35055, 35056, 35057, 35058, 35059, 35060,
    35061, // STATIONARY_MERCENARIES
    35010, 35011, 35012, 35013, 35014, 35020, 35021, 35022, 35023, 35024, 35030, 35031, 35032,
    35033, 35034, 35040, 35041, 35042, 35043, 35044, 35050, 35051, 35052, 35053, 35054, 35092,
    35093, 35094, 35134, 35135, 35136, 35176, 35177, 35178, 35218, 35219, 35220, 35261, 35262,
    35263, 35264, 35265, 35308, 35309, 35310, 35352, 35353, 35354, 35497, 35498, 35499, 35500,
    35501, 35544, 35545, 35546,
];

/// A defender's `siegeState`.
const SIEGE_STATE_DEFENDER: u8 = 2;
/// `AggroCheckTask`'s period.
const AGGRO_CHECK_MS: u64 = 3000;
const AGGRO_START: &str = "AGGRO_START_";
const AGGRO_CHECK: &str = "AGGRO_CHECK_";
/// The guard-hate `addDamageHate(nearby, 0, 999)` gives.
const AGGRO_HATE: f64 = 999.0;

/// `RESIDENCE_GUARD_MAP`: residence id → its guards. Key 0 and each castle
/// have a list; any other residence (Orc Fortress's 122) has none.
#[derive(Default)]
pub struct SiegeGuardsState {
    lists: std::collections::HashMap<i32, Vec<i32>>,
}

/// One `AggroCheckTask` run over a residence's list.
fn aggro_check(ctx: &mut QuestCtx, residence: i32) {
    use crate::game_loop::helpers::is_dead;
    let world = &*ctx.world;
    let Some(guards) = world.siege_guard_lists.lists.get(&residence).cloned() else {
        return;
    };
    for guard in guards {
        let world = &*ctx.world;
        if !world
            .objects
            .has_component::<crate::model::npc::Npc>(&guard)
            || is_dead(world, guard)
            || crate::game_loop::combat::has_attack_stance(world, guard)
        {
            continue;
        }
        let range = crate::game_loop::npc::npc_template(world, guard).map_or(0, |t| t.aggro_range);
        let target = world
            .objects
            .get_component::<crate::model::npc::AggroList>(&guard)
            .and_then(|a| {
                a.0.iter()
                    .filter(|(oid, info)| info.hate > 0.0 && !is_dead(world, **oid))
                    .max_by(|a, b| a.1.hate.total_cmp(&b.1.hate))
                    .map(|(&oid, _)| oid)
            });
        if let Some(t) = target
            && usable(world, t)
            && distance(world, guard, t, false).is_some_and(|d| d < f64::from(range))
        {
            continue;
        }
        let field = ctx.npc_script_value_of(guard);
        let candidates = ctx.visible_creatures(guard);
        let world = &*ctx.world;
        let found = candidates.into_iter().find(|&oid| {
            crate::game_loop::helpers::is_playable(world, oid)
                && distance(world, guard, oid, true).is_some_and(|d| d <= f64::from(range))
                && usable(world, oid)
                && can_see(world, guard, oid)
                && !defends_field(world, oid, field)
        });
        if let Some(nearby) = found {
            crate::game_loop::npc::minions::add_hate(ctx.world, guard, nearby, AGGRO_HATE);
        }
    }
}

/// Not dead, not invisible, not invulnerable.
fn usable(world: &crate::world::World, oid: i32) -> bool {
    !crate::game_loop::helpers::is_dead(world, oid)
        && !world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&oid)
            .is_some_and(|f| f.hidden)
        && !crate::game_loop::combat::damage_message::is_invul(world, oid)
}

/// `calculateDistance2D`, or the 3D distance `forFirstVisibleObjectInRange`
/// measures.
fn distance(world: &crate::world::World, a: i32, b: i32, three_d: bool) -> Option<f64> {
    let pos = |oid| crate::game_loop::space::position::pos_of(world, oid);
    let ((x, y, z), (tx, ty, tz)) = (pos(a)?, pos(b)?);
    let (dx, dy) = (f64::from(x - tx), f64::from(y - ty));
    let dz = if three_d { f64::from(z - tz) } else { 0.0 };
    Some((dx * dx + dy * dy + dz * dz).sqrt())
}

fn can_see(world: &crate::world::World, a: i32, b: i32) -> bool {
    let pos = |oid| crate::game_loop::space::position::pos_of(world, oid);
    let (Some((x, y, z)), Some((tx, ty, tz))) = (pos(a), pos(b)) else {
        return false;
    };
    world.geo.can_see_target(x, y, z, tx, ty, tz)
}

/// `player.getSiegeState() == 2 && player.isRegisteredOnThisSiegeField(field)`
/// for the playable's player.
fn defends_field(world: &crate::world::World, playable: i32, field: i32) -> bool {
    let player = crate::game_loop::combat::pvp::acting_player(world, playable);
    world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| {
            p.siege_state == SIEGE_STATE_DEFENDER && registered_on_field(p.siege_side, field)
        })
}

/// The `ON_CASTLE_SIEGE_FINISH` listener: delete the guards on the castle's
/// list and clear it.
pub(crate) fn on_castle_siege_finish(world: &mut crate::world::World, castle_id: i32) {
    let Some(list) = world.siege_guard_lists.lists.get_mut(&castle_id) else {
        return;
    };
    for guard in std::mem::take(list) {
        if world
            .objects
            .has_component::<crate::model::npc::Npc>(&guard)
        {
            crate::game_loop::npc::despawn_npc_by_oid(world, guard);
        }
    }
}

/// `Player.isRegisteredOnThisSiegeField(value)`.
fn registered_on_field(siege_side: i32, field: i32) -> bool {
    siege_side == field || (81..=89).contains(&siege_side)
}

impl QuestScript for SiegeGuards {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SiegeGuards"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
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
    fn spawn_npcs(&self) -> &[i32] {
        SIEGE_GUARDS
    }
    fn attack_npcs(&self) -> &[i32] {
        SIEGE_GUARDS
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let (random_animation, melee) =
            crate::game_loop::npc::npc_template(ctx.world, npc).map_or((false, true), |t| {
                (
                    t.random_animation,
                    t.base_attack_type == "SWORD" || t.base_attack_type == "POLE",
                )
            });
        // `setRandomWalking(false)`.
        ctx.world.objects.add_components(
            &npc,
            crate::game_loop::npc::spawn_scripts::SpawnActivity {
                random_walk: false,
                random_animation,
            },
        );
        if !melee {
            ctx.world
                .objects
                .add_components(&npc, crate::model::components::combat::Immobilized);
        }
        let residence = match &ctx.world.orc_fortress {
            Some(fort) => fort.id,
            None => ctx
                .npc_location(npc)
                .and_then(|(x, y, z, _)| ctx.world.data.zone_data.nearest_castle_at(x, y, z))
                .unwrap_or(0),
        };
        ctx.set_npc_script_value(residence);
        let lists = &mut ctx.world.siege_guard_lists.lists;
        match lists.get_mut(&residence) {
            Some(list) if residence > 0 => {
                if !list.contains(&npc) {
                    list.push(npc);
                }
            }
            _ => lists.entry(0).or_default().push(npc),
        }
    }
    fn kill_npcs(&self) -> &[i32] {
        SIEGE_GUARDS
    }
    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_script_value() != 0 {
            return;
        }
        let npc = ctx.npc;
        if let Some(list) = ctx.world.siege_guard_lists.lists.get_mut(&0)
            && let Some(i) = list.iter().position(|&g| g == npc)
        {
            list.remove(i);
        }
    }
    fn on_load(&self, ctx: &mut QuestCtx) {
        let castles: Vec<i32> = ctx.world.castles.iter().map(|c| c.id).collect();
        ctx.world.siege_guard_lists.lists.insert(0, Vec::new());
        ctx.add_timer(&format!("{AGGRO_START}0"), 0, 0, 0);
        for id in castles {
            ctx.world.siege_guard_lists.lists.insert(id, Vec::new());
            ctx.add_timer(&format!("{AGGRO_START}{id}"), id as u64 * 100, 0, 0);
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(id) = event.strip_prefix(AGGRO_START) {
            if let Ok(id) = id.parse::<i32>() {
                aggro_check(ctx, id);
            }
            ctx.add_repeating_timer(&format!("{AGGRO_CHECK}{id}"), AGGRO_CHECK_MS, 0, 0);
        } else if let Some(id) = event.strip_prefix(AGGRO_CHECK)
            && let Ok(id) = id.parse::<i32>()
        {
            aggro_check(ctx, id);
        }
    }
    /// `stopHating(attacker)`.
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, attacker) = (ctx.npc, ctx.player);
        let Some((state, side)) = ctx
            .world
            .objects
            .get_component::<crate::model::Player>(&attacker)
            .map(|p| (p.siege_state, p.siege_side))
        else {
            return;
        };
        if state != SIEGE_STATE_DEFENDER || registered_on_field(side, ctx.npc_script_value()) {
            return;
        }
        if let Some(info) = ctx
            .world
            .objects
            .get_component_mut::<crate::model::npc::AggroList>(&npc)
            .and_then(|a| a.0.get_mut(&attacker))
        {
            info.hate = 0.0;
        }
    }
}
