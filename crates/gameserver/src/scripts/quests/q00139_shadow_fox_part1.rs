//! Shadow Fox - 1 (139) — port of
//! `dist/game/data/scripts/quests/Q00139_ShadowFoxPart1/`: Mia, after 138,
//! wants Tasaba fragments and a chest opened with them.
//!
//! F169: a kill credits a random party member on cond 2 but Java gives the
//! drop to the killer, quest or not; here it goes to the member.
//! F170: the chest and reward buttons work at any step; here the chest
//! needs cond 2 with ten fragments and a chest, and the reward an opened one.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00139_ShadowFoxPart1";

const MIA: i32 = 30896;
const MOBS: [i32; 4] = [
    20784, // Tasaba Lizardman
    20785, // Tasaba Lizardman Shaman
    21639, // Tasaba Lizardman
    21640, // Tasaba Lizardman Shaman
];
// Items
const FRAGMENT: i32 = 10345;
const CHEST: i32 = 10346;

const MIN_LEVEL: i32 = 37;
const MAX_REWARD_LEVEL: i32 = 42;
const DROP_CHANCE: i32 = 68;

pub struct Q00139ShadowFoxPart1;

impl QuestScript for Q00139ShadowFoxPart1 {
    fn id(&self) -> i32 {
        139
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00139_ShadowFoxPart1"
    }
    fn start_npcs(&self) -> &[i32] {
        &[MIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[MIA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT, CHEST]
    }

    #[expect(
        clippy::match_same_arms,
        reason = "the page a low level is refused stands by its refusal"
    )]
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // J, fixed: Java acts on whichever NPC was last talked to; each page
        // is its NPC's here.
        if !ctx.has_qs() || !event.starts_with(&ctx.npc_id.to_string()) {
            return None;
        }
        let talked = ctx.get_var("talk").is_some();
        match event {
            "30896-02.htm" if ctx.player_level() < MIN_LEVEL => {
                return Some("30896-03.htm".to_string());
            }
            "30896-02.htm" => {}
            "30896-04.htm" => {
                if !ctx.is_created()
                    || ctx.player_level() < MIN_LEVEL
                    || !ctx.other_quest_completed(
                        crate::scripts::quests::q00138_temple_champion_part2::QUEST_NAME,
                    )
                {
                    return None;
                }
                ctx.start_quest();
            }
            // J, fixed: Java takes both at any step; at the second, 11's flag
            // stopped the drops and opened the reward button without the
            // fragments being handed in.
            "30896-11.html" if ctx.is_cond(1) => ctx.set_var("talk", "1"),
            "30896-13.html" if ctx.is_cond(1) && talked => {
                ctx.set_cond(2, true);
                ctx.unset("talk");
            }
            "30896-17.html"
                if ctx.is_cond(2)
                    && !talked
                    && ctx.quest_items_count(FRAGMENT) >= 10
                    && ctx.quest_items_count(CHEST) >= 1 =>
            {
                if ctx.roll(20) < 3 {
                    ctx.take_items(FRAGMENT, 10);
                    ctx.take_items(CHEST, 1);
                    return Some("30896-16.html".to_string());
                }
                ctx.take_items(FRAGMENT, -1);
                ctx.take_items(CHEST, -1);
                ctx.set_var("talk", "1");
            }
            "30896-19.html" if ctx.is_cond(2) && talked => {
                ctx.give_adena(14050, true);
                if ctx.player_level() <= MAX_REWARD_LEVEL {
                    ctx.add_exp_and_sp(30000, 2000);
                }
                ctx.exit_quest(false, true);
            }
            "30896-06.html" | "30896-07.html" | "30896-08.html" | "30896-09.html"
            | "30896-10.html" | "30896-12.html" | "30896-18.html" => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member_on_cond(2) {
            return;
        }
        if ctx.get_var("talk").is_none() && ctx.roll(100) < DROP_CHANCE {
            let item = if ctx.roll(11) == 0 { CHEST } else { FRAGMENT };
            ctx.give_items(item, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_created() {
            let done = ctx.other_quest_completed(
                crate::scripts::quests::q00138_temple_champion_part2::QUEST_NAME,
            );
            return Some(
                if done {
                    "30896-01.htm"
                } else {
                    "30896-00.html"
                }
                .to_string(),
            );
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let talked = ctx.get_var("talk").is_some();
        let page = match ctx.cond() {
            1 if talked => "30896-11.html",
            1 => "30896-05.html",
            2 if talked => "30896-18.html",
            2 if ctx.quest_items_count(FRAGMENT) >= 10 && ctx.quest_items_count(CHEST) >= 1 => {
                "30896-15.html"
            }
            2 => "30896-14.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
