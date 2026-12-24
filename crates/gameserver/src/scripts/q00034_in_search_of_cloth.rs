//! In Search of Cloth (34) — `quests/Q00034_InSearchOfCloth`, Salvation's
//! level-85 version. Armor Trader Radia sends the player to Varan and then
//! Ralford, who spins ten Spinnerets (from Corpse and Explosive Spiders) into a
//! Skein of Yarn; with 420 Armor Fragments and 750 Accessory Gems, Radia makes
//! the Mysterious Cloth.
//!
//! As in Java, the events check no cond and the quest has no prerequisite.
//!
//! F58: Java's kill hook picks a random cond-4 party member, but gives the
//! Spinneret to the killer and counts the killer's, so a killer off the quest
//! collected them and the picked member never advanced. The port gives it to
//! the picked member.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

// NPCs
const RADIA: i32 = 30088;
const RALFORD: i32 = 30165;
const VARAN: i32 = 30294;
// Monsters
const CORPSE_SPIDER: i32 = 23307;
const EXPLOSIVE_SPIDER: i32 = 23308;
// Items
const ARMOR_FRAGMENT: i32 = 36551;
const ACCESSORY_GEM: i32 = 36556;
const MYSTERIOUS_CLOTH: i32 = 7076;
const SKEIN_OF_YARN: i32 = 7161;
const SPINNERET: i32 = 7528;
// Misc
const MIN_LEVEL: i32 = 85;
const SPINNERET_COUNT: i64 = 10;
const ARMOR_FRAGMENT_COUNT: i64 = 420;
const ACCESSORY_GEM_COUNT: i64 = 750;

fn has_materials(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(ARMOR_FRAGMENT) >= ARMOR_FRAGMENT_COUNT
        && ctx.quest_items_count(ACCESSORY_GEM) >= ACCESSORY_GEM_COUNT
}

pub struct Q00034InSearchOfCloth;

impl QuestScript for Q00034InSearchOfCloth {
    fn id(&self) -> i32 {
        34
    }
    fn name(&self) -> &'static str {
        "Q00034_InSearchOfCloth"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00034_InSearchOfCloth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RADIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RADIA, RALFORD, VARAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CORPSE_SPIDER, EXPLOSIVE_SPIDER]
    }
    fn quest_items(&self) -> &[i32] {
        &[SKEIN_OF_YARN, SPINNERET]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let html = match ctx.npc_id {
            RADIA => {
                if ctx.is_created() {
                    if ctx.player_level() >= MIN_LEVEL {
                        "30088-01.htm".to_string()
                    } else {
                        "30088-02.html".to_string()
                    }
                } else if ctx.is_completed() {
                    ctx.already_completed_html()
                } else {
                    match cond {
                        1 => "30088-04.html".to_string(),
                        2 => "30088-05.html".to_string(),
                        3 => "30088-07.html".to_string(),
                        6 if has_materials(ctx) => "30088-08.html".to_string(),
                        6 => "30088-09.html".to_string(),
                        _ => ctx.no_quest_html(),
                    }
                }
            }
            VARAN if ctx.is_started() => match cond {
                1 => "30294-01.html".to_string(),
                2 => "30294-03.html".to_string(),
                _ => ctx.no_quest_html(),
            },
            RALFORD if ctx.is_started() => match cond {
                3 => "30165-01.html".to_string(),
                4 => "30165-03.html".to_string(),
                5 => "30165-04.html".to_string(),
                6 => "30165-06.html".to_string(),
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
            "30088-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30294-02.html" => ctx.set_cond(2, true),
            "30088-06.html" => ctx.set_cond(3, true),
            "30165-02.html" => ctx.set_cond(4, true),
            "30165-05.html" => {
                if ctx.quest_items_count(SPINNERET) < SPINNERET_COUNT {
                    return Some(ctx.no_quest_html());
                }
                ctx.take_items(SPINNERET, SPINNERET_COUNT);
                ctx.give_items(SKEIN_OF_YARN, 1);
                ctx.set_cond(6, true);
            }
            "30088-10.html" => {
                if has_materials(ctx) && ctx.quest_items_count(SKEIN_OF_YARN) > 0 {
                    ctx.take_items(SKEIN_OF_YARN, 1);
                    ctx.take_items(ARMOR_FRAGMENT, ARMOR_FRAGMENT_COUNT);
                    ctx.take_items(ACCESSORY_GEM, ACCESSORY_GEM_COUNT);
                    ctx.give_items(MYSTERIOUS_CLOTH, 1);
                    ctx.exit_quest(false, true);
                } else {
                    return Some("30088-11.html".to_string());
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // `getRandomPartyMember(player, 4)`, then a coin flip (F58: to the
        // member picked).
        if !ctx.retarget_random_party_member_on_cond(4) || ctx.roll(2) != 0 {
            return;
        }
        ctx.give_items(SPINNERET, 1);
        if ctx.quest_items_count(SPINNERET) >= SPINNERET_COUNT {
            ctx.set_cond(5, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
