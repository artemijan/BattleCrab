//! Disciples' Necropolis Past (instance template 112) — port of
//! `dist/game/data/scripts/instances/SSQDisciplesNecropolisPast/`: five rooms
//! of Shilen's Lilim, and behind them Anakim and Lilith at each other's
//! throats around the four sealing devices
//! ([`crate::scripts::quests::q00196_seven_signs_seal_of_the_emperor`]).
//!
//! F246: Anakim spoke for Shilen and Lilith for Einhasad, and it was Lilith
//! who begged the player to turn on the devices; each has their own lines now.
//! Their fight ran on the player who opened the door, anew with every press,
//! and stopped for good once that player had been away; it belongs to the two
//! of them now, and the door opens once. The gatekeeper opened it and said
//! there was no quest here.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q00196_seven_signs_seal_of_the_emperor as q00196;
use network::server_packets::{npc_say_param_typed, npc_say_typed, sm_ids};

pub const TEMPLATE_ID: i32 = 112;

const SEAL_DEVICE: i32 = 27384;
const PROMISE_OF_MAMMON: i32 = 32585;
const SHUNAIMAN: i32 = 32586;
const LEON: i32 = 32587;
const DISCIPLES_GATEKEEPER: i32 = 32657;

const LILITH: i32 = 32715;
const ANAKIM: i32 = 32718;
/// Each with the blow they deal for show.
const LILITH_GROUP: [(i32, i32); 3] = [(LILITH, 6187), (32716, 6188), (32717, 6190)];
const ANAKIM_GROUP: [(i32, i32); 4] = [(ANAKIM, 6191), (32719, 6192), (32720, 6194), (32721, 6195)];

const LILIM_BUTCHER: i32 = 27371;
const LILIM_MAGUS: i32 = 27372;
const LILIM_KNIGHT_ERRANT: i32 = 27373;
const SHILENS_EVIL_THOUGHTS1: i32 = 27374;
const SHILENS_EVIL_THOUGHTS2: i32 = 27375;
const LILIM_KNIGHT: i32 = 27376;
const LILIM_SLAYER: i32 = 27377;
const LILIM_GREAT_MAGUS: i32 = 27378;
const LILIM_GUARD_KNIGHT: i32 = 27379;
const LILIM: [i32; 9] = [
    LILIM_BUTCHER,
    LILIM_MAGUS,
    LILIM_KNIGHT_ERRANT,
    SHILENS_EVIL_THOUGHTS1,
    SHILENS_EVIL_THOUGHTS2,
    LILIM_KNIGHT,
    LILIM_SLAYER,
    LILIM_GREAT_MAGUS,
    LILIM_GUARD_KNIGHT,
];

const SACRED_SWORD_OF_EINHASAD: i32 = 15310;
const SEAL_OF_BINDING: i32 = 13846;
const SEAL_ISOLATION: (i32, i32) = (5980, 3);

const ENTER: (i32, i32, i32) = (-89554, 216_078, -7488);
/// How many have to fall for each room's door.
const DOORS: [(i64, i32); 5] = [
    (4, 17240102),
    (10, 17240104),
    (18, 17240106),
    (28, 17240108),
    (40, 17240110),
];
const DISCIPLES_NECROPOLIS_DOOR: i32 = 17240111;

/// `Movie.SSQ_SEALING_EMPEROR_1ST` and `_2ND`.
const SEALING_EMPEROR_1ST: i32 = 12;
const SEALING_EMPEROR_2ND: i32 = 13;

const NPC_SHOUT: i32 = 23;
const NPC_WHISPER: i32 = 24;

const THE_VICTORY_OVER_THIS_WAR_BELONGS_TO_SHILEN: i32 = 19615;
const LILITH_SHOUT: [i32; 3] = [
    19616, // How dare you try to contend against me in strength? Ridiculous.
    19617, // Anakim! In the name of Great Shilen, I will cut your throat!
    19618, // You cannot be the match of Lilith. I'll teach you a lesson!
];
const FOR_THE_ETERNITY_OF_EINHASAD: i32 = 19606;
const MY_POWERS_WEAKENING: i32 = 19611;
/// What Anakim shouts, and what they whisper to the player with it.
const ANAKIM_SHOUT: [(i32, i32); 3] = [
    // You are not capable of confronting us! / All 4 sealing devices must be
    // turned on!!!
    (19607, 19612),
    // I'll show you the real power of Einhasad! / Lilith's attack is getting
    // stronger! Go ahead and turn it on!
    (19608, 19613),
    // Go destroy the offsprings of Shillien!!! / Dear $s1, give me more
    // strength.
    (19609, DEAR_S1_GIVE_ME_MORE_STRENGTH),
];
const DEAR_S1_GIVE_ME_MORE_STRENGTH: i32 = 19614;

