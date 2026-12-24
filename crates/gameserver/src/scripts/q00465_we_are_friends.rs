//! We Are Friends (465) — port of
//! `dist/game/data/scripts/quests/Q00465_WeAreFriends/`: a daily from 88. Two
//! Fairy Citizens freed from the cocoons give a Mark of Friendship each,
//! which are worth a Fairy's Leaf Flute against Kimerian. Nothing in Java
//! frees a citizen, so it cannot be finished. F217.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q00465_WeAreFriends";

const FAIRY_CITIZEN: i32 = 32921;
/// One freed from a cocoon, titled with the name of who did it.
const FREED_CITIZEN: i32 = 32923;
const MARK_OF_FRIENDSHIP: i32 = 17377;
const FAIRYS_LEAF_FLUTE: i32 = 17378;
const CERTIFICATE_OF_PROMISE: i32 = 30384;
const MIN_LEVEL: i32 = 88;

pub struct Q00465WeAreFriends;

/// A freed citizen, and the player's own.
fn is_own_citizen(ctx: &QuestCtx) -> bool {
    ctx.npc_id == FREED_CITIZEN && ctx.npc_title(ctx.npc) == ctx.player_name()
}

impl QuestScript for Q00465WeAreFriends {
    fn id(&self) -> i32 {
        465
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00465_WeAreFriends"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FAIRY_CITIZEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FAIRY_CITIZEN, FREED_CITIZEN]
    }
    fn quest_items(&self) -> &[i32] {
        &[MARK_OF_FRIENDSHIP]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "no_level.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32921-02.htm" => {}
            "32921-07.html" if ctx.is_cond(2) => {}
            "32921-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32923-02.html" if ctx.is_cond(1) && is_own_citizen(ctx) => {
                ctx.give_items(MARK_OF_FRIENDSHIP, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                if ctx.quest_items_count(MARK_OF_FRIENDSHIP) >= 2 {
                    ctx.set_cond(2, true);
                }
                ctx.delete_npc();
            }
            "32921-08.html" if ctx.is_cond(2) => {
                ctx.give_items(FAIRYS_LEAF_FLUTE, 1);
                ctx.give_items(CERTIFICATE_OF_PROMISE, (1 + ctx.roll(4)).into());
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == FAIRY_CITIZEN {
            if !ctx.is_now_available() {
                return Some("32921-04.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (FAIRY_CITIZEN, _) if ctx.is_created() => "32921-01.htm",
            (FAIRY_CITIZEN, 1) => "32921-05.html",
            (FAIRY_CITIZEN, 2) => "32921-06.html",
            (_, 1) if is_own_citizen(ctx) => "32923-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
