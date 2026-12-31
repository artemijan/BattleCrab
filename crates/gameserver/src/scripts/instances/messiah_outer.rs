//! Messiah Castle's outer fort (instance template 265) — port of
//! `dist/game/data/scripts/instances/MessiahOuter/`: a command channel of 21 to
//! 35, from 100, clears twelve strongholds on four ways into the castle. In
//! each a siege tank or a magic cannon stands; destroyed, it brings one of 31
//! commanders, and the commander's death opens the Sayune to the next.
//!
//! F251: the commanders yet to come were one set for every channel inside. The
//! Sayune opened for all channels at once, stayed open for good, and was the
//! one of the zone the killer had entered last, in that fort or an earlier
//! one. A commander's death sent away the helpers of the others still
//! fighting. Varonia and Aronia had one call for help between them; Cornix
//! said his line eight times and Caranix never. The tanks and the cannons were
//! to strike back, but were never told of a blow.

use crate::game_loop::npc::npc_id_of;
use crate::game_loop::npc::spawn_scripts::SpawnActivity;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones::set_sayune_enabled;
use commons::number::ToNumber;
use data::model::components::space::InstanceSpawn;

pub const TEMPLATE_ID: i32 = 265;

const ERDA: i32 = 34319;
const TELEPORTER: i32 = 34325;
const SOLDIER: i32 = 34300;
const SIEGE_TANK: i32 = 24023;
const MAGIC_CANNON: i32 = 24042;

const CASTLE_RAIDER: i32 = 26230;
const POSLOF: i32 = 26231;
const CASTLE_ARCHER: i32 = 26232;
const ORC_MERCENARY: i32 = 26233;
const CASTLE_WIZARD: i32 = 26234;

type Skill = (i32, i32);
const MASS_CHAIN_SMASH: Skill = (16154, 1);
const MASS_BLEED: Skill = (16225, 1);
const WIDE_STUN: Skill = (16228, 1);
const CRITICAL_SLASHER: Skill = (16763, 1);
const FATAL_STRIKE: Skill = (16764, 1);
const FATAL_SLASHER: Skill = (16766, 1);
const ENERGY_SPIKE: Skill = (16768, 1);
const ENERGY_BURST: Skill = (16769, 1);
const ENERGY_BLAST: Skill = (16770, 1);
const EMBRYO_BERSERKER: Skill = (16889, 1);
const EMBRYO_GUARDIAN: Skill = (16890, 1);

const CANNON: [Skill; 2] = [ENERGY_SPIKE, ENERGY_BLAST];
const VAULT: [Skill; 2] = [CRITICAL_SLASHER, ENERGY_BURST];
const FIGHTER: [Skill; 6] = [
    MASS_CHAIN_SMASH,
    MASS_BLEED,
    WIDE_STUN,
    CRITICAL_SLASHER,
    FATAL_STRIKE,
    FATAL_SLASHER,
];
const MAGE: [Skill; 3] = [CRITICAL_SLASHER, ENERGY_SPIKE, ENERGY_BURST];

/// What a commander does at half his life.
enum AtHalf {
    Calls(i32),
    Casts(Skill),
}
use AtHalf::{Calls, Casts};

const FIRST_BOSS: i32 = 26199;
const LAST_BOSS: i32 = 26229;
/// `NpcStringId`s of the fort count from here.
const TEXT: i32 = 14_250_000;
/// "Guard Captain Sampson has appeared!", and the rest in their order.
const FIRST_BANNER: i32 = TEXT + 8;
/// The commanders from 26199 on: the word on coming, the word at half (0 for
/// none), what happens then, and the skills they fight with.
const BOSSES: [(i32, i32, AtHalf, &[Skill]); 31] = [
    // Sampson
    (40, 61, Calls(CASTLE_RAIDER), &FIGHTER),
    // Hanson
    (40, 61, Calls(CASTLE_RAIDER), &FIGHTER),
    // Grom
    (41, 62, Casts(EMBRYO_BERSERKER), &FIGHTER),
    // Medvez
    (42, 63, Casts(EMBRYO_GUARDIAN), &FIGHTER),
    // Zigatan
    (43, 64, Casts(EMBRYO_BERSERKER), &FIGHTER),
    // Hunchback Kwai
    (44, 65, Calls(CASTLE_RAIDER), &FIGHTER),
    // Cornix
    (45, 66, Calls(CASTLE_ARCHER), &FIGHTER),
    // Caranix
    (45, 66, Calls(CASTLE_ARCHER), &FIGHTER),
    // Jonadan
    (46, 67, Calls(CASTLE_RAIDER), &FIGHTER),
    // Demien
    (46, 67, Calls(CASTLE_RAIDER), &FIGHTER),
    // Berk
    (47, 68, Casts(EMBRYO_GUARDIAN), &FIGHTER),
    // Tarku
    (48, 69, Calls(ORC_MERCENARY), &FIGHTER),
    // Tarpin
    (48, 69, Calls(ORC_MERCENARY), &FIGHTER),
    // Embryo Safe Vault
    (49, 70, Calls(CASTLE_RAIDER), &VAULT),
    // Embryo Secret Vault
    (49, 70, Calls(CASTLE_RAIDER), &VAULT),
    // Sakum
    (50, 0, Calls(POSLOF), &FIGHTER),
    // Crazy Typhoon
    (51, 71, Calls(POSLOF), &FIGHTER),
    // Cursed Haren
    (52, 72, Casts(EMBRYO_GUARDIAN), &FIGHTER),
    // Flynt
    (53, 53, Casts(EMBRYO_BERSERKER), &FIGHTER),
    // Harp
    (54, 73, Casts(EMBRYO_BERSERKER), &FIGHTER),
    // Maliss
    (55, 74, Casts(EMBRYO_GUARDIAN), &FIGHTER),
    // Isadora
    (56, 75, Casts(EMBRYO_BERSERKER), &FIGHTER),
    // Whitra
    (57, 76, Calls(CASTLE_WIZARD), &MAGE),
    // Bletra
    (57, 76, Calls(CASTLE_WIZARD), &MAGE),
    // Upgraded Siege Tank
    (58, 77, Calls(CASTLE_RAIDER), &MAGE),
    // Vegima
    (43, 64, Casts(EMBRYO_GUARDIAN), &MAGE),
    // Varonia
    (45, 66, Calls(CASTLE_ARCHER), &MAGE),
    // Aronia
    (45, 66, Calls(CASTLE_ARCHER), &MAGE),
    // Odd
    (59, 78, Calls(CASTLE_WIZARD), &MAGE),
    // Even
    (59, 78, Calls(CASTLE_WIZARD), &MAGE),
    // Nemertess
    (60, 79, Casts(EMBRYO_BERSERKER), &MAGE),
];

