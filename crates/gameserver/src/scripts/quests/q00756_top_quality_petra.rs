//! Top Quality Petra (756) — port of
//! `dist/game/data/scripts/quests/Q00756_TopQualityPetra/`: Zahak's Petra
//! starts it, and Aku gives his mark for it, which the extreme Temple of Tauti
//! asks for. F227: Aku's button paid without the Petra, and a second Petra on
//! the same day said "no quest".
//!
//! Not from Java: nothing there drops Zahak's Petra, whose own text says it
//! comes from Zahak in the Seed of Hellfire. The Lesser Zahaks, the only ones
//! outside the temple, have it here: half the time, for each of the party who
//! can use it.

use crate::game_loop::quests::tables::{
    ANY, TalkPage,
    When::{Completed, Created, HoldingAt, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use data::model::quest::state;
use network::server_packets::quest_sounds;

const AKU: i32 = 33671;
const LESSER_ZAHAK: i32 = 19270;
const AKUS_MARK: i32 = 34910;
const TOP_QUALITY_PETRA: i32 = 35703;
const ZAHAKS_PETRA: i32 = 35702;
const ZAHAKS_PETRA_CHANCE: i32 = 50;
const MIN_LEVEL: i32 = 97;

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "sofa_aku_q0756_03.html"),
    (
        ANY,
        HoldingAt(1, TOP_QUALITY_PETRA, 1),
        "sofa_aku_q0756_01.html",
    ),
    (ANY, Started, "sofa_aku_q0756_03.html"),
    (ANY, Completed, "sofa_aku_q0756_03.html"),
];

pub struct Q00756TopQualityPetra;

impl QuestScript for Q00756TopQualityPetra {
    fn id(&self) -> i32 {
        756
    }
    fn name(&self) -> &'static str {
        "Q00756_TopQualityPetra"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00756_TopQualityPetra"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[AKU]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[LESSER_ZAHAK]
    }
    fn item_talk_items(&self) -> &[i32] {
        &[ZAHAKS_PETRA]
    }
    fn quest_items(&self) -> &[i32] {
        &[TOP_QUALITY_PETRA]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        if event != "sofa_aku_q0756_02.html"
            || !ctx.is_cond(1)
            || !ctx.take_items(TOP_QUALITY_PETRA, -1)
        {
            return None;
        }
        ctx.add_exp_and_sp(570_676_680, 26_102_484);
        ctx.give_items(AKUS_MARK, 1);
        ctx.exit_quest_type(QuestType::Daily, true);
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_item_talk(&self, ctx: &mut QuestCtx, _item_id: i32) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_started() {
            return Some("petra_of_zahaq_q0756_01.htm".to_string());
        }
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
        }
        if ctx.player_level() < MIN_LEVEL {
            return Some("petra_of_zahaq_q0756_02.htm".to_string());
        }
        if !ctx.take_items(ZAHAKS_PETRA, 1) {
            return None;
        }
        ctx.start_quest();
        ctx.give_items(TOP_QUALITY_PETRA, 1);
        Some("petra_of_zahaq_q0756_03.html".to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            let done_today = ctx.is_completed() && !ctx.is_now_available();
            if ctx.in_range_of_npc(member, range, true)
                && ctx.player_level() >= MIN_LEVEL
                && !ctx.is_started()
                && !done_today
                && ctx.quest_items_count(ZAHAKS_PETRA) == 0
                && ctx.roll(100) < ZAHAKS_PETRA_CHANCE
            {
                ctx.give_items(ZAHAKS_PETRA, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
