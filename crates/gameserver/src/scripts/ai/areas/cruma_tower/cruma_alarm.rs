//! The Giant's alarm in Cruma Tower — port of
//! `dist/game/data/scripts/ai/areas/CrumaTower/Alarm/Alarm.java`, the device
//! quests 184 and 185 set off. It counts down two minutes; the player who
//! set it off can enter its passcode (three right answers) for the
//! metallograph (memo 4), or it crushes the recorder and leaves broken
//! pieces (memo 5).
//!
//! F175 (with [`nikola_contract`](crate::scripts::quests::nikola_contract)): Java checks the
//! owner only on the first passcode page, so another player on the same step
//! could answer an alarm that was not theirs; and when the recorder is
//! crushed it moves 184 to memo 5 whenever the player has *any* 184 state
//! (a finished 184 left 185 stuck at memo 3). The port answers only the
//! owner and moves the quest that is at memo 3.

use crate::game_loop::quests::{DamageReturn, QuestCtx, QuestScript};
use crate::scripts::quests::nikola_contract::{ALARM_OF_GIANT, SPAWNED};
use crate::scripts::{
    quests::q00184_art_of_persuasion as q184, quests::q00185_nikolas_cooperation as q185,
};

const THE_ALARM_WILL_SELF_DESTRUCT_IN_2_MINUTES: i32 = 18451;
const SELF_DESTRUCT_IN_60: i32 = 18452;
const SELF_DESTRUCT_IN_30: i32 = 18453;
const SELF_DESTRUCT_IN_10: i32 = 18454;
const RECORDER_CRUSHED: i32 = 18455;

pub struct CrumaAlarm;

/// The quest `player` has at memo 3, with its page prefix.
fn at_the_alarm(ctx: &mut QuestCtx, player: i32) -> Option<(&'static str, &'static str)> {
    [(q184::QUEST_NAME, "184"), (q185::QUEST_NAME, "185")]
        .into_iter()
        .find(|(name, _)| {
            ctx.with_player_quest(player, name, |c| {
                c.has_qs() && c.is_started() && c.memo_state() == 3
            })
            .unwrap_or(false)
        })
}

