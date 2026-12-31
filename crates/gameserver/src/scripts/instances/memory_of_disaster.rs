//! Memory of Disaster (instance template 200) — port of
//! `dist/game/data/scripts/instances/MemoryOfDisaster/`: Hermuncus calls those
//! who may awaken, at login and with every level from 85, and shows whoever
//! answers how the Dwarven Village fell to Teredor and Trasken, and how the
//! Dark Elves gave themselves to Shilen.
//!
//! F252: the puller, the bouncer, the soldiers of the reinforcement and the
//! Teredor on Wirphy's tail were told their part only after they had come,
//! while the script was already asking for it. That Teredor was to fall at the
//! eightieth blow, but the blows were not kept. The dwarves' charge hung on
//! Bronk, whose corpse is gone before it. The reinforcement stopped to fight,
//! and a soldier of it who fell broke the script, having nobody to bring the
//! next. Trasken and the cannons began each spell inside the one before, which
//! refused it. And whoever left early was still drawn back, into the world's
//! own Dwarven Village.

use crate::game_loop::npc::npc_id_of;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;
use data::model::components::stats::Vitals;

pub const TEMPLATE_ID: i32 = 200;

const INVISIBLE_NPC: i32 = 18919;
const TEREDOR_TRANSPARENT: i32 = 18998;
const TENTACLE: i32 = 19171;
const TEREDOR: i32 = 19172;
const SIEGE_GOLEM: i32 = 19189;
const SWOOP_CANNON: i32 = 19190;
const BRONK: i32 = 19192;
const ROGIN: i32 = 19193;
const SILVERA: i32 = 19194;
const WIRPHY: i32 = 19195;
const SOLDIER: i32 = 19196;
const SOLDIER2: i32 = 19197;
const TOROCCO: i32 = 19198;
const EARTH_WYRM_TRASKEN: i32 = 19217;
const CONTROL_DARKELF_AWAKE: i32 = 33550;
const SACRIFICED_DARK_ELVES: [i32; 6] = [33536, 33538, 33540, 33542, 33544, 33546];
const DWARVES: [i32; 21] = [
    19191, BRONK, ROGIN, TOROCCO, 19199, 19200, 19201, 19202, 19203, 19204, 19205, 19206, 19207,
    19208, 19209, 19210, 19211, 19212, 19213, 19214, 19215,
];

/// `Race.ERTHEIA`.
const ERTHEIA: i32 = 6;

type Skill = (i32, i32);
const SWOOP_CANNON_SKILL: Skill = (16023, 1);
const SIEGE_GOLEM_SLAM: Skill = (16022, 1);
const SIEGE_GOLEM_BUSTER: Skill = (16024, 1);
const PULLER_SKILL: Skill = (16031, 1);
const BOUNCER_SKILL: Skill = (14649, 1);
const TEREDOR_TRANSPARENT_SKILL: Skill = (16021, 1);
const TRASKEN_APPEARS: Skill = (14505, 1);
const TRASKEN_STRIKE: Skill = (14337, 1);
const TRASKEN_STRIKE_AROUND: Skill = (14338, 1);
const TRASKEN_POISON: Skill = (14340, 1);

/// A spell that ends still holds the caster; the next one waits that long.
const NEXT_CAST_MS: u64 = 100;

const TRANSPARENT_1HS: i32 = 15280;

