//! Baylor's prison (instance 166) — port of
//! `dist/game/data/scripts/ai/bosses/Baylor/BaylorWarzone.java`: a party of
//! seven between 97 and 99, the demon's entrance in nineteen shots, and then
//! two Baylors at once.
//!
//! F236. Only the party's leader could ask to be let back in, and whoever came
//! back stood behind the door that had shut. The guards all saluted at one
//! time: their delays were asked for in the wrong order. The entrance lost its
//! last shots, for the eye they are seen from was removed before them.

use crate::game_loop::party::command_channel::{cc_id_of_party, party_id_of};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use commons::number::ToNumber;
use network::server_packets::{self, sm_ids};

const TEMPLATE: i32 = 166;
const ENTRANCE_PORTAL: i32 = 33523;
pub(crate) const BAYLOR: i32 = 29213;
const PRISON_GUARD: i32 = 29104;
/// The eyes of the entrance; the first one plays it and ends it.
const EYE: i32 = 29106;
const EYE_2: i32 = 29108;
const EYE_3: i32 = 29109;

const EYES_FORCE: (i32, i32) = (5401, 1);
const BAYLORS_GESTURE: (i32, i32) = (5402, 1);
const BATTLE_PORT: (i32, i32, i32) = (153_567, 143_319, -12_736);

const PORT: &str = "BATTLE_PORT";
/// With the shot's number behind it.
const SCENE: &str = "START_SCENE_";
/// With the group's number behind it.
const GUARDS: &str = "SPAWN_GUARD_";
const SALUTE: &str = "SOCIAL_ACTION";
const BAYLOR_CASTS: &str = "BAYLOR_SOCIAL_SKILL";
const EYE_CASTS: &str = "INVIS_NPC_SOCIAL_SKILL";

/// A shot from the NPC the timer is on: force, the two angles, time, duration,
/// turn, rise, wide, relative angle, unknown.
type Shot = [i32; 10];

/// The shot of a scene, and the next one with the milliseconds until then.
fn shot(scene: i32) -> Option<(Shot, Option<(i32, u64)>)> {
    Some(match scene {
        1 => ([2300, 0, 90, 2000, 2500, 0, 180, 1, 0, 1], Some((2, 2000))),
        2 => ([10, 180, 0, 17000, 30000, 0, 20, 1, 0, 0], Some((3, 17000))),
        3 => ([15, 15, 0, 6000, 9000, 0, 10, 1, 0, 0], Some((4, 6000))),
        4 => ([5, 200, 0, 6000, 9000, 0, 10, 1, 0, 0], Some((5, 6000))),
        5 => ([5, 70, 0, 4000, 9000, 0, 10, 1, 0, 0], Some((6, 4000))),
        6 => ([200, 60, 0, 1000, 4000, 0, 6, 1, 0, 0], Some((7, 1000))),
        7 => ([500, 260, 0, 8000, 9000, 0, 10, 1, 0, 0], Some((8, 8000))),
        8 => ([850, 260, 70, 2000, 5000, 0, 0, 1, 0, 0], Some((9, 2000))),
        9 => ([0, 260, 70, 1800, 2000, 0, 0, 1, 0, 0], Some((10, 1800))),
        10 => ([200, 20, 0, 100, 5000, 160, 15, 1, 0, 0], Some((11, 2000))),
        11 => ([100, 20, 0, 4000, 7000, 160, 10, 1, 0, 0], Some((14, 6500))),
        // From here on it is the third eye's.
        14 => ([45, 237, 0, 0, 5000, 0, 27, 1, 0, 1], Some((15, 1500))),
        15 => (
            [500, 212, 0, 1500, 3000, 357, 15, 1, 0, 1],
            Some((16, 1500)),
        ),
        16 => (
            [500, 212, 0, 1000, 3000, 357, 40, 1, 0, 0],
            Some((17, 1000)),
        ),
        17 => (
            [900, 212, 0, 1000, 3000, 357, 10, 1, 0, 0],
            Some((18, 2000)),
        ),
        18 => (
            [500, 212, 0, 3000, 15000, 357, 20, 1, 0, 0],
            Some((19, 7000)),
        ),
        19 => ([700, 212, 30, 1000, 2500, 357, 0, 1, 0, 0], None),
        _ => return None,
    })
}

