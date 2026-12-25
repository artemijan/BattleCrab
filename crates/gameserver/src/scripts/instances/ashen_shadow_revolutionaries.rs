//! The Ashen Shadow Revolutionaries (instance template 260) — port of
//! `dist/game/data/scripts/instances/AshenShadowRevolutionaries/`: Gludin,
//! occupied. One of five townsfolk waits in a chest by the gate with a task;
//! two signalmen call two commanders, and with the second the town is free.
//!
//! F249: whoever had left could not come back, and each member's entry was
//! asked of the template again.

use crate::game_loop::npc::spawn_scripts::{SpawnActivity, random_animation_enabled};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use crate::scripts::instances::nightmare_kamaloka::may_enter;
use network::server_packets::sm_ids;

pub const TEMPLATE_ID: i32 = 260;

const NETI: i32 = 34095;
const TREASURE_CHEST: i32 = 34101;
const ADONIUS: i32 = 34097;
const KLUTO: i32 = 34098;
const YUYURIA: i32 = 34100;
const QUEST_GIVERS: [i32; 5] = [34096, ADONIUS, KLUTO, 34099, YUYURIA];
const SPY_DWARF: i32 = 23650;
const SIGNALMAN: i32 = 23651;
const ALTAR: i32 = 34103;
const COMMANDERS: [i32; 12] = [
    23653, 23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661, 23662, 23663, 23664,
];
const CAPTIVES: std::ops::RangeInclusive<i32> = 34104..=34135;

const TOWN_ZONE: i32 = 60200;
const ENTER: (i32, i32, i32) = (-77684, 155_984, -3194);
const QUEST_GIVER_AT: (i32, i32, i32, i32) = (-77648, 155_665, -3190, 21220);
const COMMANDER_AT: [(i32, i32, i32, i32); 2] =
    [(-81911, 154_244, -3177, 0), (-83028, 150_866, -3128, 0)];
/// The magic shop, the smithy, the grocery.
const SPY_DWARF_AT: [(i32, i32, i32, i32); 3] = [
    (-81313, 152_102, -3124, 21220),
    (-83168, 155_408, -3175, 64238),
    (-80000, 153_379, -3160, 55621),
];

const FLESH_STONE: i16 = 12;
const MAGIC_SQUARE: i16 = 24;

const TOP_CENTER: i32 = 2;
const THERE_S_NO_ONE_RIGHT: i32 = 83113;
const OPEN_THIS_BOX: i32 = 1802975;
/// How did you know I was here? … I only helped for a little!
const SPY_DWARF_FIRST_LINE: i32 = 1802982;
const SPY_DWARF_LINES: i32 = 6;
const KEEP_THE_FORMATION: i32 = 1802988;

pub struct AshenShadowRevolutionaries;

fn captives(ctx: &QuestCtx, world: i32) -> Vec<i32> {
    ctx.instance_all_alive_npcs(world)
        .into_iter()
        .filter(|&npc| {
            crate::game_loop::npc::npc_id_of(ctx.world, npc)
                .is_some_and(|id| CAPTIVES.contains(&id))
        })
        .collect()
}

fn open_box(ctx: &mut QuestCtx, world: i32) {
    ctx.set_instance_status(world, 1);
    ctx.cancel_timer("chest_talk", ctx.npc, 0);
    ctx.spawn_instance_group(world, "wave_1");
    let giver = QUEST_GIVERS[ctx.roll(5) as usize];
    if let Some(npc) = ctx.spawn_in_instance(world, giver, QUEST_GIVER_AT) {
        ctx.npc_say_of(npc, THERE_S_NO_ONE_RIGHT);
    }
    match giver {
        KLUTO => {
            ctx.spawn_instance_group(world, "goods");
        }
        YUYURIA => {
            ctx.spawn_instance_group(world, "altars");
        }
        _ => {}
    }
    if giver == ADONIUS {
        for captive in ctx.spawn_instance_group(world, "captives") {
            ctx.npc_set_abnormal_visual(captive, FLESH_STONE, true);
            ctx.npc_set_targetable(captive, false);
        }
    } else if ctx.roll(10) < 3 {
        let at = SPY_DWARF_AT[ctx.roll(3) as usize];
        ctx.spawn_in_instance(world, SPY_DWARF, at);
    }
    ctx.instance_screen_message_npc_string(
        world,
        KEEP_THE_FORMATION,
        TOP_CENTER,
        10_000,
        false,
        &[],
    );
}