type Spot = (i32, i32, i32);
const BATTLE_PORT: (i32, i32, i32, i32) = (116_063, -183_167, -1480, 64960);
const ROGIN_MOVE: Spot = (116_400, -183_069, -1600);
/// The reinforcement's way through the village.
const GUIDE_WAY: [Spot; 5] = [
    (115_830, -182_103, -1400),
    (115_955, -181_387, -1624),
    (116_830, -180_257, -1176),
    (115_110, -178_852, -896),
    (115_095, -176_978, -808),
];
/// The dwarves go its first three, then one of these.
const DWARVES_GO: usize = 3;
const DWARVES_SCATTER: [Spot; 3] = [
    (117_147, -179_248, -1120),
    (115_110, -178_852, -896),
    (115_959, -178_311, -1064),
];
const GOLEM_AT: (i32, i32, i32, i32) = (116_881, -180_742, -1248, 1843);
const GOLEM_MOVE: Spot = (116_608, -179_205, -1176);
const PULLER_AT: (i32, i32, i32, i32) = (117_100, -181_088, -1272, 19956);
const PULLER_TELEPORT: Spot = (115_899, -181_931, -1424);
const FLIGHT_AT: (i32, i32, i32, i32) = (116_361, -179_760, -1128, 57533);
const WIRPHY_MOVE: Spot = (116_639, -179_990, -1160);
const SILVERA_MOVE: Spot = (116_880, -179_821, -1144);
const TEREDORS_AT: [(i32, i32, i32, i32); 3] = [
    (117_100, -181_088, -1272, 19956),
    (116_925, -180_420, -1200, 46585),
    (116_656, -180_461, -1240, 56363),
];
const CHASER_AT: (i32, i32, i32, i32) = (116_016, -179_503, -1040, 58208);
const EARTHWORM_AT: (i32, i32, i32, i32) = (116_511, -178_729, -1176, 58208);
const DE_VILLAGE_START: Spot = (10400, 17092, -4584);

const FIRE_IN_DWARVEN_VILLAGE: i32 = 23_120_700;
const SC_AWAKENING_OPENING: i32 = 45;
const SC_AWAKENING_OPENING_C: i32 = 56;
const SC_AWAKENING_OPENING_D: i32 = 57;
const SC_AWAKENING_OPENING_F: i32 = 59;
const TOP_CENTER: i32 = 2;

/// "Watch the Dwarven Village Last Stand".
const LAST_STAND: i32 = 1_620_096;
/// "Free the Giant from his imprisonment and awaken your true power."
const FREE_THE_GIANT: i32 = 1_811_216;
const HELP_ME: i32 = 1_620_047;
const A_MONSTER_ON_MY_TAIL: i32 = 1_620_048;
const NO_WAY: i32 = 1_620_049;
const MY_GOD: i32 = 1_620_050;
const MM_I_SEE: i32 = 1_620_051;
const BRONK_DIES: i32 = 1_620_057;
const ROGIN_IM_HERE: i32 = 1_620_058;
const CHIEF: i32 = 1_620_077;
/// "Chief, reporting in." and Rogin's three after it.
const ROGIN_REPORTS: [i32; 4] = [1_620_073, 1_620_074, 1_620_075, 1_620_076];
/// "Thank you for the report Rogin." and Bronk's four after it.
const BRONK_SPEAKS: [i32; 5] = [1_620_052, 1_620_053, 1_620_054, 1_620_055, 1_620_056];
const BRONK_HEADING: i32 = 17036;
/// "Bronk!!!" and the rest.
const SHOUT_BRONK_DEATH: (i32, i32) = (1_620_059, 4);
/// "Silvera!!!!" and the rest.
const SHOUT_SILVERA_DEATH: (i32, i32) = (1_620_063, 5);
/// "For Bronk!!!" and the rest.
const SHOUT_RUN: (i32, i32) = (1_620_068, 5);
/// "Gah...Shilen... Why must you make us suffer..." and the rest.
const SHOUT_SACRIFICE: (i32, i32) = (50853, 9);

/// What an invisible NPC or a soldier is for.
const PART: &str = "part";
const PULLER: i32 = 1;
const BOUNCER: i32 = 2;
const GUIDE: i32 = 3;
const TALK: &str = "talkId";
const BLOWS: &str = "attackCount";
const LEADER_KILLER: &str = "isLeaderKiller";

const CREATURE_SEE_NPCS: &[i32] = &[
    TENTACLE,
    SOLDIER,
    SOLDIER2,
    TEREDOR,
    INVISIBLE_NPC,
    CONTROL_DARKELF_AWAKE,
];

const DAMAGE_RECEIVED_NPCS: &[i32] = &[
    BRONK,
    TENTACLE,
    SOLDIER,
    SOLDIER2,
    TEREDOR,
    SIEGE_GOLEM,
    WIRPHY,
    SILVERA,
];

const MOVE_FINISHED_NPCS: &[i32] = &[
    SOLDIER, WIRPHY, SILVERA, 19191, BRONK, ROGIN, TOROCCO, 19199, 19200, 19201, 19202, 19203,
    19204, 19205, 19206, 19207, 19208, 19209, 19210, 19211, 19212, 19213, 19214, 19215,
];