fn play(ctx: &mut QuestCtx, world: i32, scene: i32) {
    let mut eye = ctx.npc;
    match scene {
        1 => ctx.instance_play_music(world, "BS06_A"),
        7 => {
            for (group, delay) in [(1, 100), (2, 2100), (3, 4100), (4, 6100)] {
                ctx.add_timer(&format!("{GUARDS}{group}"), delay, eye, 0);
            }
        }
        9 => ctx.add_timer(&format!("{SCENE}12"), 1000, eye, 0),
        12 => {
            for (after, baylor) in ctx
                .spawn_instance_group(world, "BAYLOR")
                .into_iter()
                .enumerate()
            {
                ctx.npc_disable_core_ai(baylor);
                ctx.npc_stay_put(baylor);
                ctx.npc_no_random_animation(baylor);
                ctx.set_npc_var_int_of(baylor, "is_after_you", after.to_i32());
            }
            ctx.add_timer(&format!("{SCENE}13"), 300, eye, 0);
        }
        13 => {
            for baylor in ctx.instance_alive_npcs(world, BAYLOR) {
                let first = ctx.npc_var_int_of(baylor, "is_after_you") == 0;
                let delay = if first { 14_000 } else { 16_000 };
                ctx.add_timer(BAYLOR_CASTS, delay, baylor, 0);
                ctx.npc_social_action(baylor, 1);
            }
        }
        14 => {
            // The salute does not wait on the third eye; only its shot does.
            for guard in ctx.instance_alive_npcs(world, PRISON_GUARD) {
                match ctx.roll(100) {
                    0..20 => ctx.npc_social_action(guard, 2),
                    20..40 => ctx.add_timer(SALUTE, 250, guard, 0),
                    40..60 => ctx.add_timer(SALUTE, 500, guard, 0),
                    60..80 => ctx.add_timer(SALUTE, 700, guard, 0),
                    _ => ctx.add_timer(SALUTE, 800, guard, 0),
                }
            }
            let Some(third) = ctx.instance_alive_npcs(world, EYE_3).into_iter().next() else {
                return;
            };
            eye = third;
        }
        _ => {}
    }
    let Some(([force, a1, a2, time, lasts, turn, rise, wide, angle, unk], next)) = shot(scene)
    else {
        return;
    };
    let camera = server_packets::special_camera(
        eye, force, a1, a2, time, 3000, lasts, turn, rise, wide, angle, unk,
    );
    instances::broadcast_to_instance(ctx.world, world, &camera);
    if let Some((scene, delay)) = next {
        ctx.add_timer(&format!("{SCENE}{scene}"), delay, eye, 0);
    } else if ctx.instance_alive_npcs(world, EYE).is_empty() {
        // The last shot is seen from the third eye, which the force spared
        // for it; the fight is already on, so it goes now.
        ctx.delete_npc_of(eye);
    }
}

/// The script's own checks on the leader's party, before the template's:
/// everyone within 1000 of the portal, and no one still barred from coming
/// back (told to the rest of the party). `false` when the party is refused.
fn party_ready(ctx: &mut QuestCtx, party: &[i32]) -> bool {
    for &member in party {
        let name = crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
        if !crate::game_loop::space::distance::within_3d(ctx.world, member, ctx.npc, 1000.0) {
            crate::game_loop::helpers::send_text(
                ctx.world,
                ctx.player,
                &format!("Player {name} must come closer."),
            );
            return false;
        }
        if instances::instance_time(ctx.world, member, TEMPLATE).is_some() {
            // `party.broadcastToPartyMembers(member, msg)`: all but him.
            for &other in party.iter().filter(|&&m| m != member) {
                crate::game_loop::helpers::send_sm_to_player(
                    ctx.world,
                    other,
                    sm_ids::C1_MAY_NOT_RE_ENTER_YET,
                    &[server_packets::SmParam::Text(name.clone())],
                );
            }
            return false;
        }
    }
    true
}

