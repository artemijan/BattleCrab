//! Nightmare Kamaloka (instance template 258) — port of
//! `dist/game/data/scripts/instances/NightmareKamaloka/`: Mino, Sola, Ariarc
//! and Sirra, each behind the last one's door, and the Dark Rider at the end.
//!
//! F247: only the party's leader could press the button, so a member who had
//! left could not come back by themselves. Java has the Dark Rider's breath
//! (16574) commented out, and so it stays out here.

use crate::game_loop::helpers::{is_gm, player_name_or_empty, send_message, send_sm_to_player};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use network::server_packets::{SmParam, sm_ids};

pub const TEMPLATE_ID: i32 = 258;

const KURTIZ: i32 = 30870;
const INVISIBLE_NPC: i32 = 18919;

/// Each guardian, and the door their death opens; the Dark Rider ends it.
const GUARDIANS: [(i32, Option<i32>); 5] = [
    (26093, Some(18170002)), // Mino
    (26094, Some(18170004)), // Sola
    (26096, Some(18170006)), // Ariarc
    (26099, Some(18170008)), // Sirra
    (26102, None),           // Dark Rider
];

pub struct NightmareKamaloka;

/// What the template's own conditions do not ask of a party. Whoever has the
/// instance already comes back as they please. `too_far` follows a member's
/// name when they stand off; `not_yet` names one whose time has not come.
pub(in crate::scripts) fn may_enter(
    ctx: &mut QuestCtx,
    template_id: i32,
    too_far: &str,
    not_yet: i16,
) -> bool {
    let inside = ctx
        .world
        .instances
        .allowed_instance_of(ctx.player)
        .is_some_and(|id| ctx.instance_template(id) == template_id);
    if inside {
        return true;
    }
    if !ctx.is_in_party() {
        let gm = is_gm(ctx.world, ctx.player);
        if !gm {
            ctx.send_sm(sm_ids::YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER);
        }
        return gm;
    }
    if !ctx.leads_party() {
        ctx.send_sm(sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER);
        return false;
    }
    if ctx.is_in_command_channel() {
        ctx.send_sm(sm_ids::YOU_CANNOT_ENTER_BECAUSE_YOU_DO_NOT_MEET_THE_REQUIREMENTS);
        return false;
    }
    let (npc, members) = (ctx.npc, ctx.party_members());
    for &member in &members {
        let name = player_name_or_empty(ctx.world, member);
        if !crate::game_loop::space::distance::within_3d(ctx.world, npc, member, 1000.0) {
            let text = format!("Player {name} {too_far}");
            send_message(ctx.world, ctx.client_id, &text);
            return false;
        }
        let now = ctx.world.now_millis();
        if instances::instance_time(ctx.world, member, template_id).is_some_and(|t| now < t) {
            // `broadcastToPartyMembers(member, msg)`: the others are told.
            for &to in members.iter().filter(|&&to| to != member) {
                let name = SmParam::Text(name.clone());
                send_sm_to_player(ctx.world, to, not_yet, &[name]);
            }
            return false;
        }
    }
    true
}

impl QuestScript for NightmareKamaloka {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "NightmareKamaloka"
    }
    fn html_dir(&self) -> &'static str {
        "instances/NightmareKamaloka"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KURTIZ]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KURTIZ]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[26093, 26094, 26096, 26099, 26102]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "enterInstance" || ctx.npc_id != KURTIZ {
            return None;
        }
        if may_enter(
            ctx,
            TEMPLATE_ID,
            "must come closer.",
            sm_ids::C1_MAY_NOT_RE_ENTER_YET,
        ) {
            ctx.enter_instance(TEMPLATE_ID);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if ctx.instance_param(instance_id, "armed") == 0
            && let Some(npc) = ctx.instance_npc(instance_id, INVISIBLE_NPC)
        {
            ctx.set_instance_param(instance_id, "armed", 1);
            ctx.add_timer("SPAWN_BOSSES", 10_000, npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "SPAWN_BOSSES" {
            let world = ctx.npc_instance();
            ctx.spawn_instance_group(world, "BOSSES");
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        match GUARDIANS.iter().find(|g| g.0 == ctx.npc_id) {
            Some(&(_, Some(door))) => ctx.open_close_instance_door(world, door, true),
            _ => {
                let minutes = ctx.world.cfg.general.instance_finish_time_min;
                ctx.finish_instance(world, minutes);
            }
        }
    }
}