const SAYUNE_ACTIVATED: i32 = TEXT + 7;
const USE_THIS_SAYUNE: i32 = TEXT + 39;

/// The strongholds, by the first words of their spawn groups, and the Sayune
/// out of each: 87 to 98.
const STRONGHOLDS: [&str; 12] = [
    "DEVIANNE_1",
    "DEVIANNE_2",
    "DEVIANNE_3",
    "ELIKIA_1",
    "ELIKIA_2",
    "ELIKIA_3",
    "SPORCHA_1",
    "SPORCHA_2",
    "SPORCHA_3",
    "LEONA_1",
    "LEONA_2",
    "LEONA_3",
];
const FIRST_SAYUNE: usize = 87;

const VIOLET_AT: (i32, i32, i32) = (-248_896, 132_589, 1051);
const SI_INZONE_FIN: i32 = 128;
const TOP_CENTER: i32 = 2;
const COND_MEMBERS: usize = 21;
const COND_LEVEL: i32 = 100;

/// A bit for each commander who has come.
const COME: &str = "bosses";
/// On a commander: past half already.
const HALF: &str = "half";

pub struct MessiahOuter;

fn is_boss(npc_id: i32) -> bool {
    (FIRST_BOSS..=LAST_BOSS).contains(&npc_id)
}

/// The stronghold an instance NPC was placed in.
fn stronghold_of(ctx: &QuestCtx, npc: i32) -> Option<usize> {
    let at = ctx.world.objects.get_component::<InstanceSpawn>(&npc)?;
    let template = ctx.world.data.instance_templates.get(TEMPLATE_ID)?;
    let group = &template.groups.get(at.group_idx)?.name;
    STRONGHOLDS.iter().position(|s| group.starts_with(s))
}

/// One of the commanders who have not come yet, where the gun stood.
fn bring_commander(ctx: &mut QuestCtx, world: i32) {
    let come = ctx.instance_param(world, COME);
    let left: Vec<i32> = (0..BOSSES.len().to_i32())
        .filter(|n| come & (1 << n) == 0)
        .collect();
    let Some(stronghold) = stronghold_of(ctx, ctx.npc) else {
        return;
    };
    let Some(at) = ctx.npc_location(ctx.npc) else {
        return;
    };
    if left.is_empty() {
        return;
    }
    let n = *ctx.pick(&left);
    ctx.set_instance_param(world, COME, come | (1 << n));
    let Some(boss) = ctx.add_spawn(FIRST_BOSS + n, at, true, 0, world) else {
        return;
    };
    ctx.set_npc_script_value_of(boss, stronghold.to_i32() + 1);
    let banner = FIRST_BANNER + n;
    ctx.instance_screen_message_npc_string(world, banner, TOP_CENTER, 5000, false, &[]);
    ctx.npc_say_of(boss, TEXT + BOSSES[n.to_usize()].0);
}

/// The way on from a stronghold, with two soldiers beside it.
fn open_sayune(ctx: &mut QuestCtx, world: i32, stronghold: usize) {
    let zone = format!("Sayune_{}", FIRST_SAYUNE + stronghold);
    set_sayune_enabled(ctx.world, world, &zone, true);
    let group = format!("{}_SAYUNE", STRONGHOLDS[stronghold]);
    let guards = ctx.spawn_instance_group(world, &group);
    let soldier = guards
        .into_iter()
        .find(|&n| npc_id_of(ctx.world, n) == Some(SOLDIER));
    if let Some(soldier) = soldier {
        ctx.npc_say_of(soldier, USE_THIS_SAYUNE);
    }
    ctx.instance_screen_message_npc_string(world, SAYUNE_ACTIVATED, TOP_CENTER, 7000, false, &[]);
}

