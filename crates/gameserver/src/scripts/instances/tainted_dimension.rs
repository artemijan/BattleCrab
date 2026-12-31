//! Tainted Dimension (instance template 192) — port of
//! `dist/game/data/scripts/instances/TaintedDimension/`, the scene on the way
//! through the Anghel Waterfall into Ancient Arcan: nine priests of Shilen and
//! their leader give nine lives to the Goddess of Destruction. With it the
//! waterfall itself (zone 12015) out of
//! `ai/areas/AncientCityArcan/AncientArcanCity.java`, whose ceremony in the
//! city is in `scripts/ai/areas/ancient_city_arcan/arcan_city.rs`.
//!
//! F250: the dead who rise were to cry out 15 to 18 seconds after they come,
//! and the scene ends after six.

use crate::game_loop::npc::spawn_scripts::{SpawnActivity, random_walk_enabled};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;

pub const TEMPLATE_ID: i32 = 192;
/// `anghel_waterfall_magmeld_teleport`.
const WATERFALL: i32 = 12015;
const ANCIENT_ARCAN_CITY: (i32, i32, i32) = (207_559, 86429, -1000);

const MYSTERIOUS_PRIEST: i32 = 33361;
const WARD: i32 = 33137;
const HUMANS: [i32; 4] = [33365, 33366, 33367, 33369];
const RISEN: [(i32, i32); 2] = [(19117, 4), (19118, 3)];
const VICTIMS: std::ops::RangeInclusive<i32> = 33364..=33372;

const REVIVE: (i32, i32) = (14265, 1);
const LEADER_KILLS: (i32, i32) = (14497, 1);
const WARD_BOOM: (i32, i32) = (14496, 1);
const WARD_BIG_BOOM: (i32, i32) = (14501, 1);

const WARDS_AT: [(i32, i32, i32, i32); 6] = [
    (183_914, 85930, -7748, 0),
    (183_848, 85976, -7759, 0),
    (183_976, 85928, -7759, 0),
    (183_848, 85896, -7759, 0),
    (183_912, 85864, -7759, 0),
    (183_928, 85992, -7759, 0),
];

const GREAT_GODDESS_OF_DESTRUCTION: i32 = 8_888_102;
const DRINK_THE_SACRIFICE: i32 = 8_888_103;
const BRING_DOWN_THE_HAMMER: i32 = 8_888_104;
const FOR_THE_DESTRUCTION: i32 = 8_888_105;
const PLEASE_LET_US_GO: i32 = 8_888_109;
const I_DON_T_WANNA_DIE: i32 = 8_888_111;
const OH_EINHASAD: i32 = 8_888_113;
const DIRTY_SHILEN_S_DOGS: i32 = 8_888_115;
const DEAR_THE_GODDESS: i32 = 2_010_111;
/// Uh ah ah ah ah… Ah ah ah uh uh…
const RISEN_FIRST_LINE: i32 = 44_440_000;

pub struct TaintedDimension;

/// The priests who answer their leader.
fn followers(ctx: &QuestCtx, world: i32) -> Vec<i32> {
    let mut priests = ctx.instance_alive_npcs(world, MYSTERIOUS_PRIEST);
    priests.retain(|&p| p != ctx.npc);
    priests
}

/// The wards in the circle go off one after another.
fn rumble(ctx: &mut QuestCtx, world: i32) {
    for priest in followers(ctx, world) {
        ctx.npc_say_of(priest, FOR_THE_DESTRUCTION);
    }
    for ward in ctx.instance_alive_npcs(world, WARD) {
        match ctx.npc_script_value_of(ward) {
            // The one by the door.
            0 => {}
            1 => {
                ctx.add_timer("WARD_BOOM_TIMER", 7000, ward, 0);
                ctx.add_timer("WARD_MONSTER_TIMER", 20_000, ward, 0);
            }
            n => ctx.add_timer("WARD_SKILL_TIMER", (n - 1).to_u64() * 1000, ward, 0),
        }
    }
}

fn raise_the_dead(ctx: &mut QuestCtx, world: i32) {
    let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    for (id, count) in RISEN {
        for _ in 0..count {
            let at = (x + ctx.roll(401) - 200, y + ctx.roll(401) - 200, z, 0);
            if let Some(risen) = ctx.spawn_in_instance(world, id, at) {
                let wait = 1000 * (1 + ctx.roll(4)).to_u64();
                ctx.add_timer("MONSTER_SAY", wait, risen, 0);
            }
        }
    }
    ctx.add_timer("INSTANCE_FINISH", 6000, ctx.npc, 0);
}

