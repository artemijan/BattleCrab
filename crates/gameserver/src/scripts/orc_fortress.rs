//! `ai/others/OrcFortress`: the fortress's scripts. `GregSentry` drops the
//! Combat Flag ([`crate::game_loop::siege::combat_flag`]); `GateKeeper` and
//! `LogisticOfficer` turn away anyone not of the owning clan; `RunnersOrcs`
//! sends the orcs at the Flag of Aden and at players.
//!
//! Java quirks kept:
//! - A member of the owning clan talking to the gatekeeper or the supply
//!   officer gets no window at all: the scripts return `super.onFirstTalk`,
//!   which is null, and a first-talk script stands in for the NPC's own
//!   chat. The scripts' `34146.html` and `34148.html` are never shown.
//! - An orc seeing any player turns on every player within 800, the last
//!   one taken as its target.
//!
//! Not kept: the orcs' commanded attack is the port's
//! [`seed_attack`](crate::game_loop::npc::ai::seed_attack), which sets the
//! hate to 1,000,000 where Java adds 999,999; dead creatures are not
//! counted among the visible.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::siege::{combat_flag, orc_fortress};
use crate::model::Player;
use crate::model::npc::Npc;

const GATEKEEPER: i32 = 34146;
const LOGISTIC_OFFICER: i32 = 34148;
/// `RunnersOrcs.ORC_GUARDS`: the ones sent at the flag as they spawn.
const ORC_GUARDS: [i32; 7] = [22175, 22176, 22177, 22178, 22179, 22180, 22181];
/// `RunnersOrcs.ORC_GUARDS_ALL`: the ones that turn on players they see.
const ORC_GUARDS_ALL: [i32; 18] = [
    22164, 22165, 22166, 22167, 22168, 22169, 22170, 22171, 22172, 22173, 22174, 22175, 22176,
    22177, 22178, 22179, 22180, 22181,
];
/// `RunnersOrcs.ORC_FORTRESS_FLAG`, the Flag of Aden.
const ORC_FORTRESS_FLAG: i32 = 18397;
const PLAYER_RANGE: f64 = 800.0;

pub struct GregSentry;

impl QuestScript for GregSentry {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GregSentry"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OrcFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[combat_flag::GREG_SENTRY]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        combat_flag::on_greg_sentry_killed(ctx.world, ctx.npc, ctx.player);
    }
}

/// `GateKeeper` and `LogisticOfficer`: the same first talk.
fn owner_only_first_talk(ctx: &mut QuestCtx) -> Option<String> {
    let owner = orc_fortress::owner_clan_id(ctx.world);
    let clan_id = ctx
        .world
        .objects
        .get_component::<Player>(&ctx.player)
        .map_or(0, |p| p.clan_id);
    if owner == 0 || clan_id == 0 || clan_id != owner {
        return Some("noclan.html".into());
    }
    None
}

pub struct GateKeeper;

impl QuestScript for GateKeeper {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GateKeeper"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OrcFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[GATEKEEPER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        owner_only_first_talk(ctx)
    }
}

pub struct LogisticOfficer;

impl QuestScript for LogisticOfficer {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "LogisticOfficer"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OrcFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[LOGISTIC_OFFICER]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        owner_only_first_talk(ctx)
    }
}

pub struct RunnersOrcs;

impl QuestScript for RunnersOrcs {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RunnersOrcs"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OrcFortress"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &ORC_GUARDS
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &ORC_GUARDS_ALL
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// Every Flag of Aden in sight becomes the new orc's target.
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let flags: Vec<i32> = ctx
            .visible_creatures(npc)
            .into_iter()
            .filter(|oid| {
                ctx.world
                    .objects
                    .get_component::<Npc>(oid)
                    .is_some_and(|n| n.npc_id == ORC_FORTRESS_FLAG)
            })
            .collect();
        for flag in flags {
            ctx.npc_set_running(npc);
            ctx.npc_add_damage_hate(npc, flag, 0.0, 999_999.0);
            ctx.seed_npc_attack(npc, flag);
        }
    }

    /// Seeing a player, the orc turns on every player within 800.
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if !ctx.world.objects.has_component::<Player>(&creature) {
            return;
        }
        let npc = ctx.npc;
        let players: Vec<i32> = ctx
            .visible_creatures(npc)
            .into_iter()
            .filter(|oid| {
                ctx.world.objects.has_component::<Player>(oid)
                    && crate::geo::distance::within_3d(ctx.world, npc, *oid, PLAYER_RANGE)
            })
            .collect();
        for player in players {
            ctx.npc_set_running(npc);
            ctx.npc_add_damage_hate(npc, player, 0.0, 999_999.0);
            ctx.seed_npc_attack(npc, player);
        }
    }
}