pub struct MemoryOfDisaster;

fn in_memory(ctx: &QuestCtx) -> Option<i32> {
    let world = ctx.npc_instance();
    (ctx.instance_template(world) == TEMPLATE_ID).then_some(world)
}

fn one_of(ctx: &mut QuestCtx, (first, many): (i32, i32)) -> i32 {
    first + ctx.roll(many)
}

fn dwarves(ctx: &QuestCtx, world: i32) -> Vec<i32> {
    let there = |&id: &i32| ctx.instance_alive_npcs(world, id);
    DWARVES.iter().flat_map(there).collect()
}

/// Those called: `onPlayerLogin` and `onPlayerLevelChanged`.
fn call(ctx: &mut QuestCtx) {
    const JUDICATOR: i32 = 136;
    if ctx.world.cfg.character.disable_tutorial
        || !ctx.world.cfg.character.awakening_enabled
        || ctx.player_level() <= 84
        || !ctx.is_in_category("FOURTH_CLASS_GROUP")
        || ctx.is_subclass_active()
        || ctx.player_class_id() == JUDICATOR
        || ctx.player_race() == ERTHEIA
    {
        return;
    }
    let class = ctx.player_class_id();
    for next in ctx.world.data.skill_trees.next_classes(class) {
        ctx.send_call_to_change_class(next);
        ctx.send_screen_message_npc_string(FREE_THE_GIANT, TOP_CENTER, 5000);
    }
}

/// `addSpawn(summoner, npcId, loc, true, instanceId)`.
fn bring(ctx: &mut QuestCtx, world: i32, by: i32, npc_id: i32, spread: bool) -> Option<i32> {
    let at = ctx.npc_location(by)?;
    let npc = ctx.add_spawn(npc_id, at, spread, 0, world)?;
    ctx.set_npc_summoner(npc, by);
    Some(npc)
}

/// Where one fell, whoever had brought them brings the next.
fn bring_next(ctx: &mut QuestCtx, world: i32, npc_id: i32) {
    let by = ctx.npc_summoner(ctx.npc);
    let Some(at) = ctx.npc_location(ctx.npc).filter(|_| by != 0) else {
        return;
    };
    if let Some(next) = ctx.add_spawn(npc_id, at, true, 0, world) {
        ctx.set_npc_summoner(next, by);
    }
}

fn bounce(ctx: &mut QuestCtx, world: i32) {
    if let Some(bouncer) = bring(ctx, world, ctx.npc, INVISIBLE_NPC, false) {
        ctx.set_npc_var_int_of(bouncer, PART, BOUNCER);
        ctx.npc_do_cast(bouncer, bouncer, BOUNCER_SKILL);
    }
}

/// The `onSpawn` of those the instance starts with.
fn set_the_scene(ctx: &mut QuestCtx, world: i32) {
    for npc in ctx.instance_alive_npcs(world, SWOOP_CANNON) {
        ctx.npc_do_cast(npc, npc, SWOOP_CANNON_SKILL);
    }
    for npc in ctx.instance_alive_npcs(world, INVISIBLE_NPC) {
        match ctx.npc_param(npc, "type").as_deref() {
            Some("FIGHT") => {
                let monster = ctx.npc_param_int(npc, "npcId", TENTACLE);
                bring(ctx, world, npc, monster, true);
                let more = ctx.roll(3);
                bring(ctx, world, npc, SOLDIER, true);
                for _ in 0..more {
                    bring(ctx, world, npc, SOLDIER2, true);
                }
            }
            Some("EVENT_B") => ctx.add_timer("WARNING_TIME", 180_000, npc, 0),
            Some("EVENT_C") => {
                let Some(golem) = ctx.add_spawn(SIEGE_GOLEM, GOLEM_AT, false, 0, world) else {
                    continue;
                };
                ctx.npc_set_invul(golem, true);
                for at in TEREDORS_AT {
                    if let Some(teredor) = ctx.add_spawn(TEREDOR, at, false, 0, world) {
                        ctx.set_npc_script_value_of(teredor, 1);
                        ctx.npc_attack_desire(teredor, golem);
                    }
                }
            }
            Some("REINFORCE") => ctx.add_timer("REINFORCE_SPAWN", 30_000, npc, 0),
            _ => {}
        }
    }
}

