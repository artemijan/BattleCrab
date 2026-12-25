//! The Man of Mystery (10791) — port of
//! `dist/game/data/scripts/quests/Q10791_TheManOfMystery/`: after 10790,
//! Dokara has the Marauder break five Suspicious Cocoons in the Swamp of
//! Screams. The fifth calls up a Needle Stakato Captain, and Kain van Halter
//! runs in to fight it. Hitting the captain calls five Needle Stakatos once.
//!
//! F176: the start button checks nothing; the port checks level, race, class
//! and 10790. F194: a cocoon broken after the captain fell set the quest back
//! a step and called up another captain, even after the quest was done; the
//! port calls the captain only while the captain step is open. "thank"
//! deleted whatever NPC the player was talking to; the port deletes only
//! Kain.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10790_a_mercenary_helper::marauder_start_condition_html;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10791_TheManOfMystery";

// NPCs
const DOKARA: i32 = 33847;
const KAIN_VAN_HALTER: i32 = 33993;
// Monsters
const SUSPICIOUS_COCOON: i32 = 27536;
const SUSPICIOUS_COCOON1: i32 = 27537;
const SUSPICIOUS_COCOON2: i32 = 27538;
const NEEDLE_STAKATO_CAPTAIN: i32 = 27542;
const NEEDLE_STAKATO: i32 = 27543;
/// The captain's `scriptValue`: its five stakatos came already.
const CALLED: &str = "Q10791_called";

pub struct Q10791TheManOfMystery;

impl Q10791TheManOfMystery {
    /// The captain rises at the cocoon and goes for the player; Kain lands
    /// near the player and fights it.
    fn call_captain(ctx: &mut QuestCtx) {
        let player = ctx.player;
        let (Some(at), Some((px, py, pz, _))) =
            (ctx.npc_location(ctx.npc), ctx.npc_location(player))
        else {
            return;
        };
        let Some(captain) = ctx.add_spawn(NEEDLE_STAKATO_CAPTAIN, at, true, 600_000, 0) else {
            return;
        };
        let kain_at = (px + ctx.roll(201) - 100, py + ctx.roll(201) - 100, pz, 0);
        if let Some(kain) = ctx.add_spawn(KAIN_VAN_HALTER, kain_at, true, 300_000, 0) {
            // `kain.setRunning()`.
            ctx.npc_set_running(kain);
            ctx.npc_set_invul(kain, true);
            // `kain.reduceCurrentHp(1, monster, null)`: the captain's point of
            // damage (blocked by the invul) leaves its hate on Kain, who goes
            // for it on his next think.
            ctx.npc_reduce_current_hp(kain, 1.0, captain);
        }
        ctx.npc_attack_player_desire(captain, player);
    }
}

impl QuestScript for Q10791TheManOfMystery {
    fn id(&self) -> i32 {
        10791
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10791_TheManOfMystery"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DOKARA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DOKARA, KAIN_VAN_HALTER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[KAIN_VAN_HALTER]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            SUSPICIOUS_COCOON,
            SUSPICIOUS_COCOON1,
            SUSPICIOUS_COCOON2,
            NEEDLE_STAKATO_CAPTAIN,
        ]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[NEEDLE_STAKATO_CAPTAIN]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        marauder_start_condition_html(ctx).or_else(|| {
            (!ctx.other_quest_completed(
                crate::scripts::quests::q10790_a_mercenary_helper::QUEST_NAME,
            ))
            .then(|| "restriction.html".to_string())
        })
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33847-02.htm" | "33847-03.htm" => {}
            "33847-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "thank" if ctx.npc_id == KAIN_VAN_HALTER => {
                ctx.delete_npc();
                return Some("33993-01.html".to_string());
            }
            "33847-07.html" if ctx.is_started() && ctx.is_cond(3) => {
                ctx.add_exp_and_sp(46334481, 4072);
                ctx.give_story_quest_reward();
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33847-01.htm".to_string()
        } else if ctx.is_started() {
            match ctx.cond() {
                1 | 2 => "33847-05.html".to_string(),
                3 => "33847-06.html".to_string(),
                _ => ctx.no_quest_html(),
            }
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33993.html".to_string())
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.npc_var_int(CALLED) != 0 {
            return;
        }
        ctx.set_npc_var_int(CALLED, 1);
        let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let attacker = ctx.player;
        for _ in 0..5 {
            let at = (x + ctx.roll(41) - 20, y + ctx.roll(41) - 20, z, heading);
            if let Some(stakato) = ctx.add_spawn(NEEDLE_STAKATO, at, true, 120_000, 0) {
                ctx.npc_attack_player_desire(stakato, attacker);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        Self::count_kill(ctx);
        // Java sends the two counts from `onKill` alone (it has no
        // `getNpcLogList`), so they show only after a kill, not at the start
        // or after a relog.
        let log = [
            (
                SUSPICIOUS_COCOON,
                false,
                ctx.get_int(&SUSPICIOUS_COCOON.to_string()),
            ),
            (
                NEEDLE_STAKATO_CAPTAIN,
                false,
                ctx.get_int(&NEEDLE_STAKATO_CAPTAIN.to_string()),
            ),
        ];
        ctx.send_npc_log(&log);
    }
}

impl Q10791TheManOfMystery {
    fn count_kill(ctx: &mut QuestCtx) {
        let cocoons = SUSPICIOUS_COCOON.to_string();
        let captains = NEEDLE_STAKATO_CAPTAIN.to_string();
        if ctx.npc_id == NEEDLE_STAKATO_CAPTAIN {
            if !ctx.is_cond(2) {
                return;
            }
            if ctx.get_int(&captains) < 1 {
                ctx.set_var(&captains, "1".to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            ctx.set_cond(1, false);
            ctx.set_cond(3, true);
            return;
        }
        let mut kills = ctx.get_int(&cocoons);
        if kills < 5 {
            kills += 1;
            ctx.set_var(&cocoons, kills.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if kills >= 5 && ctx.cond() < 3 {
            Self::call_captain(ctx);
            ctx.set_cond(2, false);
        }
    }
}
