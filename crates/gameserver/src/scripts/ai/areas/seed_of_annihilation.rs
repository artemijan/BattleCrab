//! The Seed of Annihilation — port of `ai/areas/SeedOfAnnihilation/`:
//! the energies of its three regions, which change places every Monday at
//! 13:00, the furnaces that show them, the ways between the regions, the
//! escort of the elite monsters, Bomona, and Nemo with the wild Maguens.
//!
//! F257: whoever had a Maguen of Nemo's leave before its trial was over could
//! never have another. The plasmas of other colours were taken away before
//! each new one, so that no mixture ever came about; and after a mixture that
//! exploded the Maguen stood there until its minute was up.

use crate::game_loop::npc::minions::add_minion;
use crate::game_loop::npc::{introduce_npc, spawn::spawn_npc_at};
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::siege::next_siege_millis;
use crate::game_loop::skills::abnormal::has_abnormal_type;
use crate::game_loop::skills::effects::expire_buffs_where;
use crate::game_loop::upkeep::global_vars;
use crate::game_loop::world::World;
use data::model::components::skills::Buffs;
use data::model::components::space::NpcFollow;
use data::model::npc::Npc;

const NAME: &str = "SeedOfAnnihilation";
const CHANGE: &str = "ChangeSeedsStatus";
const NEXT_CHANGE: &str = "SeedNextStatusChange";
const ORDER: &str = "SeedBuffsList";

/// Strength, Agility and Wisdom, by what the furnaces show.
const ENERGIES: [i32; 4] = [0, 6443, 6444, 6442];
/// Which energy each region has, in each of the six orders.
const ORDERS: [[usize; 3]; 6] = [
    [1, 2, 3],
    [1, 3, 2],
    [2, 1, 3],
    [2, 3, 1],
    [3, 2, 1],
    [3, 1, 2],
];

const FURNACE: i32 = 18928;
const FURNACE_HEADING: i32 = 11_632;

struct Region {
    zone: i32,
    furnaces: [(i32, i32, i32); 2],
    elites: &'static [i32],
    escorts: &'static [[i32; 3]],
}

const REGIONS: [Region; 3] = [
    // Bistakon
    Region {
        zone: 60006,
        furnaces: [(-180_450, 185_507, -10_544), (-180_005, 185_489, -10_544)],
        elites: &[22750, 22751, 22752, 22753],
        escorts: &[[22746; 3], [22747; 3], [22748; 3], [22749; 3]],
    },
    // Reptilikon
    Region {
        zone: 60007,
        furnaces: [(-179_600, 186_998, -10_704), (-179_295, 186_444, -10_704)],
        elites: &[22757, 22758, 22759],
        escorts: &[[22754, 22755, 22756]],
    },
    // Kokracon
    Region {
        zone: 60008,
        furnaces: [(-180_971, 186_361, -10_528), (-180_758, 186_739, -10_528)],
        elites: &[22763, 22764, 22765],
        escorts: &[
            [22760, 22760, 22761],
            [22760, 22760, 22762],
            [22761, 22761, 22760],
            [22761, 22761, 22762],
            [22762, 22762, 22760],
            [22762, 22762, 22761],
        ],
    },
];
const ELITES: [i32; 10] = [
    22750, 22751, 22752, 22753, 22757, 22758, 22759, 22763, 22764, 22765,
];

const WAYS: [(i32, (i32, i32, i32)); 4] = [
    (60002, (-213_175, 182_648, -10_992)),
    (60003, (-181_217, 186_711, -10_528)),
    (60004, (-180_211, 182_984, -15_152)),
    (60005, (-179_275, 186_802, -10_720)),
];
const WAY_ZONES: [i32; 4] = [60002, 60003, 60004, 60005];
/// Follows whoever leads him out (Q454).
const INJURED_SOLDIER: i32 = 32738;

const BOMONA: i32 = 32739;
const SOUL_WEAKNESS: i32 = 6408;
const TRANSFORM_TREYKAN: i32 = 6649;

/// Which energy region `region` has now.
fn energy(world: &World, region: usize) -> usize {
    let order = global_vars::get_i64(world, ORDER, 0).clamp(0, 5);
    ORDERS[order as usize][region]
}

/// `EffectZone.addSkill`: what the datapack leaves out of the three zones.
pub(crate) fn energy_of_zone(world: &World, zone_id: i32) -> Option<(i32, i32)> {
    let region = REGIONS.iter().position(|r| r.zone == zone_id)?;
    Some((ENERGIES[energy(world, region)], 1))
}

