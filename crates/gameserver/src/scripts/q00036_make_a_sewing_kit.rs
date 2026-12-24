//! Make a Sewing Kit (36) — `quests/Q00036_MakeASewingKit`, Salvation's
//! level-85 version. Head Blacksmith Ferris wants five Reinforced Iron from
//! Reinforced Iron Golems, then 180 Iron Ore and 360 Cokes, for the Sewing
//! Kit.
//!
//! As in Java, the events check no cond and the quest has no prerequisite.
//! F58 (see `q00034_in_search_of_cloth`): the iron goes to the party member
//! picked, not to the killer.
//!
//! F59: Java asks for 180 Iron Ore and 360 Cokes (its pages and its
//! `takeItems`) but checks for only 10 of each, so ten of each made the kit
//! and took what there was. The port checks for 180 and 360.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

// NPC
const FERRIS: i32 = 30847;
// Monster
const REINFORCED_IRON_GOLEM: i32 = 20566;
// Items
const IRON_ORE: i32 = 36521;
const COKES: i32 = 36561;
const SEWING_KIT: i32 = 7078;
const REINFORCED_IRON: i32 = 7163;
// Misc
const MIN_LEVEL: i32 = 85;
const IRON_COUNT: i64 = 5;
const IRON_ORE_COUNT: i64 = 180;
const COKES_COUNT: i64 = 360;

fn has_materials(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(IRON_ORE) >= IRON_ORE_COUNT && ctx.quest_items_count(COKES) >= COKES_COUNT
}

pub struct Q00036MakeASewingKit;

impl QuestScript for Q00036MakeASewingKit {
    fn id(&self) -> i32 {
        36
    }
    fn name(&self) -> &'static str {
        "Q00036_MakeASewingKit"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00036_MakeASewingKit"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FERRIS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FERRIS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[REINFORCED_IRON_GOLEM]
    }
    fn quest_items(&self) -> &[i32] {
        &[REINFORCED_IRON]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            if ctx.player_level() >= MIN_LEVEL {
                "30847-01.htm".to_string()
            } else {
                "30847-02.html".to_string()
            }
        } else if ctx.is_completed() {
            ctx.already_completed_html()
        } else {
            match ctx.cond() {
                1 => "30847-04.html".to_string(),
                2 => "30847-05.html".to_string(),
                3 if has_materials(ctx) => "30847-07.html".to_string(),
                3 => "30847-08.html".to_string(),
                _ => ctx.no_quest_html(),
            }
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30847-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30847-06.html" => {
                if ctx.quest_items_count(REINFORCED_IRON) < IRON_COUNT {
                    return Some(ctx.no_quest_html());
                }
                ctx.take_items(REINFORCED_IRON, -1);
                ctx.set_cond(3, true);
            }
            "30847-09.html" => {
                if !has_materials(ctx) {
                    return Some("30847-10.html".to_string());
                }
                ctx.take_items(IRON_ORE, IRON_ORE_COUNT);
                ctx.take_items(COKES, COKES_COUNT);
                ctx.give_items(SEWING_KIT, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // `getRandomPartyMember(player, 1)`, then a coin flip.
        if !ctx.retarget_random_party_member_on_cond(1) || ctx.roll(2) != 0 {
            return;
        }
        ctx.give_items(REINFORCED_IRON, 1);
        if ctx.quest_items_count(REINFORCED_IRON) >= IRON_COUNT {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
}