impl QuestScript for TaintedDimension {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "TaintedDimension"
    }
    fn html_dir(&self) -> &'static str {
        ""
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[33373, 33374, 33375, 33376, 33377]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[WATERFALL]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, _zone_id: i32) {
        if ctx.player == 0 {
            return;
        }
        if ctx.other_quest_cond(
            crate::scripts::quests::q10301_shadow_of_terror_blackish_red_fog::QUEST_NAME,
        ) == 3
        {
            ctx.enter_instance(TEMPLATE_ID);
        } else {
            let (x, y, z) = ANCIENT_ARCAN_CITY;
            ctx.teleport_to(x, y, z);
        }
    }

    /// The dead do not stir: `setRandomAnimation(false)`, the walk left as
    /// the template has it.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let walks = ctx
            .world
            .objects
            .get_component::<data::model::npc::Npc>(&npc)
            .and_then(|n| n.template(&ctx.world.data))
            .is_some_and(|t| t.random_walk);
        let still = SpawnActivity {
            random_walk: random_walk_enabled(ctx.world, npc, walks),
            random_animation: false,
            return_home: true,
        };
        ctx.world.objects.add_components(&npc, still);
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, _first_enter: bool) {
        if ctx.instance_status(world) != 0 {
            return;
        }
        ctx.set_instance_status(world, 1);
        for priest in ctx.instance_alive_npcs(world, MYSTERIOUS_PRIEST) {
            if ctx.npc_param(priest, "isLeader").as_deref() == Some("true") {
                ctx.add_timer("LEADER_ACTION_1", 10_000, priest, 0);
            }
        }
        for (n, at) in WARDS_AT.into_iter().enumerate() {
            if let Some(ward) = ctx.spawn_in_instance(world, WARD, at) {
                ctx.set_npc_script_value_of(ward, n as i32 + 1);
            }
        }
        // Between so many seconds and so many.
        for (id, (from, to)) in HUMANS.into_iter().zip([(10, 14), (6, 10), (6, 11), (5, 9)]) {
            for human in ctx.instance_alive_npcs(world, id) {
                let wait = 1000 * (from + ctx.roll(to - from + 1)).to_u64();
                ctx.add_timer("HUMAN_SAY", wait, human, 0);
            }
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match event {
            "LEADER_ACTION_1" => {
                ctx.npc_do_cast(npc, npc, REVIVE);
                ctx.npc_say(GREAT_GODDESS_OF_DESTRUCTION);
                ctx.add_timer("LEADER_ACTION_2", 3000, npc, 0);
            }
            "LEADER_ACTION_2" => {
                ctx.npc_say(DRINK_THE_SACRIFICE);
                ctx.add_timer("LEADER_ACTION_3", 3000, npc, 0);
            }
            "LEADER_ACTION_3" => {
                ctx.npc_say(BRING_DOWN_THE_HAMMER);
                rumble(ctx, world);
                ctx.add_timer("LEADER_ACTION_4", 4000, npc, 0);
            }
            "LEADER_ACTION_4" => {
                ctx.npc_social_action(npc, 1);
                ctx.add_timer("LEADER_ACTION_5", 6000, npc, 0);
            }
            "LEADER_ACTION_5" => {
                ctx.npc_do_cast(npc, npc, LEADER_KILLS);
                for id in VICTIMS {
                    for victim in ctx.instance_alive_npcs(world, id) {
                        ctx.npc_do_die(victim, 0);
                    }
                }
                for priest in followers(ctx, world) {
                    ctx.npc_say_of(priest, DEAR_THE_GODDESS);
                    ctx.npc_social_action(priest, 1);
                }
            }
            "WARD_SKILL_TIMER" => {
                ctx.npc_do_cast(npc, npc, WARD_BOOM);
            }
            "WARD_BOOM_TIMER" => {
                ctx.npc_do_cast(npc, npc, WARD_BIG_BOOM);
            }
            "WARD_MONSTER_TIMER" => raise_the_dead(ctx, world),
            "MONSTER_SAY" => {
                let line = RISEN_FIRST_LINE + ctx.roll(4);
                ctx.npc_say(line);
            }
            "HUMAN_SAY" => {
                let line = match ctx.npc_id {
                    33365 => PLEASE_LET_US_GO,
                    33366 => I_DON_T_WANNA_DIE,
                    33367 => OH_EINHASAD,
                    _ => DIRTY_SHILEN_S_DOGS,
                };
                ctx.npc_say(line);
            }
            "INSTANCE_FINISH" => ctx.finish_instance(world, 0),
            _ => {}
        }
    }
}