/// A new order, until Monday at 13:00.
fn draw(world: &mut World, now: i64) {
    let order = world.roll(ORDERS.len() as i32);
    global_vars::set(world, ORDER, order);
    global_vars::set(world, NEXT_CHANGE, next_siege_millis(now, 0, 13));
}

fn wait_for_monday(world: &mut World, now: i64) {
    let wait = global_vars::get_i64(world, NEXT_CHANGE, now) - now;
    timers::add(world, NAME, CHANGE, wait.max(0) as u64, 0, 0, false);
}

/// Once the global variables are known.
pub(crate) fn start(world: &mut World) {
    let now = commons::util::now_millis();
    if global_vars::get_i64(world, NEXT_CHANGE, 0) <= now {
        draw(world, now);
    }
    for (i, region) in REGIONS.iter().enumerate() {
        let shows = energy(world, i) as i32;
        for (x, y, z) in region.furnaces {
            if let Some(oid) = spawn_npc_at(world, FURNACE, x, y, z, FURNACE_HEADING) {
                crate::game_loop::admin::effects::set_display_effect(world, oid, shows);
                introduce_npc(world, oid);
            }
        }
    }
    wait_for_monday(world, now);
}

pub struct SeedOfAnnihilation;

impl QuestScript for SeedOfAnnihilation {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/SeedOfAnnihilation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BOMONA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BOMONA]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &ELITES
    }

    fn enter_zone_ids(&self) -> &[i32] {
        &WAY_ZONES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let Some(region) = REGIONS.iter().find(|r| r.elites.contains(&ctx.npc_id)) else {
            return;
        };
        let escort = region.escorts[ctx.roll(region.escorts.len() as i32) as usize];
        for minion in escort {
            add_minion(ctx.world, ctx.npc, minion);
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "transform" || ctx.npc_id != BOMONA {
            return None;
        }
        let page = if ctx.is_affected_by_skill(ctx.player, SOUL_WEAKNESS) {
            2
        } else {
            ctx.npc_trigger_cast_on_player(SOUL_WEAKNESS, 1);
            ctx.npc_do_cast(ctx.npc, ctx.player, (TRANSFORM_TREYKAN, 1));
            1
        };
        ctx.show_chat_page(page);
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != CHANGE {
            return;
        }
        let now = commons::util::now_millis();
        draw(ctx.world, now);
        for (i, region) in REGIONS.iter().enumerate() {
            let shows = energy(ctx.world, i) as i32;
            for furnace in ctx.world.npcs_with_id(FURNACE).to_vec() {
                let at = ctx.npc_location(furnace).map(|(x, y, _, _)| (x, y));
                if region.furnaces.iter().any(|f| Some((f.0, f.1)) == at) {
                    ctx.npc_set_display_effect(furnace, shows);
                }
            }
        }
        wait_for_monday(ctx.world, now);
    }

    fn zone_hears_npcs(&self) -> bool {
        true
    }

    /// `onEnterZone`: any creature on a way goes to its end, the injured
    /// soldiers following it with it.
    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, zone_id: i32) {
        let Some(&(_, to)) = WAYS.iter().find(|w| w.0 == zone_id) else {
            return;
        };
        for soldier in ctx.visible_npcs(creature, Some(500)) {
            let follows = ctx.world.objects.get_component::<NpcFollow>(&soldier);
            if follows.is_some_and(|f| f.target_object_id == creature)
                && ctx.world.npcs_with_id(INJURED_SOLDIER).contains(&soldier)
            {
                ctx.npc_teleport(soldier, to);
                ctx.npc_start_follow(soldier, creature);
            }
        }
        if ctx.player != 0 {
            ctx.teleport_to(to.0, to.1, to.2);
        } else {
            ctx.npc_teleport(creature, to);
        }
    }
}

const NEMO: i32 = 32735;
const COLLECTOR: i32 = 15487;
const MOST_MAGUENS: usize = 18;

const MAGUEN: i32 = 18839;
const MAGUEN_MS: u64 = 60_000;
const COLLAR: i32 = 15488;
const ELITE_COLLAR: i32 = 15489;
/// Maguen Plasma Collector, the spell.
const COLLECT: i32 = 9060;
/// Bistakon, Kokracon and Reptilikon: the plasma, its abnormal type, what
/// three of it become, and what is said then.
const PLASMAS: [(i32, &str, i32, i32); 3] = [
    (6367, "SOA_BUFF1", 6343, 1_801_150),
    (6368, "SOA_BUFF2", 6365, 1_801_151),
    (6369, "SOA_BUFF3", 6366, 1_801_152),
];
const MAGUEN_APPEARANCE: i32 = 1_801_149;
const HARMONIZED: i32 = 1_801_153;
const EXPLODING: i32 = 1_801_154;