impl QuestScript for AshenShadowRevolutionaries {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "AshenShadowRevolutionaries"
    }
    fn html_dir(&self) -> &'static str {
        "instances/AshenShadowRevolutionaries"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NETI, TREASURE_CHEST]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NETI, TREASURE_CHEST]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[
            TREASURE_CHEST,
            34151,
            34152,
            34153,
            34154,
            34155,
            34096,
            34097,
            34098,
            34099,
            34100,
        ]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[
            23616, 23617, 23618, 23619, 23620, 23621, 23622, 23623, 23624, 23625, 23626, 23627,
            23628, 23629, 23630, 23631, 23632, 23633, 23634, 23635, 23636, 23637, 23638, 23639,
            23640, 23641, 23642, 23643, 23644, 23645, 23646, 23647, 23648, 23649, 23650, 23651,
            23652, 23653, 23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661, 23662, 23663,
            23664, ALTAR,
        ]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[SPY_DWARF]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            SIGNALMAN, 23653, 23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661, 23662, 23663,
            23664,
        ]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[TOWN_ZONE]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == NETI {
            let not_yet = sm_ids::C1_MAY_NOT_RE_ENTER_YET;
            if may_enter(ctx, TEMPLATE_ID, "must come closer.", not_yet) {
                ctx.enter_instance(TEMPLATE_ID);
            }
            return None;
        }
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return None;
        }
        match event {
            "openBox" if ctx.npc_id == TREASURE_CHEST && ctx.instance_status(world) == 0 => {
                open_box(ctx, world);
            }
            "exitInstance" if ctx.player_instance() == world => {
                instances::exit(ctx.world, ctx.player);
            }
            _ => {}
        }
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        if world == 0 {
            return None;
        }
        if ctx.npc_id == TREASURE_CHEST && ctx.instance_status(world) > 0 {
            return Some("34101-1.html".to_string());
        }
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if ctx.instance_status(instance_id) == 0
            && let Some(chest) = ctx.instance_npc(instance_id, TREASURE_CHEST)
        {
            ctx.add_timer("chest_talk", 1000, chest, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            "chest_talk" if ctx.instance_status(ctx.npc_instance()) == 0 => {
                ctx.npc_say(OPEN_THIS_BOX);
                ctx.add_timer("chest_talk", 10_000, ctx.npc, 0);
            }
            "TELEPORT" => ctx.teleport_to(ENTER.0, ENTER.1, ENTER.2),
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        let status = ctx.instance_status(world);
        if ctx.npc_id == SIGNALMAN {
            let commander = COMMANDERS[ctx.roll(12) as usize];
            ctx.spawn_in_instance(world, commander, COMMANDER_AT[usize::from(status != 1)]);
            return;
        }
        ctx.set_instance_status(world, status + 1);
        if status + 1 < 3 {
            ctx.spawn_instance_group(world, "wave_2");
            return;
        }
        for captive in captives(ctx, world) {
            ctx.npc_set_targetable(captive, true);
            ctx.npc_set_abnormal_visual(captive, FLESH_STONE, false);
            ctx.npc_set_abnormal_visual(captive, MAGIC_SQUARE, true);
        }
        ctx.spawn_instance_group(world, "wave_3");
        let minutes = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(world, minutes);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.roll(10) < 1 {
            let line = SPY_DWARF_FIRST_LINE + ctx.roll(SPY_DWARF_LINES);
            ctx.npc_say(line);
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        // `setRandomWalking(false)`; the animation stays the template's.
        let animates = ctx
            .world
            .objects
            .get_component::<data::model::npc::Npc>(&npc)
            .is_some_and(|n| n.random_animation(&ctx.world.data));
        let activity = SpawnActivity {
            random_walk: false,
            random_animation: random_animation_enabled(ctx.world, npc, animates),
            return_home: true,
        };
        ctx.world.objects.add_components(&npc, activity);
        if ctx.npc_id == ALTAR {
            ctx.npc_set_immobilized(npc, true);
            ctx.npc_disable_core_ai(npc);
        }
    }

    /// `onExitZone`: a player leaving Gludin's zone inside the instance goes
    /// back to the entrance at once, dead or alive — not the Pailakas'
    /// `send_back` (a second later, the living only). On the next tick, out
    /// of the zone pass; not one already teleporting (out of the instance).
    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        let teleporting = ctx
            .world
            .objects
            .get_component::<data::model::Player>(&creature)
            .is_none_or(|p| p.teleporting);
        let world = crate::game_loop::helpers::instance_of(ctx.world, creature);
        if !teleporting && ctx.instance_template(world) == TEMPLATE_ID {
            ctx.add_timer("TELEPORT", 0, 0, creature);
        }
    }
}