impl QuestScript for CrumaAlarm {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Alarm"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/CrumaTower/Alarm"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ALARM_OF_GIANT]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ALARM_OF_GIANT]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ALARM_OF_GIANT]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[ALARM_OF_GIANT]
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.cancel_timer("SELF_DESTRUCT_IN_60", npc, 0);
        ctx.add_timer("SELF_DESTRUCT_IN_60", 60000, npc, 0);
        ctx.npc_say_of(npc, THE_ALARM_WILL_SELF_DESTRUCT_IN_2_MINUTES);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if at_the_alarm(ctx, ctx.player).is_none() {
            return Some(ctx.no_quest_html());
        }
        let mine = ctx.npc_script_value_of(ctx.npc) == ctx.player;
        Some(
            if mine {
                "32367-01.html"
            } else {
                "32367-02.html"
            }
            .to_string(),
        )
    }

    /// Java's `Alarm` has no `onTalk`; everything starts at the first talk.
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let alarm = ctx.npc;
        if matches!(
            event,
            "32367-184_04.html" | "32367-184_06.html" | "32367-184_08.html"
        ) {
            return Some(event.to_string());
        }
        if ctx.npc_script_value_of(alarm) != ctx.player {
            return None;
        }
        let (quest, prefix) = at_the_alarm(ctx, ctx.player)?;
        let player = ctx.player;
        let page = |n: &str| Some(format!("32367-{prefix}_{n}.html"));
        match event {
            "2" => page("02"),
            "3" => {
                ctx.with_player_quest(player, quest, |c| c.set_memo_state_ex(1, 1));
                page("04")
            }
            "4" | "5" => {
                ctx.with_player_quest(player, quest, |c| {
                    let n = c.memo_state_ex(1);
                    c.set_memo_state_ex(1, n + 1);
                });
                page(if event == "4" { "06" } else { "08" })
            }
            "6" => {
                let right = ctx
                    .with_player_quest(player, quest, |c| c.memo_state_ex(1))
                    .unwrap_or(0);
                if right >= 3 {
                    let device = ctx.npc_summoner(alarm);
                    if device != 0 {
                        ctx.set_npc_var_int_of(device, SPAWNED, 0);
                    }
                    ctx.with_player_quest(player, quest, |c| c.set_memo_state(4));
                    ctx.delete_npc_of(alarm);
                    page("09")
                } else {
                    ctx.with_player_quest(player, quest, |c| c.set_memo_state_ex(1, 0));
                    page("10")
                }
            }
            _ => None,
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let alarm = ctx.npc;
        if alarm == 0 || crate::game_loop::npc::npc_id_of(ctx.world, alarm) != Some(ALARM_OF_GIANT)
        {
            return;
        }
        match event {
            "SELF_DESTRUCT_IN_60" => {
                ctx.add_timer("SELF_DESTRUCT_IN_30", 30000, alarm, 0);
                ctx.npc_say_of(alarm, SELF_DESTRUCT_IN_60);
            }
            "SELF_DESTRUCT_IN_30" => {
                ctx.add_timer("SELF_DESTRUCT_IN_10", 20000, alarm, 0);
                ctx.npc_say_of(alarm, SELF_DESTRUCT_IN_30);
            }
            "SELF_DESTRUCT_IN_10" => {
                ctx.add_timer("RECORDER_CRUSHED", 10000, alarm, 0);
                ctx.npc_say_of(alarm, SELF_DESTRUCT_IN_10);
            }
            "RECORDER_CRUSHED" => {
                let device = ctx.npc_summoner(alarm);
                if device != 0 && ctx.npc_var_int_of(device, SPAWNED) != 0 {
                    ctx.set_npc_var_int_of(device, SPAWNED, 0);
                    let owner = ctx.npc_script_value_of(alarm);
                    if owner != 0 {
                        ctx.npc_say_of(alarm, RECORDER_CRUSHED);
                        if let Some((quest, _)) = at_the_alarm(ctx, owner) {
                            ctx.with_player_quest(owner, quest, |c| c.set_memo_state(5));
                        }
                    }
                }
                ctx.delete_npc_of(alarm);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// CrumaTower (`ai/areas/CrumaTower/CrumaTower.java`)
// ---------------------------------------------------------------------------

/// Carsus, at the tower's entrance.
const CARSUS: i32 = 30483;
/// The teleport devices of the lower floors.
const TELEPORT_DEVICE: i32 = 33157;
/// "You can go to Underground Lv. 3 using the elevator in the back."
const YOU_CAN_GO_TO_UNDERGROUND_LV_3: i32 = 1802656;
const MESSAGE: &str = "MESSAGE";
const MESSAGE_MS: u64 = 15_000;

/// Carsus points at the elevator every 15 s; a struck teleport device sends
/// its attacker to the spot its `teleport` parameter names.
pub struct CrumaTower;

impl QuestScript for CrumaTower {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CrumaTower"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/CrumaTower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[CARSUS]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[TELEPORT_DEVICE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_timer(MESSAGE, MESSAGE_MS, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if event != MESSAGE || npc == 0 || ctx.npc_location(npc).is_none() {
            return;
        }
        ctx.npc_say_of(npc, YOU_CAN_GO_TO_UNDERGROUND_LV_3);
        ctx.add_timer(MESSAGE, MESSAGE_MS, npc, ctx.player);
    }

    /// `onCreatureDamageReceived`: the device's `teleport` parameter is
    /// `x;y;z`. None of this dist's devices carries one, so Java's lookup
    /// throws, is caught and logged, and nobody moves; the same here.
    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<DamageReturn> {
        let spot: Option<Vec<i32>> = ctx.npc_param(ctx.npc, "teleport").and_then(|v| {
            v.split(';')
                .map(|n| n.trim().parse().ok())
                .collect::<Option<Vec<i32>>>()
        });
        match spot.as_deref() {
            Some(&[x, y, z, ..]) => {
                if ctx
                    .world
                    .objects
                    .has_component::<data::model::Player>(&attacker)
                {
                    crate::game_loop::combat::death::teleport_player(ctx.world, attacker, x, y, z);
                } else {
                    crate::game_loop::npc::relocate_npc(ctx.world, attacker, x, y, z, 0);
                }
            }
            _ => tracing::warn!("Invalid location for Cruma Tower teleport device."),
        }
        None
    }
}