const OWNER: &str = "SUMMON_PLAYER";
/// One of Nemo's, for a trial.
const TRIAL: &str = "TEST_MAGUEN";
const NEAR_OWNER: &str = "IS_NEAR_PLAYER";
const COLOUR: &str = "NPC_EFFECT";
const CAUGHT: &str = "BLOCKED_SKILLSEE";

fn nemos_maguens(ctx: &QuestCtx) -> Vec<i32> {
    ctx.world
        .npcs_with_id(MAGUEN)
        .iter()
        .copied()
        .filter(|&m| ctx.npc_var_int_of(m, TRIAL) == 1 && !ctx.is_oid_dead(m))
        .collect()
}

/// A wild Maguen, beside the NPC at hand, that follows `player` about.
fn call_maguen(ctx: &mut QuestCtx, player: i32, trial: bool) {
    let Some(at) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let Some(maguen) = ctx.add_spawn(MAGUEN, at, true, MAGUEN_MS, 0) else {
        return;
    };
    ctx.set_npc_var_int_of(maguen, OWNER, player);
    ctx.set_npc_var_int_of(maguen, TRIAL, i32::from(trial));
    let name = crate::game_loop::helpers::player_name(ctx.world, player);
    ctx.set_npc_title(maguen, name.unwrap_or_default());
    // `addSpawn(…, isSummonSpawn = true)`: it appears as one summoned.
    if let Some(n) = ctx.world.objects.get_component_mut::<Npc>(&maguen) {
        n.show_summon_animation = true;
    }
    ctx.npc_set_running(maguen);
    ctx.npc_broadcast_info(maguen);
    ctx.npc_start_follow(maguen, player);
    ctx.retarget(player);
    ctx.send_screen_message_npc_string(MAGUEN_APPEARANCE, 2, 4000);
    timers::add(ctx.world, "Maguen", "DISTANCE", 1000, maguen, player, false);
}

pub struct Nemo;

impl QuestScript for Nemo {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Nemo"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/SeedOfAnnihilation/Nemo"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NEMO]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NEMO]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[NEMO]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32735.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let page = match event {
            "32735-01.html" => event,
            "giveCollector" if ctx.quest_items_count(COLLECTOR) > 0 => "32735-03.html",
            "giveCollector" if !ctx.is_inventory_under_80() => "32735-04.html",
            "giveCollector" => {
                ctx.give_items(COLLECTOR, 1);
                "32735-02.html"
            }
            "summonMaguen" => {
                let out = nemos_maguens(ctx);
                let player = ctx.player;
                if out.len() < MOST_MAGUENS
                    && !out.iter().any(|&m| ctx.npc_var_int_of(m, OWNER) == player)
                {
                    call_maguen(ctx, player, true);
                    "32735-05.html"
                } else {
                    "32735-06.html"
                }
            }
            _ => return None,
        };
        Some(page.to_string())
    }
}

/// How much of each plasma `player` has.
fn gathered(ctx: &QuestCtx, player: i32) -> [i32; 3] {
    let buffs = ctx.world.objects.get_component::<Buffs>(&player);
    PLASMAS.map(|(_, abnormal, _, _)| {
        buffs
            .and_then(|b| b.0.iter().find(|x| x.abnormal_type == abnormal))
            .map_or(0, |x| x.abnormal_level)
    })
}

fn take_plasmas(ctx: &mut QuestCtx, player: i32) {
    for (_, abnormal, _, _) in PLASMAS {
        if has_abnormal_type(ctx.world, player, abnormal) {
            expire_buffs_where(ctx.world, player, |_, b| b.abnormal_type == abnormal);
        }
    }
}

pub struct Maguen;

impl QuestScript for Maguen {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Maguen"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/SeedOfAnnihilation"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn kill_npcs(&self) -> &[i32] {
        &ELITES
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[MAGUEN]
    }