/// The soldiers' and dwarves' way: the point after the one reached.
fn next_on_the_way(ctx: &QuestCtx) -> Option<usize> {
    let (x, y, _, _) = ctx.npc_location(ctx.npc)?;
    let reached = |p: &Spot| (p.0 - x).abs() <= 20 && (p.1 - y).abs() <= 20;
    GUIDE_WAY.iter().position(reached).map(|at| at + 1)
}

impl QuestScript for MemoryOfDisaster {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "MemoryOfDisaster"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MemoryOfDisaster"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn move_finished_npcs(&self) -> &[i32] {
        MOVE_FINISHED_NPCS
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[
            SIEGE_GOLEM,
            INVISIBLE_NPC,
            TEREDOR_TRANSPARENT,
            EARTH_WYRM_TRASKEN,
            SWOOP_CANNON,
        ]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        CREATURE_SEE_NPCS
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[BRONK, SILVERA]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        DAMAGE_RECEIVED_NPCS
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        call(ctx);
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, _old_level: i32, _new_level: i32) {
        call(ctx);
    }

    fn on_call_to_change_class(&self, ctx: &mut QuestCtx) {
        if !ctx.world.cfg.character.awakening_enabled {
            return;
        }
        ctx.enter_instance(TEMPLATE_ID);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        if first_enter {
            set_the_scene(ctx, instance_id);
            ctx.add_timer("OPENING_SCENE", 1000, 0, ctx.player);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player) = (ctx.npc, ctx.player);
        let world = if npc != 0 {
            ctx.npc_instance()
        } else {
            ctx.player_instance()
        };
        let gone = player != 0 && ctx.player_instance() != world;
        if gone || ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match event {
            // `instance.getPlayers().forEach(…)`: everyone in the world.
            "OPENING_SCENE" => {
                ctx.instance_event_trigger(world, FIRE_IN_DWARVEN_VILLAGE, true);
                for p in ctx.instance_players(world) {
                    ctx.play_movie(p, SC_AWAKENING_OPENING);
                    ctx.add_timer("EARTHQUAKE", 10_000, 0, p);
                    ctx.add_timer("END_OF_OPENING_SCENE", 32_000, 0, p);
                }
            }
            "EARTHQUAKE" => {
                ctx.instance_earthquake(world, player, 50, 4);
                ctx.add_timer("EARTHQUAKE", 10_000, 0, player);
            }
            "END_OF_OPENING_SCENE" => {
                let (x, y, z, heading) = BATTLE_PORT;
                ctx.teleport_to_with_heading(x, y, z, heading);
                ctx.add_timer("SPAWN_ROGIN", 10_000, 0, player);
            }
            "SPAWN_ROGIN" => {
                ctx.send_screen_message_npc_string(LAST_STAND, TOP_CENTER, 5000);
                for rogin in ctx.spawn_instance_group(world, "ROGIN") {
                    ctx.npc_set_running(rogin);
                    ctx.npc_move_to(rogin, ROGIN_MOVE);
                }
            }
            "ROGIN_TALK" => {
                let line = ctx.npc_var_int(TALK);
                ctx.npc_say(ROGIN_REPORTS[line.clamp(0, 3).to_usize()]);
                if line == 1 {
                    for (who, says) in [(TOROCCO, ROGIN_IM_HERE), (BRONK, MM_I_SEE)] {
                        if let Some(who) = ctx.instance_npc(world, who) {
                            ctx.npc_say_of(who, says);
                        }
                    }
                }
                if line < 3 {
                    ctx.set_npc_var_int(TALK, line + 1);
                    ctx.add_timer("ROGIN_TALK", 2000, npc, 0);
                } else if let Some(bronk) = ctx.instance_npc(world, BRONK) {
                    ctx.add_timer("BRONK_TALK", 2000, bronk, 0);
                }
            }
            "BRONK_TALK" => {
                let line = ctx.npc_var_int(TALK);
                if let Some(&says) = BRONK_SPEAKS.get(line.to_usize()) {
                    ctx.npc_say(says);
                    ctx.set_npc_var_int(TALK, line + 1);
                    ctx.add_timer("BRONK_TALK", 2000, npc, 0);
                    if line < 2 {
                        ctx.npc_set_heading(npc, BRONK_HEADING);
                        ctx.npc_broadcast_info(npc);
                    }
                    return;
                }
                for tentacle in ctx.spawn_instance_group(world, "TENTACLE") {
                    ctx.set_npc_var_int_of(tentacle, LEADER_KILLER, 1);
                    ctx.npc_attack_desire(tentacle, npc);
                }
            }
            "REINFORCE_SPAWN" => {
                if let Some(at) = ctx.npc_location(npc)
                    && let Some(soldier) = ctx.add_spawn(SOLDIER, at, false, 0, world)
                {
                    ctx.set_npc_var_int_of(soldier, PART, GUIDE);
                    ctx.npc_set_running(soldier);
                    ctx.npc_move_to(soldier, GUIDE_WAY[0]);
                }
                ctx.add_timer("REINFORCE_SPAWN", 40_000, npc, 0);
            }
            "ATTACK_TIME" => {
                let mut killers = ctx.instance_alive_npcs(world, TENTACLE);
                killers.retain(|&t| ctx.npc_var_int_of(t, LEADER_KILLER) != 0);
                if killers.is_empty() {
                    return;
                }
                for dwarf in dwarves(ctx, world) {
                    let killer = *ctx.pick(&killers);
                    ctx.npc_attack_desire(dwarf, killer);
                }
            }
            "RUN_TIME" => {
                for dwarf in dwarves(ctx, world) {
                    ctx.npc_set_running(dwarf);
                    let says = one_of(ctx, SHOUT_RUN);
                    ctx.npc_say_of(dwarf, says);
                    ctx.npc_move_to(dwarf, GUIDE_WAY[0]);
                }
            }
            "TEREDOR_SUICIDE" => ctx.npc_do_die(npc, 0),
            "WARNING_TIME" => {
                if let Some(puller) = ctx.add_spawn(INVISIBLE_NPC, PULLER_AT, false, 0, world) {
                    ctx.set_npc_var_int_of(puller, PART, PULLER);
                    ctx.npc_do_cast(puller, puller, PULLER_SKILL);
                }
            }
            "SECOND_PULL" => {
                // It strolls about meanwhile, and nobody casts walking.
                ctx.npc_stop_move(npc);
                ctx.npc_do_cast(npc, npc, PULLER_SKILL);
                ctx.add_timer("DESPAWN_PULLER", 3000, npc, 0);
            }
            "DESPAWN_PULLER" | "DESPAWN_AWAKENING_GUIDE" => ctx.delete_npc_of(npc),
            "CHASING_TRAJAN_TIME" => {
                if let Some(teredor) = ctx.add_spawn(TEREDOR, CHASER_AT, false, 0, world) {
                    ctx.set_npc_script_value_of(teredor, 2);
                }
                for (who, to) in [(WIRPHY, WIRPHY_MOVE), (SILVERA, SILVERA_MOVE)] {
                    if let Some(who) = ctx.add_spawn(who, FLIGHT_AT, false, 0, world) {
                        // Java bug, fixed as Java means: the script sends the
                        // Teredor at Wirphy and Wirphy's attacker on at
                        // Silvera, but both templates are untargetable, so
                        // `doAutoAttack` refused every swing and the chase
                        // never ended.
                        ctx.npc_set_targetable(who, true);
                        ctx.npc_set_running(who);
                        ctx.npc_move_to(who, to);
                    }
                }
            }
            "EARTHWORM_TIME" => {
                if let Some(it) = ctx.add_spawn(TEREDOR_TRANSPARENT, EARTHWORM_AT, false, 0, world)
                {
                    ctx.npc_do_cast(it, it, TEREDOR_TRANSPARENT_SKILL);
                }
            }
            "ENTER_EVENT" => {
                ctx.npc_do_cast(npc, npc, TRASKEN_APPEARS);
                ctx.instance_earthquake(world, npc, 50, 4);
                ctx.add_timer("TRASKEN_UNEQUIP", 2000, npc, 0);
            }
            "STRIKE" => {
                let golem = ctx.instance_alive_npcs(world, SIEGE_GOLEM).first().copied();
                ctx.npc_do_cast(npc, golem.unwrap_or(npc), TRASKEN_STRIKE);
            }
            "POISON" => {
                ctx.npc_do_cast(npc, npc, TRASKEN_POISON);
            }
            "STRIKE_AROUND" => {
                ctx.npc_do_cast(npc, npc, TRASKEN_STRIKE_AROUND);
            }
            "FIRE" => {
                ctx.npc_do_cast(npc, npc, SWOOP_CANNON_SKILL);
            }
            "GOLEM_GOES" => {
                ctx.npc_set_running(npc);
                ctx.npc_move_to(npc, GOLEM_MOVE);
            }
            "TRASKEN_UNEQUIP" => ctx.npc_set_lhand(npc, 0),
            "PC_TEL_TIME" => {
                ctx.instance_event_trigger(world, FIRE_IN_DWARVEN_VILLAGE, false);
                ctx.cancel_timer("EARTHQUAKE", 0, player);
                let heading = ctx.roll(65520);
                let (x, y, z) = DE_VILLAGE_START;
                ctx.teleport_to_with_heading(x, y, z, heading);
            }
            "OPENING_DE_SCENE" => {
                ctx.play_movie(player, SC_AWAKENING_OPENING_D);
                ctx.add_timer("TIMER_ID_OP_SCEN_END", 25_000, npc, player);
            }
            // `SCE_J4D_DARK_ELF_START` reaches every one of them.
            "TIMER_ID_OP_SCEN_END" => {
                for id in SACRIFICED_DARK_ELVES {
                    for elf in ctx.instance_alive_npcs(world, id) {
                        let after = ctx.roll(60_000).to_u64() + 5000;
                        ctx.add_timer("TIMER_ID_DIE", after, elf, 0);
                    }
                }
                ctx.add_timer("TIMER_ID_END", 60_000, npc, player);
            }
            "TIMER_ID_DIE" => {
                let says = one_of(ctx, SHOUT_SACRIFICE);
                ctx.npc_say(says);
                ctx.npc_do_die(npc, npc);
                ctx.npc_cancel_decay(npc);
            }
            "TIMER_ID_END" => {
                ctx.play_movie(player, SC_AWAKENING_OPENING_F);
                ctx.add_timer("TIMER_ID_FINAL_ED_SCEN_END", 40_000, npc, player);
            }
            "TIMER_ID_FINAL_ED_SCEN_END" => {
                ctx.finish_instance(world, 0);
                ctx.tutorial_show_html_file("calltochange_end.htm");
            }
            _ => {}
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let Some(world) = in_memory(ctx) else {
            return;
        };
        let npc = ctx.npc;
        if ctx.player == 0 {
            let Some(id) = npc_id_of(ctx.world, creature) else {
                return;
            };
            let soldier = id == SOLDIER || id == SOLDIER2;
            let fights = match ctx.npc_id {
                SOLDIER | SOLDIER2 if ctx.npc_var_int(PART) != GUIDE => {
                    id == TENTACLE || (id == TEREDOR && ctx.npc_script_value_of(creature) != 2)
                }
                TENTACLE => soldier,
                TEREDOR => soldier && ctx.npc_script_value() != 2,
                _ => false,
            };
            if fights {
                ctx.npc_attack_desire(npc, creature);
            }
            return;
        }
        if ctx.npc_id == CONTROL_DARKELF_AWAKE {
            ctx.add_timer("OPENING_DE_SCENE", 1000, npc, ctx.player);
            return;
        }
        if ctx.npc_id != INVISIBLE_NPC {
            return;
        }
        if ctx.npc_var_int(PART) == PULLER {
            ctx.send_screen_message_npc_string(LAST_STAND, TOP_CENTER, 5000);
        }
        match ctx.npc_param(npc, "type").as_deref() {
            Some("EVENT_B") => return ctx.cancel_timer("WARNING_TIME", npc, 0),
            Some("EVENT_C") => {}
            _ => return,
        }
        let Some(golem) = ctx.instance_npc(world, SIEGE_GOLEM) else {
            return;
        };
        if ctx.npc_script_value_of(golem) != 0 {
            return;
        }
        ctx.set_npc_script_value_of(golem, 1);
        ctx.npc_abort_attack(golem);
        ctx.npc_abort_cast(golem);
        ctx.npc_do_cast(golem, golem, SIEGE_GOLEM_SLAM);
        for teredor in ctx.instance_alive_npcs(world, TEREDOR) {
            if ctx.npc_script_value_of(teredor) == 1 {
                ctx.add_timer("TEREDOR_SUICIDE", 10_000, teredor, 0);
            }
        }
        ctx.add_timer("CHASING_TRAJAN_TIME", 5000, npc, 0);
        ctx.add_timer("EARTHWORM_TIME", 15_000, npc, 0);
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let Some(world) = in_memory(ctx) else {
            return;
        };
        let npc = ctx.npc;
        match ctx.npc_id {
            WIRPHY => {
                ctx.npc_say(HELP_ME);
                for teredor in ctx.instance_alive_npcs(world, TEREDOR) {
                    if ctx.npc_script_value_of(teredor) == 2 {
                        ctx.npc_attack_desire(teredor, npc);
                    }
                }
            }
            SILVERA => ctx.npc_say(A_MONSTER_ON_MY_TAIL),
            SOLDIER => {
                if ctx.npc_var_int(PART) == GUIDE
                    && let Some(next) = next_on_the_way(ctx)
                {
                    match GUIDE_WAY.get(next) {
                        Some(&to) => ctx.npc_move_to(npc, to),
                        None => ctx.add_timer("DESPAWN_AWAKENING_GUIDE", 1000, npc, 0),
                    }
                }
            }
            _ => {
                let at = ctx.npc_location(npc).map(|(x, y, _, _)| (x, y));
                if ctx.npc_id == ROGIN && at == Some((ROGIN_MOVE.0, ROGIN_MOVE.1)) {
                    ctx.add_timer("ROGIN_TALK", 3000, npc, 0);
                    return;
                }
                match next_on_the_way(ctx) {
                    Some(next) if next < DWARVES_GO => ctx.npc_move_to(npc, GUIDE_WAY[next]),
                    Some(DWARVES_GO) => {
                        let to = *ctx.pick(&DWARVES_SCATTER);
                        ctx.npc_move_to(npc, to);
                    }
                    _ => {}
                }
            }
        }
    }

    /// `onCreatureAttacked`: most here fall after so many blows.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        let world = in_memory(ctx)?;
        let attacker_id = npc_id_of(ctx.world, attacker)?;
        let npc = ctx.npc;
        if ctx
            .world
            .objects
            .get_component::<Vitals>(&npc)
            .is_none_or(|v| v.dead)
        {
            return None;
        }
        let blows = ctx.npc_var_int(BLOWS) + 1;
        ctx.set_npc_var_int(BLOWS, blows);
        match ctx.npc_id {
            BRONK => ctx.npc_do_die(npc, attacker),
            SOLDIER | SOLDIER2 if blows == 10 => {
                ctx.npc_do_die(npc, attacker);
                bring_next(ctx, world, SOLDIER);
            }
            TENTACLE => {
                let leader_killer = ctx.npc_var_int(LEADER_KILLER) != 0;
                if blows < if leader_killer { 5 } else { 20 } {
                    ctx.npc_attack_desire(npc, attacker);
                } else {
                    ctx.npc_do_die(npc, attacker);
                    if !leader_killer {
                        bring_next(ctx, world, TENTACLE);
                    }
                }
            }
            TEREDOR if ctx.npc_script_value() == 0 => {
                if blows < 20 {
                    ctx.npc_attack_desire(npc, attacker);
                } else {
                    ctx.npc_do_die(npc, attacker);
                    bring_next(ctx, world, TEREDOR);
                }
            }
            TEREDOR if ctx.npc_script_value() == 2 => {
                if blows < 80 && attacker_id != SIEGE_GOLEM {
                    ctx.npc_attack_desire(npc, attacker);
                    return None;
                }
                ctx.npc_do_die(npc, attacker);
                if let Some(golem) = ctx.instance_npc(world, SIEGE_GOLEM) {
                    ctx.npc_abort_attack(golem);
                    ctx.npc_abort_cast(golem);
                    ctx.npc_move_to(golem, GOLEM_MOVE);
                }
            }
            SIEGE_GOLEM if ctx.npc_script_value() == 0 => {
                ctx.npc_do_cast(npc, attacker, SIEGE_GOLEM_BUSTER);
            }
            WIRPHY => {
                ctx.npc_say(NO_WAY);
                ctx.npc_do_die(npc, 0);
                if let Some(silvera) = ctx.instance_npc(world, SILVERA) {
                    ctx.npc_do_auto_attack(attacker, silvera);
                    ctx.npc_attack_desire(attacker, silvera);
                }
            }
            SILVERA => {
                ctx.npc_say(MY_GOD);
                ctx.npc_do_die(npc, 0);
                if let Some(golem) = ctx.instance_npc(world, SIEGE_GOLEM) {
                    ctx.npc_do_auto_attack(golem, attacker);
                    ctx.npc_attack_desire(golem, attacker);
                }
            }
            _ => {}
        }
        None
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let Some(world) = in_memory(ctx) else {
            return;
        };
        let bronk = ctx.npc_id == BRONK;
        for dwarf in dwarves(ctx, world) {
            let says = if !bronk {
                one_of(ctx, SHOUT_SILVERA_DEATH)
            } else if npc_id_of(ctx.world, dwarf) == Some(ROGIN) {
                CHIEF
            } else {
                one_of(ctx, SHOUT_BRONK_DEATH)
            };
            ctx.npc_say_of(dwarf, says);
        }
        if bronk {
            ctx.npc_say(BRONK_DIES);
            // Not his own timers: they end with his corpse.
            if let Some(keeper) = ctx.instance_npc(world, INVISIBLE_NPC) {
                ctx.add_timer("ATTACK_TIME", 1000, keeper, 0);
                ctx.add_timer("RUN_TIME", 10_000, keeper, 0);
            }
        }
    }

    fn on_spell_finished(&self, ctx: &mut QuestCtx, skill_id: i32) {
        let Some(world) = in_memory(ctx) else {
            return;
        };
        let npc = ctx.npc;
        match ctx.npc_id {
            SIEGE_GOLEM if skill_id == SIEGE_GOLEM_SLAM.0 => {
                ctx.add_timer("GOLEM_GOES", 3100, npc, 0);
            }
            INVISIBLE_NPC if skill_id == PULLER_SKILL.0 && ctx.npc_script_value() == 0 => {
                ctx.npc_teleport(npc, PULLER_TELEPORT);
                ctx.set_npc_script_value(1);
                ctx.add_timer("SECOND_PULL", 2000, npc, 0);
            }
            INVISIBLE_NPC if skill_id == BOUNCER_SKILL.0 => ctx.delete_npc_of(npc),
            TEREDOR_TRANSPARENT if skill_id == TEREDOR_TRANSPARENT_SKILL.0 => {
                bounce(ctx, world);
                if let Some(trasken) = bring(ctx, world, npc, EARTH_WYRM_TRASKEN, false) {
                    ctx.npc_set_lhand(trasken, TRANSPARENT_1HS);
                    ctx.add_timer("ENTER_EVENT", 5000, trasken, 0);
                }
                ctx.delete_npc_of(npc);
            }
            EARTH_WYRM_TRASKEN => {
                let first = ctx.npc_script_value() == 0;
                if skill_id == TRASKEN_APPEARS.0 {
                    if let Some(&player) = ctx.instance_players(world).first() {
                        ctx.play_movie(player, SC_AWAKENING_OPENING_C);
                        ctx.add_timer("PC_TEL_TIME", 23_000, npc, player);
                    }
                    ctx.add_timer("STRIKE", NEXT_CAST_MS, npc, 0);
                } else if skill_id == TRASKEN_STRIKE.0 {
                    if first {
                        if let Some(golem) = ctx.instance_npc(world, SIEGE_GOLEM) {
                            ctx.npc_do_die(golem, npc);
                        }
                        bounce(ctx, world);
                    }
                    ctx.add_timer("POISON", NEXT_CAST_MS, npc, 0);
                } else if skill_id == TRASKEN_POISON.0 {
                    ctx.add_timer("STRIKE_AROUND", NEXT_CAST_MS, npc, 0);
                    if first {
                        bounce(ctx, world);
                        ctx.set_npc_script_value(1);
                    }
                } else if skill_id == TRASKEN_STRIKE_AROUND.0 {
                    ctx.add_timer("STRIKE", NEXT_CAST_MS, npc, 0);
                }
            }
            SWOOP_CANNON => ctx.add_timer("FIRE", 10_100, npc, 0),
            _ => {}
        }
    }
}
