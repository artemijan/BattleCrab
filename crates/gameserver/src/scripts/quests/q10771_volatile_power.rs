//! Volatile Power (10771) — port of
//! `dist/game/data/scripts/quests/Q10771_VolatilePower/`: Janssen gives an
//! Ertheia twenty Shining Mysterious Fragments to grind to dust in Cruma
//! Tower's hidden crushers; each crusher grinds one to three, calls up three
//! Fragment Eaters and burns out.
//!
//! F173: a crusher keeps grinding until it vanishes five seconds later, so
//! clicking it again ground more fragments and called more eaters from the
//! one crusher. The port's crusher works once.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel, Race},
    Press::{AcceptWith, Show, ShowAndDo},
    StartRule,
    Step::{ExpSp, Finish, Give, StoryReward},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use commons::number::ToNumber;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10771_VolatilePower";

// NPCs
const JANSSEN: i32 = 30484;
const HIDDEN_CRUSHER: i32 = 33990;
const FRAGMENT_EATER: i32 = 27533;
// Items
const SHINING_MYSTERIOUS_FRAGMENT: i32 = 39713;
const NORMAL_FRAGMENT_DUST: i32 = 39714;

const MIN_LEVEL: i32 = 44;
const ERTHEIA: i32 = 6;

const THE_CRUSHER_IS_ACTIVATED: i32 = 1_802_536;
const S1_OBJECT_S_DESTROYED: i32 = 1_802_537;
const THE_DEVICE_RAN_OUT_OF_MAGIC: i32 = 1_802_538;
const THE_DEVICE_RAN_OUT_OF_MAGIC_TRY_LOOKING_FOR_ANOTHER: i32 = 1_802_539;
const KILL_THEM_DONT_LET_THEM_GET_AWAY: i32 = 1_802_540;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Race(ERTHEIA), "30484-00.htm"),
    (MinLevel(MIN_LEVEL), "30484-00.htm"),
    (
        Finished(super::q10770_in_search_of_the_grail::QUEST_NAME),
        "30484-00.htm",
    ),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("30484-02.htm", Show),
    ("30484-03.htm", Show),
    ("30484-04.htm", Show),
    (
        "30484-05.htm",
        AcceptWith(&[Give(SHINING_MYSTERIOUS_FRAGMENT, 20)]),
    ),
    (
        "30484-08.html",
        ShowAndDo(3, &[StoryReward, ExpSp(4_150_144, 650), Finish]),
    ),
];

pub struct Q10771VolatilePower;

impl QuestScript for Q10771VolatilePower {
    fn id(&self) -> i32 {
        10771
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10771_VolatilePower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JANSSEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JANSSEN, HIDDEN_CRUSHER]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[HIDDEN_CRUSHER]
    }
    fn quest_items(&self) -> &[i32] {
        &[SHINING_MYSTERIOUS_FRAGMENT, NORMAL_FRAGMENT_DUST]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33990.html".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id == JANSSEN {
            let page = if ctx.is_created() {
                "30484-01.htm"
            } else if ctx.is_started() {
                if ctx.is_cond(1) {
                    "30484-06.html"
                } else {
                    "30484-07.html"
                }
            } else {
                return Some(ctx.already_completed_html());
            };
            return Some(page.to_string());
        }
        if !ctx.is_started() {
            return Some("33990-01.html".to_string());
        }
        if !ctx.is_cond(1) {
            return Some("33990-02.html".to_string());
        }
        let crusher = ctx.npc;
        if ctx.npc_script_value_of(crusher) != 0 {
            return None;
        }
        let held = ctx.quest_items_count(SHINING_MYSTERIOUS_FRAGMENT);
        let reduce = i64::from(1 + ctx.roll(3)).min(held);
        ctx.npc_say_of(crusher, THE_CRUSHER_IS_ACTIVATED);
        ctx.set_npc_script_value_of(crusher, reduce.to_i32());
        if let Some(at) = ctx.npc_location(ctx.player) {
            for _ in 0..3 {
                if let Some(mob) = ctx.add_spawn(FRAGMENT_EATER, at, true, 70000, 0) {
                    ctx.npc_say_of(mob, KILL_THEM_DONT_LET_THEM_GET_AWAY);
                    ctx.npc_attack_player_desire(mob, ctx.player);
                }
            }
        }
        ctx.take_items(SHINING_MYSTERIOUS_FRAGMENT, reduce);
        ctx.give_items(NORMAL_FRAGMENT_DUST, reduce);
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.add_timer("DESTROY_COUNT", 2000, crusher, ctx.player);
        if ctx.quest_items_count(NORMAL_FRAGMENT_DUST) >= 20 {
            // Java skips cond 2.
            ctx.set_cond(3, true);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if npc == 0 || crate::game_loop::npc::npc_id_of(ctx.world, npc) != Some(HIDDEN_CRUSHER) {
            return;
        }
        match event {
            "DESTROY_COUNT" => {
                let count = ctx.npc_script_value_of(npc).to_string();
                crate::game_loop::npc::say::npc_say_param(
                    ctx.world,
                    npc,
                    S1_OBJECT_S_DESTROYED,
                    Some(&count),
                );
                ctx.add_timer("DESPAWN_MSG", 2000, npc, ctx.player);
            }
            "DESPAWN_MSG" => {
                ctx.npc_say_of(npc, THE_DEVICE_RAN_OUT_OF_MAGIC);
                if ctx.player != 0 {
                    ctx.send_screen_message_npc_string(
                        THE_DEVICE_RAN_OUT_OF_MAGIC_TRY_LOOKING_FOR_ANOTHER,
                        TOP_CENTER,
                        5000,
                    );
                }
                if !ctx.has_timer("DESPAWN", npc, 0) {
                    ctx.add_timer("DESPAWN", 1000, npc, 0);
                }
            }
            "DESPAWN" => ctx.delete_npc_of(npc),
            _ => {}
        }
    }
}