    fn spell_finished_npcs(&self) -> &[i32] {
        &[MAGUEN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let party = ctx.party_members();
        if party.is_empty() {
            return;
        }
        let lucky = party[ctx.roll(party.len() as i32) as usize];
        if ctx.roll(1000) < 10 + 10 * party.len() as i32
            && ctx.in_range_of_npc(ctx.player, 2000, true)
            && ctx.in_range_of_npc(lucky, 2000, true)
        {
            call_maguen(ctx, lucky, false);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.npc_location(npc).is_none() || ctx.is_oid_dead(npc) {
            return;
        }
        if let Some((i, level)) = event.strip_prefix("POWER ").and_then(|e| e.split_once(' ')) {
            let skill = i.parse::<usize>().ok().and_then(|i| PLASMAS.get(i));
            if let (Some(plasma), Ok(level)) = (skill, level.parse()) {
                ctx.npc_do_cast(npc, player, (plasma.2, level));
            }
            return;
        }
        match event {
            // Java's `IS_NEAR_PLAYER == 0` guard: once set, the check keeps
            // re-arming and the colours do not start again. The distance is
            // Java's strict `calculateDistance3D(player) < 100`.
            "DISTANCE"
                if crate::game_loop::space::distance::distance_3d(ctx.world, npc, player)
                    .is_some_and(|d| d < 100.0)
                    && ctx.npc_var_int(NEAR_OWNER) == 0 =>
            {
                ctx.set_npc_var_int(NEAR_OWNER, 1);
                ctx.add_timer("COLOUR 1", 4000, npc, player);
            }
            "DISTANCE" => ctx.add_timer("DISTANCE", 1000, npc, player),
            "COLOUR 4" => {
                ctx.set_npc_var_int(COLOUR, 0);
                ctx.npc_set_display_effect(npc, 4);
                ctx.add_timer("END", 500, npc, player);
                let gesture = 1 + ctx.roll(3);
                ctx.npc_social_action(npc, gesture);
            }
            "END" => {
                if ctx.npc_var_int(TRIAL) == 1 {
                    take_plasmas(ctx, player);
                }
                ctx.npc_do_die(npc, 0);
            }
            _ => {
                ctx.npc_stop_follow(npc);
                // F257: it wandered about, and casts nothing on the move.
                ctx.npc_stay_put(npc);
                ctx.npc_stop_move(npc);
                let colour = 1 + ctx.roll(3);
                ctx.npc_set_display_effect(npc, colour);
                ctx.set_npc_var_int(COLOUR, colour);
                let (next, wait) = match event {
                    "COLOUR 1" => ("COLOUR 2", 5000 + ctx.roll(300)),
                    "COLOUR 2" => ("COLOUR 3", 4600 + ctx.roll(600)),
                    _ => ("COLOUR 4", 4200 + ctx.roll(900)),
                };
                ctx.add_timer(next, wait as u64, npc, player);
                let gesture = 1 + ctx.roll(3);
                ctx.npc_social_action(npc, gesture);
            }
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        let colour = ctx.npc_var_int(COLOUR);
        if skill_id != COLLECT
            || ctx.npc_var_int(OWNER) != ctx.player
            || !(1..=3).contains(&colour)
            || ctx.npc_var_int(CAUGHT) != 0
        {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        for n in 1..=4 {
            ctx.cancel_timer(&format!("COLOUR {n}"), npc, player);
        }
        ctx.set_npc_var_int(CAUGHT, 1);
        let i = colour as usize - 1;
        let level = (gathered(ctx, player)[i] + 1).min(3);
        ctx.npc_do_cast(npc, player, (PLASMAS[i].0, level));
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        if ctx.player == 0 || !PLASMAS.iter().any(|p| p.0 == skill_id) {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.npc_set_display_effect(npc, 4);
        let has = gathered(ctx, player);
        if has.iter().sum::<i32>() < 3 {
            ctx.add_timer("END", 1000, npc, player);
            return;
        }
        take_plasmas(ctx, player);
        let becomes = if let Some(i) = has.iter().position(|&n| n == 3) {
            Some((i, PLASMAS[i].3))
        } else if has == [1, 1, 1] {
            Some((ctx.roll(3) as usize, HARMONIZED))
        } else {
            None
        };
        if let Some((i, line)) = becomes {
            ctx.send_screen_message_npc_string(line, 2, 4000);
            let level = if ctx.roll(100) < 70 { 1 } else { 2 };
            // Not before the cast that has just ended is over.
            let power = format!("POWER {i} {level}");
            ctx.add_timer(&power, 200, npc, player);
            if ctx.roll(10_000) == 0 {
                let collar = if ctx.roll(20) != 0 {
                    COLLAR
                } else {
                    ELITE_COLLAR
                };
                ctx.give_items(collar, 1);
            }
        } else {
            ctx.send_screen_message_npc_string(EXPLODING, 2, 4000);
        }
        ctx.add_timer("END", 3000, npc, player);
    }
}
