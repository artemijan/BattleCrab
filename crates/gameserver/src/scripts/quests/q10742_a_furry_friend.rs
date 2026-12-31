//! A Furry Friend (10742) — port of
//! `dist/game/data/scripts/quests/Q10742_AFurryFriend/`: Leira's Ricky ran
//! off into one of three Kiku's Caves (picked at the start). The wrong cave
//! sends out a Kiku; the right one brings out Ricky, who follows the player
//! back to Leira inside two minutes, or wanders off when left more than 650
//! away.
//!
//! At the start a Ricky runs Leira's route (`ricky_quest`) and leaves at its
//! end.
//!
//! F89: Java's start button (`33952-03.htm`) answers at any step: pressed
//! again it re-rolls the cave and sends another Ricky down the route. The
//! port answers it only while the quest is new.

use crate::game_loop::quests::tables::{
    Cond::{Levels, Race},
    StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10742_AFurryFriend";

const LEIRA: i32 = 33952;
const RICKY: i32 = 19552;
const KIKU_S_CAVE: i32 = 33995;
const KIKU: i32 = 23453;
const RICKY_SPAWN: (i32, i32, i32, i32) = (-78119, 237_377, -3536, 0);

const MIN_LEVEL: i32 = 11;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const MIDDLE_CENTER: i32 = 5;
const FOLLOW_RICKY: i32 = 1_802_643;
const RICKY_IS_NOT_HERE: i32 = 1_802_617;
const TAKE_RICKY_TO_LEIRA_IN_UNDER_2_MINUTES: i32 = 574_207;
const REMAINING_TIME: i32 = 1_811_302;
const YOU_ARE_FAR_FROM_RICKY: i32 = 574_205;
const RICKY_HAS_FOUND_LEIRA: i32 = 1_802_644;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), ""),
    (Levels(MIN_LEVEL, MAX_LEVEL), "33952-00.htm"),
];

pub struct Q10742AFurryFriend;

impl Q10742AFurryFriend {
    /// `addSpawn(RICKY, …)` + `setSummoner` + `setTitle(player name)`.
    fn spawn_ricky(
        ctx: &mut QuestCtx,
        at: (i32, i32, i32, i32),
        random: bool,
        ms: u64,
    ) -> Option<i32> {
        let ricky = ctx.add_spawn(RICKY, at, random, ms, 0)?;
        let (player, name) = (ctx.player, ctx.player_name());
        ctx.set_npc_summoner(ricky, player);
        ctx.set_npc_title(ricky, name);
        ctx.npc_broadcast_info(ricky);
        Some(ricky)
    }

    fn distance_2d(ctx: &QuestCtx, a: i32, b: i32) -> Option<f64> {
        let (ax, ay, ..) = ctx.npc_location(a)?;
        let (bx, by, ..) = ctx.npc_location(b)?;
        Some((f64::from(ax - bx).powi(2) + f64::from(ay - by).powi(2)).sqrt())
    }
}

