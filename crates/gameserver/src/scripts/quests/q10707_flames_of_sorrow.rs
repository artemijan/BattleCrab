//! Flames of Sorrow (10707) — port of
//! `dist/game/data/scripts/quests/Q10707_FlamesOfSorrow/`: after 10395, Leo
//! sends the player to the warning fires in the Outlaw Forest, each of which
//! calls up a vengeful spirit; five spirits' marks of gratitude go back to
//! Leo.
//!
//! F178: the fire's button deletes whichever NPC the player last talked to,
//! so sent by hand near Leo it deletes Leo. The port answers it only at a
//! warning fire. F176: Leo's start button checks nothing; the port checks
//! his offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10707_FlamesOfSorrow";

// NPCs
const LEO: i32 = 33863;
const WARNING_FIRE: i32 = 19545;
const VENGEFUL_SPIRIT: i32 = 27518;
const SPIRIT: i32 = 33959;
// Items
const MARK: i32 = 39508;

const MIN_LEVEL: i32 = 46;
const MAX_LEVEL: i32 = 51;
const WE_WILL_NOT_TURN_BACK: i32 = 1802667;
const THE_WAR_IS_NOT_YET_OVER: i32 = 1802666;
const THANK_YOU_DELIVER_THIS_MARK_OF_GRATITUDE_TO_LEO: i32 = 1802659;

pub struct Q10707FlamesOfSorrow;

impl QuestScript for Q10707FlamesOfSorrow {
    fn id(&self) -> i32 {
        10707
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10707_FlamesOfSorrow"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEO, WARNING_FIRE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[WARNING_FIRE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[VENGEFUL_SPIRIT]
    }
    fn quest_items(&self) -> &[i32] {
        &[MARK]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33863-07.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10395_not_a_traitor::QUEST_NAME))
            .then(|| "33863-07.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33863-02.htm" => Some(event.to_string()),
            "33863-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "33863-06.html" if ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(6049417, 378);
                }
                Some(event.to_string())
            }
            "spawnMonster" if ctx.is_cond(1) && ctx.npc_id == WARNING_FIRE => {
                let fire = ctx.npc;
                ctx.delete_npc_of(fire);
                let at = ctx.npc_location(ctx.player)?;
                if let Some(spirit) = ctx.add_spawn(VENGEFUL_SPIRIT, at, true, 60000, 0) {
                    ctx.npc_attack_player_desire(spirit, ctx.player);
                    let say = if ctx.roll(2) == 0 {
                        WE_WILL_NOT_TURN_BACK
                    } else {
                        THE_WAR_IS_NOT_YET_OVER
                    };
                    ctx.npc_say_of(spirit, say);
                }
                None
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id != LEO {
            None
        } else if ctx.is_created() {
            Some("33863-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 => Some("33863-04.html"),
                2 => Some("33863-05.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let ready = ctx.has_qs() && ctx.is_cond(1);
        Some(if ready { "19545.html" } else { "19545-no.html" }.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) || ctx.roll(100) >= 75 {
            return;
        }
        ctx.give_items(MARK, 1);
        ctx.play_sound(quest_sounds::ITEMGET);
        if let Some(at) = ctx.npc_location(ctx.npc)
            && let Some(spirit) = ctx.add_spawn(SPIRIT, at, false, 5000, 0)
        {
            ctx.npc_say_of(spirit, THANK_YOU_DELIVER_THIS_MARK_OF_GRATITUDE_TO_LEO);
        }
        if ctx.quest_items_count(MARK) == 5 {
            ctx.set_cond(2, true);
        }
    }
}
