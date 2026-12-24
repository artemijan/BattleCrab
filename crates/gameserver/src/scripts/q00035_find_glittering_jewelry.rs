//! Find Glittering Jewelry (35) — `quests/Q00035_FindGlitteringJewelry`,
//! Salvation's level-85 version. Ellie sends the player to Felton, then wants
//! ten Rough Jewels from Alligators; with 95 Iron Ore, 385 Accessory Gems and
//! 405 Armor Fragments she makes the Jewel Box.
//!
//! As in Java, the events check no cond and the quest has no prerequisite.
//! F58 (see `q00034_in_search_of_cloth`): the jewel goes to the party member
//! picked, not to the killer.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

// NPCs
const ELLIE: i32 = 30091;
const FELTON: i32 = 30879;
// Monster
const ALLIGATOR: i32 = 20135;
// Items
const ACCESSORY_GEM: i32 = 36556;
const IRON_ORE: i32 = 36521;
const ARMOR_FRAGMENT: i32 = 36551;
const JEWEL_BOX: i32 = 7077;
const ROUGH_JEWEL: i32 = 7162;
// Misc
const MIN_LEVEL: i32 = 85;
const JEWEL_COUNT: i64 = 10;
const IRON_ORE_COUNT: i64 = 95;
const ACCESSORY_GEM_COUNT: i64 = 385;
const ARMOR_FRAGMENT_COUNT: i64 = 405;

fn has_materials(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(IRON_ORE) >= IRON_ORE_COUNT
        && ctx.quest_items_count(ACCESSORY_GEM) >= ACCESSORY_GEM_COUNT
        && ctx.quest_items_count(ARMOR_FRAGMENT) >= ARMOR_FRAGMENT_COUNT
}

pub struct Q00035FindGlitteringJewelry;

impl QuestScript for Q00035FindGlitteringJewelry {
    fn id(&self) -> i32 {
        35
    }
    fn name(&self) -> &'static str {
        "Q00035_FindGlitteringJewelry"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00035_FindGlitteringJewelry"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ELLIE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ELLIE, FELTON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ALLIGATOR]
    }
    fn quest_items(&self) -> &[i32] {
        &[ROUGH_JEWEL]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let html = match ctx.npc_id {
            ELLIE => {
                if ctx.is_created() {
                    if ctx.player_level() >= MIN_LEVEL {
                        "30091-01.htm".to_string()
                    } else {
                        "30091-02.html".to_string()
                    }
                } else if ctx.is_completed() {
                    ctx.already_completed_html()
                } else {
                    match cond {
                        1 => "30091-04.html".to_string(),
                        3 if ctx.quest_items_count(ROUGH_JEWEL) >= JEWEL_COUNT => {
                            "30091-06.html".to_string()
                        }
                        3 => "30091-05.html".to_string(),
                        4 if has_materials(ctx) => "30091-09.html".to_string(),
                        4 => "30091-10.html".to_string(),
                        _ => ctx.no_quest_html(),
                    }
                }
            }
            FELTON if ctx.is_started() => match cond {
                1 => "30879-01.html".to_string(),
                2 => "30879-03.html".to_string(),
                _ => ctx.no_quest_html(),
            },
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30091-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30879-02.html" => ctx.set_cond(2, true),
            "30091-07.html" => {
                if ctx.quest_items_count(ROUGH_JEWEL) < JEWEL_COUNT {
                    return Some("30091-08.html".to_string());
                }
                ctx.take_items(ROUGH_JEWEL, -1);
                ctx.set_cond(4, true);
            }
            "30091-11.html" => {
                if !has_materials(ctx) {
                    return Some("30091-12.html".to_string());
                }
                ctx.take_items(IRON_ORE, IRON_ORE_COUNT);
                ctx.take_items(ACCESSORY_GEM, ACCESSORY_GEM_COUNT);
                ctx.take_items(ARMOR_FRAGMENT, ARMOR_FRAGMENT_COUNT);
                ctx.give_items(JEWEL_BOX, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // `getRandomPartyMember(player, 2)`, then a coin flip.
        if !ctx.retarget_random_party_member_on_cond(2) || ctx.roll(2) != 0 {
            return;
        }
        ctx.give_items(ROUGH_JEWEL, 1);
        if ctx.quest_items_count(ROUGH_JEWEL) >= JEWEL_COUNT {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