impl QuestScript for MessiahOuter {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "MessiahOuter"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MessiahOuter"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ERDA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ERDA, TELEPORTER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[34301, 34302, 34303, 34321, TELEPORTER, 34327]
    }
    fn attack_npcs(&self) -> &[i32] {
        &HUNTED
    }
    fn kill_npcs(&self) -> &[i32] {
        &HUNTED
    }
    fn spawn_npcs(&self) -> &[i32] {
        &STILL
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "enterInstance" if ctx.npc_id == ERDA => {
                let inside = ctx
                    .world
                    .instances
                    .allowed_instance_of(ctx.player)
                    .is_some();
                let gm = crate::game_loop::helpers::is_gm(ctx.world, ctx.player);
                if !inside && !gm {
                    let members = ctx.players_for_each(true, true);
                    if !ctx.is_in_command_channel() || members.len() < COND_MEMBERS {
                        return Some("condNoCommandChannel.html".to_string());
                    }
                    let level = |&m: &i32| crate::game_loop::helpers::level_of(ctx.world, m);
                    if members.iter().any(|m| level(m).unwrap_or(0) < COND_LEVEL) {
                        return Some("condNoLevel.html".to_string());
                    }
                }
                ctx.enter_instance(TEMPLATE_ID);
            }
            "toViolet"
                if ctx.npc_id == TELEPORTER
                    && ctx.instance_template(ctx.player_instance()) == TEMPLATE_ID =>
            {
                ctx.teleport_to(VIOLET_AT.0, VIOLET_AT.1, VIOLET_AT.2);
            }
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.instance_template(ctx.npc_instance()) == TEMPLATE_ID)
            .then(|| format!("{}.html", ctx.npc_id))
    }

    /// `setRandomWalking(false)`.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let still = SpawnActivity {
            random_walk: false,
            random_animation: true,
            return_home: true,
        };
        ctx.world.objects.add_components(&ctx.npc, still);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        let skills: &[Skill] = if is_boss(ctx.npc_id) {
            let (_, keyword, at_half, skills) = &BOSSES[(ctx.npc_id - FIRST_BOSS).to_usize()];
            if ctx.npc_hp_ratio() <= 0.5 && ctx.npc_var_int(HALF) == 0 {
                ctx.set_npc_var_int(HALF, 1);
                if *keyword != 0 {
                    ctx.npc_say(TEXT + keyword);
                }
                match *at_half {
                    Calls(helper) => {
                        let Some(at) = ctx.npc_location(npc) else {
                            return;
                        };
                        for _ in 0..8 {
                            if let Some(helper) = ctx.add_spawn(helper, at, true, 0, world) {
                                ctx.set_npc_summoner(helper, npc);
                            }
                        }
                    }
                    Casts(skill) => {
                        ctx.npc_abort_cast(npc);
                        ctx.npc_do_cast(npc, npc, skill);
                    }
                }
                return;
            }
            skills
        } else {
            &CANNON
        };
        if let Some(target) = ctx.npc_most_hated(npc) {
            let skill = *ctx.pick(skills);
            ctx.npc_do_cast(npc, target, skill);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        if !is_boss(ctx.npc_id) {
            bring_commander(ctx, world);
            return;
        }
        for npc in ctx.instance_all_alive_npcs(world) {
            if ctx.npc_summoner(npc) == ctx.npc {
                ctx.delete_npc_of(npc);
            }
        }
        if let Some(stronghold) = ctx.npc_script_value().to_usize().checked_sub(1) {
            open_sayune(ctx, world, stronghold);
        }
        let beaten = ctx.instance_status(world) + 1;
        ctx.set_instance_status(world, beaten);
        if beaten.to_usize() == STRONGHOLDS.len() {
            for player in ctx.instance_players(world) {
                ctx.play_movie(player, SI_INZONE_FIN);
            }
            for npc in ctx.instance_alive_monsters(world) {
                ctx.delete_npc_of(npc);
            }
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        }
    }
}

/// `all` with the npcs `first`, `first + 1`, … in its places from `at` up to
/// `end`.
const fn with_npcs<const N: usize>(
    mut all: [i32; N],
    mut at: usize,
    end: usize,
    first: i32,
) -> [i32; N] {
    let mut npc = first;
    while at < end {
        all[at] = npc;
        npc += 1;
        at += 1;
    }
    all
}

/// The guns and the commanders.
const HUNTED: [i32; 33] = {
    let mut all = [SIEGE_TANK; 33];
    all[1] = MAGIC_CANNON;
    with_npcs(all, 2, 33, FIRST_BOSS)
};
/// Everyone in the fort who keeps their place: the soldiers, the garrison
/// (24014–24023, 24042–24049) and the commanders.
const STILL: [i32; 50] = {
    let all = with_npcs([SOLDIER; 50], 1, 11, 24014);
    let all = with_npcs(all, 11, 19, 24042);
    with_npcs(all, 19, 50, FIRST_BOSS)
};