const THIS_PLACE_ONCE_BELONGED_TO_LORD_SHILEN: i32 = 1000268;
const WHO_DARES_ENTER_THIS_PLACE: i32 = 1000208;
const THOSE_WHO_ARE_AFRAID_SHOULD_GET_AWAY: i32 = 1000108;
const LEAVE_NOW: i32 = 1000222;
const SOME_DAY_YOU_WILL_ACCOMPLISH_THIS_MISSION: i32 = 1000247;
const WHY_ARE_YOU_GETTING_IN_OUR_WAY: i32 = 1000270;
const FOR_SHILEN: i32 = 8564;

pub struct SsqDisciplesNecropolisPast;

/// Everyone of `group` who is free deals a blow to one of `others`.
fn blows(ctx: &mut QuestCtx, world: i32, group: &[(i32, i32)], others: &[(i32, i32)]) {
    let targets: Vec<i32> = others
        .iter()
        .filter_map(|&(id, _)| ctx.instance_npc(world, id))
        .collect();
    if targets.is_empty() {
        return;
    }
    for &(id, skill) in group {
        // `!caster.isCastingNow(isAnyNormalType)`: one already casting is
        // passed over, before the target roll.
        if let Some(caster) = ctx.instance_npc(world, id)
            && !ctx
                .world
                .objects
                .has_component::<data::model::components::combat::Casting>(&caster)
        {
            let target = targets[ctx.roll(targets.len() as i32) as usize];
            ctx.npc_do_cast(caster, target, (skill, 1));
        }
    }
}

/// A whisper of Anakim's to every player within 2000.
fn whisper(ctx: &mut QuestCtx, anakim: i32, line: i32) {
    for player in ctx.visible_players(anakim, 2000) {
        let pkt = if line == DEAR_S1_GIVE_ME_MORE_STRENGTH {
            let name = ctx
                .world
                .objects
                .get_component::<data::model::Player>(&player)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            npc_say_param_typed(anakim, ANAKIM, NPC_WHISPER, line, &name)
        } else {
            npc_say_typed(anakim, ANAKIM, NPC_WHISPER, line)
        };
        send_to_player(ctx.world, player, pkt);
    }
}

/// One second of the fight, with what its two leaders have to say.
fn fight(ctx: &mut QuestCtx, world: i32) {
    blows(ctx, world, &ANAKIM_GROUP, &LILITH_GROUP);
    blows(ctx, world, &LILITH_GROUP, &ANAKIM_GROUP);
    let begun = ctx.instance_param(world, "fight") > 1;
    ctx.set_instance_param(world, "fight", 2);
    if let Some(lilith) = ctx.instance_npc(world, LILITH) {
        if !begun {
            ctx.npc_say_typed(
                lilith,
                NPC_SHOUT,
                THE_VICTORY_OVER_THIS_WAR_BELONGS_TO_SHILEN,
            );
        } else if ctx.roll(100) < 10 {
            let line = LILITH_SHOUT[ctx.roll(3) as usize];
            ctx.npc_say_typed(lilith, NPC_SHOUT, line);
        }
    }
    if let Some(anakim) = ctx.instance_npc(world, ANAKIM) {
        let lines = if !begun {
            Some((FOR_THE_ETERNITY_OF_EINHASAD, MY_POWERS_WEAKENING))
        } else {
            (ctx.roll(100) < 10).then(|| ANAKIM_SHOUT[ctx.roll(3) as usize])
        };
        if let Some((shout, whispered)) = lines {
            ctx.npc_say_typed(anakim, NPC_SHOUT, shout);
            whisper(ctx, anakim, whispered);
        }
    }
}