fn enter(ctx: &mut QuestCtx) {
    let inside = ctx.world.instances.allowed_instance_of(ctx.player);
    let gm = crate::game_loop::helpers::is_gm(ctx.world, ctx.player);
    let party = ctx.party_members();
    if inside.is_none() {
        let refusal = if party.is_empty() && !gm {
            sm_ids::YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER
        } else if !party.is_empty() && party[0] != ctx.player {
            sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER
        } else if party_id_of(ctx.world, ctx.player)
            .and_then(|party| cc_id_of_party(ctx.world, party))
            .is_some()
        {
            sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_DO_NOT_MEET_THE_REQUIREMENTS
        } else {
            0
        };
        if refusal != 0 {
            crate::game_loop::helpers::send_sm_bare_to_player(ctx.world, ctx.player, refusal);
            return;
        }
        if !party.is_empty() && !party_ready(ctx, &party) {
            return;
        }
    }
    ctx.enter_instance(TEMPLATE);
}

pub struct BaylorWarzone;

impl QuestScript for BaylorWarzone {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "BaylorWarzone"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Baylor"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[ENTRANCE_PORTAL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ENTRANCE_PORTAL]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[EYE]
    }
    fn spell_finished_npcs(&self) -> &[i32] {
        &[EYE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BAYLOR]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" && ctx.npc_id == ENTRANCE_PORTAL {
            enter(ctx);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, _world: i32, _first_enter: bool) {
        ctx.add_timer(PORT, 3000, 0, ctx.player);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let npc = ctx.npc;
        let is_player = ctx
            .world
            .objects
            .has_component::<data::model::Player>(&creature);
        if ctx.instance_template(ctx.npc_instance()) == TEMPLATE
            && is_player
            && ctx.npc_script_value() == 0
        {
            ctx.set_npc_script_value(1);
            ctx.add_timer(&format!("{SCENE}1"), 5000, npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player) = (ctx.npc, ctx.player);
        if event == PORT {
            let world = crate::game_loop::helpers::instance_of(ctx.world, player);
            if ctx.instance_template(world) == TEMPLATE {
                let (x, y, z) = BATTLE_PORT;
                ctx.teleport_to(x, y, z);
                for door in 24_220_008..=24_220_019 {
                    ctx.open_close_instance_door(world, door, false);
                }
            }
            return;
        }
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE || ctx.is_oid_dead(npc) {
            return;
        }
        if let Some(scene) = event.strip_prefix(SCENE).and_then(|s| s.parse().ok()) {
            play(ctx, world, scene);
        } else if let Some(group) = event.strip_prefix(GUARDS) {
            ctx.spawn_instance_group(world, &format!("PRISON_GUARD_GROUP_{group}"));
        } else if event == SALUTE {
            ctx.npc_social_action(npc, 2);
        } else if event == BAYLOR_CASTS {
            ctx.npc_do_cast(npc, npc, BAYLORS_GESTURE);
            ctx.npc_enable_core_ai(npc);
            for eye in ctx.instance_alive_npcs(world, EYE) {
                ctx.add_timer(EYE_CASTS, 1300, eye, 0);
            }
        } else if event == EYE_CASTS {
            ctx.npc_do_cast(npc, npc, EYES_FORCE);
        }
    }

    /// The eye's force throws the party back, and the fight is on.
    fn on_spell_finished(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        for guard in ctx.instance_alive_npcs(world, PRISON_GUARD) {
            ctx.npc_do_die(guard, 0);
        }
        for npc_id in [EYE_2, EYE_3, EYE] {
            for eye in ctx.instance_alive_npcs(world, npc_id) {
                // Java deletes the third eye here too, and with it the last
                // shot of the entrance still to come (`START_SCENE_19`); it
                // stays until that shot is seen.
                if npc_id == EYE_3 && ctx.has_timer(&format!("{SCENE}19"), eye, 0) {
                    continue;
                }
                ctx.delete_npc_of(eye);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE {
            return;
        }
        if ctx.instance_alive_npcs(world, BAYLOR).is_empty() {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
        } else {
            ctx.instance_set_reenter_time(world);
        }
    }
}
