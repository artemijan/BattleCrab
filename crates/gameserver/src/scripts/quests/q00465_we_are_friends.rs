//! Nothing frees a citizen, so the quest cannot be finished.

use crate::game_loop::quests::tables::{
    Cond::MinLevel,
    StartRule, TalkPage,
    When::{At, Created, DoneToday, MeetsAt},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q00465_WeAreFriends";

const FAIRY_CITIZEN: i32 = 32921;
const FREED_CITIZEN: i32 = 32923;
const MARK_OF_FRIENDSHIP: i32 = 17377;
const FAIRYS_LEAF_FLUTE: i32 = 17378;
const CERTIFICATE_OF_PROMISE: i32 = 30384;
const MIN_LEVEL: i32 = 88;

const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "no_level.htm")];

const TALK: &[TalkPage] = &[
    (FAIRY_CITIZEN, DoneToday, "32921-04.html"),
    (FAIRY_CITIZEN, Created, "32921-01.htm"),
    (FAIRY_CITIZEN, At(1), "32921-05.html"),
    (FAIRY_CITIZEN, At(2), "32921-06.html"),
    (FREED_CITIZEN, MeetsAt(1, is_own_citizen), "32923-01.html"),
];

pub struct Q00465WeAreFriends;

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32921-02.htm" => {}
            "32921-07.html" if ctx.is_cond(2) => {}
            "32921-03.htm" => {
                ctx.accept_quest()?;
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }
}