impl QuestScript for SsqDisciplesNecropolisPast {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "SSQDisciplesNecropolisPast"
    }
    fn html_dir(&self) -> &'static str {
        "instances/SSQDisciplesNecropolisPast"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PROMISE_OF_MAMMON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PROMISE_OF_MAMMON, SHUNAIMAN, LEON, DISCIPLES_GATEKEEPER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[SHUNAIMAN, LEON, DISCIPLES_GATEKEEPER]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[SEAL_DEVICE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[SEAL_DEVICE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &LILIM
    }
    fn aggro_enter_npcs(&self) -> &[i32] {
        &LILIM
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_set_undying(npc, true);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let cond = ctx.other_quest_cond(q00196::QUEST_NAME);
        if ctx.npc_id == PROMISE_OF_MAMMON {
            if cond == 3 || cond == 4 {
                ctx.enter_instance(TEMPLATE_ID);
                return None;
            }
            return Some(ctx.no_quest_html());
        }
        let world = ctx.player_instance();
        if cond < 3 || ctx.instance_template(world) != TEMPLATE_ID {
            return Some(ctx.no_quest_html());
        }
        match ctx.npc_id {
            LEON => {
                ctx.take_items(SACRED_SWORD_OF_EINHASAD, -1);
                ctx.finish_instance(world, 0);
                Some("32587-01.html".to_string())
            }
            DISCIPLES_GATEKEEPER => {
                if ctx.instance_param(world, "fight") == 0 {
                    ctx.set_instance_param(world, "fight", 1);
                    ctx.open_close_instance_door(world, DISCIPLES_NECROPOLIS_DOOR, true);
                    let player = ctx.player;
                    ctx.play_movie(player, SEALING_EMPEROR_1ST);
                    if let Some(anakim) = ctx.instance_npc(world, ANAKIM) {
                        ctx.add_timer("FIGHT", 1000, anakim, 0);
                    }
                }
                None
            }
            _ => Some(ctx.no_quest_html()),
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "FIGHT" {
            let (world, anakim) = (ctx.npc_instance(), ctx.npc);
            fight(ctx, world);
            ctx.add_timer("FIGHT", 1000, anakim, 0);
            return;
        }
        let player = ctx.player;
        if ctx.instance_template(ctx.player_instance()) != TEMPLATE_ID {
            return;
        }
        match event {
            "FINISH" if ctx.quest_items_count(SEAL_OF_BINDING) >= 4 => {
                crate::game_loop::combat::abort_attack(ctx.world, player);
                ctx.play_movie(player, SEALING_EMPEROR_2ND);
                ctx.add_timer("TELEPORT", 27_000, 0, player);
            }
            "TELEPORT" => ctx.teleport_to(ENTER.0, ENTER.1, ENTER.2),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.instance_template(ctx.npc_instance()) != TEMPLATE_ID {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.npc_script_value() == 0 && ctx.npc_hp_ratio() < 0.1 {
            ctx.set_npc_script_value(1);
            ctx.give_items(SEAL_OF_BINDING, 1);
            ctx.send_sm(sm_ids::THE_SEALING_DEVICE_GLITTERS_AND_MOVES_ACTIVATION_COMPLETE_NORMALLY);
            ctx.add_timer("FINISH", 1000, 0, player);
        }
        if ctx.roll(100) < 50 {
            ctx.npc_do_cast(npc, npc, SEAL_ISOLATION);
        }
    }

    fn on_aggro_range_enter(&self, ctx: &mut QuestCtx) {
        let line = match ctx.npc_id {
            LILIM_BUTCHER | LILIM_GUARD_KNIGHT => THIS_PLACE_ONCE_BELONGED_TO_LORD_SHILEN,
            LILIM_MAGUS | LILIM_GREAT_MAGUS => WHO_DARES_ENTER_THIS_PLACE,
            LILIM_KNIGHT_ERRANT | LILIM_KNIGHT => THOSE_WHO_ARE_AFRAID_SHOULD_GET_AWAY,
            LILIM_SLAYER => LEAVE_NOW,
            _ => return,
        };
        if ctx.npc_script_value() == 0 {
            ctx.set_npc_script_value(1);
            ctx.npc_say(line);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) == TEMPLATE_ID {
            let count = ctx.instance_param(world, "countKill") + 1;
            ctx.set_instance_param(world, "countKill", count);
            if let Some(&(_, door)) = DOORS.iter().find(|d| d.0 == count) {
                ctx.open_close_instance_door(world, door, true);
            }
        }
        let line = match ctx.npc_id {
            LILIM_MAGUS | LILIM_GREAT_MAGUS => SOME_DAY_YOU_WILL_ACCOMPLISH_THIS_MISSION,
            LILIM_KNIGHT_ERRANT | LILIM_KNIGHT | LILIM_GUARD_KNIGHT => {
                WHY_ARE_YOU_GETTING_IN_OUR_WAY
            }
            LILIM_SLAYER => FOR_SHILEN,
            _ => return,
        };
        ctx.npc_say(line);
    }
}
