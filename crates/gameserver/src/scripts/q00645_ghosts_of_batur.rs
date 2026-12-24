//! Ghosts of Batur (645) — port of
//! `dist/game/data/scripts/quests/Q00645_GhostsOfBatur/`: Karuda's
//! repeatable quest from 80, Cursed Burial Items from the contaminated Morek
//! and Batur warriors; the five hundredth moves it on. Holders of the old
//! Cursed Grave Goods are paid out for them on their next talk. F176: the
//! start button answered from any state; the port starts only a new quest.
//! F202: the kill picked a party member on the quest but gave the item to
//! the killer, who might not hold the quest, and moved the member's cond on
//! the killer's count; the port gives it to the member picked.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00645_GhostsOfBatur";

const KARUDA: i32 = 32017;
/// Each warrior and its chance in a thousand.
const MONSTERS: [(i32, i32); 3] = [
    (22703, 516), // Contaminated Morek Warrior
    (22704, 664), // Contaminated Batur Warrior
    (22705, 686), // Contaminated Batur Commander
];
const KILL_NPCS: [i32; 3] = [22703, 22704, 22705];
const CURSED_GRAVE_GOODS: i32 = 46433; // the old item
const CURSED_BURIAL_ITEMS: i32 = 46434; // the new one
const MIN_LEVEL: i32 = 80;

pub struct Q00645GhostsOfBatur;

impl QuestScript for Q00645GhostsOfBatur {
    fn id(&self) -> i32 {
        645
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00645_GhostsOfBatur"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KARUDA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KARUDA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[CURSED_GRAVE_GOODS]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || ctx.player_level() < MIN_LEVEL {
            return None;
        }
        match event {
            "32017-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows.
                if ctx.is_created() {
                    ctx.start_quest();
                }
            }
            "32017-06.html" | "32017-08.html" => {}
            "32017-09.html" => ctx.exit_quest(true, true),
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc_id = ctx.npc_id;
        let Some(&(_, chance)) = MONSTERS.iter().find(|(id, _)| *id == npc_id) else {
            return;
        };
        // `getRandomPartyMember(killer, 1)`, then the range check from the
        // monster (round 22: the port skipped it, so a solo player's summon
        // kill far away still counted), then the roll.
        if !ctx.retarget_random_party_member_on_cond(1) {
            return;
        }
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.check_if_in_range(ctx.player, range, false) || ctx.roll(1000) >= chance {
            return;
        }
        ctx.give_items(CURSED_BURIAL_ITEMS, 1);
        if ctx.is_cond(1) && ctx.quest_items_count(CURSED_BURIAL_ITEMS) >= 500 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_created() {
            let page = if ctx.player_level() >= MIN_LEVEL {
                "32017-01.htm"
            } else {
                "32017-02.html"
            };
            return Some(page.to_string());
        }
        if !ctx.is_started() {
            return Some(ctx.no_quest_html());
        }
        // Support for the old quest's reward.
        let count = ctx.quest_items_count(CURSED_GRAVE_GOODS);
        if count > 0 && count < 180 {
            ctx.give_adena(56000 + count * 64, false);
            ctx.add_exp_and_sp(138000, 7997);
            ctx.exit_quest(true, true);
            return Some("32017-07.html".to_string());
        }
        let page = if ctx.quest_items_count(CURSED_BURIAL_ITEMS) > 0 {
            "32017-04.html"
        } else {
            "32017-05.html"
        };
        Some(page.to_string())
    }
}