impl QuestScript for Q10742AFurryFriend {
    fn id(&self) -> i32 {
        10742
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10742_AFurryFriend"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEIRA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEIRA, KIKU_S_CAVE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KIKU_S_CAVE]
    }
    fn route_finished_npcs(&self) -> &[i32] {
        &[RICKY]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33952-02.htm" | "33952-05.html" => Some(event.to_string()),
            "33952-03.htm" if ctx.is_created() && self.start_condition_html(ctx).is_none() => {
                ctx.start_quest();
                let cave = ctx.roll(3);
                ctx.set_var("cave", cave.to_string());
                ctx.send_screen_message_npc_string(FOLLOW_RICKY, TOP_CENTER, 10000);
                Self::spawn_ricky(ctx, RICKY_SPAWN, false, 180_000);
                Some(event.to_string())
            }
            "spawn_ricky" if ctx.is_started() && ctx.is_cond(1) => {
                let (npc, player) = (ctx.npc, ctx.player);
                let cave_id = ctx.npc_param_int(npc, "caveId", 0);
                if ctx.get_int("cave") != cave_id {
                    // The wrong cave.
                    let at = ctx.npc_location(player)?;
                    if let Some(kiku) = ctx.add_spawn(KIKU, at, true, 120_000, 0) {
                        ctx.seed_npc_attack(kiku, player);
                    }
                    ctx.send_screen_message_npc_string(RICKY_IS_NOT_HERE, TOP_CENTER, 8000);
                    return Some("33995-02.html".to_string());
                }
                let already = ctx.visible_npcs(player, Some(500)).into_iter().any(|n| {
                    crate::game_loop::npc::npc_id_of(ctx.world, n) == Some(RICKY)
                        && ctx.npc_summoner(n) == player
                });
                if already {
                    return Some("33995-03.html".to_string());
                }
                ctx.send_screen_message_npc_string(
                    TAKE_RICKY_TO_LEIRA_IN_UNDER_2_MINUTES,
                    MIDDLE_CENTER,
                    5000,
                );
                ctx.send_ui_event(false, false, 120, 0, REMAINING_TIME);
                let at = ctx.npc_location(player)?;
                if let Some(ricky) = Self::spawn_ricky(ctx, at, true, 120_000) {
                    ctx.npc_set_running(ricky);
                    ctx.npc_follow_intention(ricky, player);
                    ctx.start_quest_timer_on("CHECK_RICKY_DISTANCE", 2500, ricky);
                }
                None
            }
            _ => None,
        }
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        let (ricky, player) = (ctx.npc, ctx.player);
        match name {
            "CHECK_RICKY_DISTANCE" => {
                if ricky == 0 || ctx.is_oid_dead(ricky) {
                    return;
                }
                // "Follow was breaking sometimes, making sure it doesn't
                // happen."
                ctx.npc_follow_intention(ricky, player);
                let Some(distance) = Self::distance_2d(ctx, player, ricky) else {
                    return;
                };
                if distance > 350.0 {
                    ctx.send_screen_message_npc_string(YOU_ARE_FAR_FROM_RICKY, TOP_CENTER, 5000);
                    if distance > 650.0 {
                        ctx.send_ui_event(false, false, 0, 0, REMAINING_TIME);
                        ctx.start_quest_timer_on("DESPAWN_RICKY", 1000, ricky);
                    } else {
                        ctx.start_quest_timer_on("CHECK_RICKY_DISTANCE", 2500, ricky);
                    }
                    return;
                }
                let leira_near = ctx
                    .visible_npcs(ricky, Some(300))
                    .into_iter()
                    .any(|n| crate::game_loop::npc::npc_id_of(ctx.world, n) == Some(LEIRA));
                if leira_near {
                    ctx.set_cond(2, true);
                    ctx.send_ui_event(false, false, 0, 0, REMAINING_TIME);
                    ctx.send_screen_message_npc_string(RICKY_HAS_FOUND_LEIRA, MIDDLE_CENTER, 10000);
                    ctx.start_quest_timer_on("DESPAWN_RICKY", 1000, ricky);
                } else {
                    ctx.start_quest_timer_on("CHECK_RICKY_DISTANCE", 2500, ricky);
                }
            }
            "DESPAWN_RICKY" if ricky != 0 && !ctx.is_oid_dead(ricky) => {
                ctx.delete_npc_of(ricky);
            }
            _ => {}
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.npc_id == LEIRA {
            if ctx.is_created() {
                html = "33952-01.htm".to_string();
            } else if ctx.is_completed() {
                html = ctx.already_completed_html();
            } else if ctx.is_cond(1) {
                html = "33952-06.html".to_string();
            } else if ctx.is_cond(2) {
                ctx.add_exp_and_sp(68007, 5);
                ctx.exit_quest(false, true);
                html = "33952-04.html".to_string();
            }
        }
        Some(html)
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let searching = ctx.has_qs() && ctx.is_cond(1);
        Some(
            if searching {
                "33995-01.html"
            } else {
                "33995.html"
            }
            .to_string(),
        )
    }

    fn on_route_finished(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.schedule_despawn(npc, 1000);
    }
}
