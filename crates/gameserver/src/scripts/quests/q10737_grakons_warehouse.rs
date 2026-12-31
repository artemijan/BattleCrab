//! Grakon's Warehouse (10737) — port of
//! `dist/game/data/scripts/quests/Q10737_GrakonsWarehouse/`: Katalin
//! (fighters) or Ayanthe (wizards) sends an Apprentice Support Box to
//! Grakon, who hands out the class's Apprentice Adventurer's weapon.
//!
//! F82: as in [`crate::scripts::quests::q10734_do_or_die`], the start restrictions live in
//! Java's talk and the start buttons check nothing; they also re-give the
//! support box on every press. Here the buttons check the restrictions and
//! answer only while the quest is new.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10737_GrakonsWarehouse";

const KATALIN: i32 = 33943;
const AYANTHE: i32 = 33942;
const GRAKON: i32 = 33947;

const APPRENTICE_SUPPORT_BOX: i32 = 39520;
const APPRENTICE_ADVENTURER_STAFF: i32 = 7816;
const APPRENTICE_ADVENTURER_FISTS: i32 = 7819;

const MIN_LEVEL: i32 = 5;
const MAX_LEVEL: i32 = 20;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const WEAPONS_HAVE_BEEN_ADDED_TO_YOUR_INVENTORY: i32 = 1_032_201;

pub struct Q10737GrakonsWarehouse;

impl Q10737GrakonsWarehouse {
    fn meets_start_restrictions(ctx: &QuestCtx) -> bool {
        let previous = if ctx.is_mage_class() {
            crate::scripts::quests::q10735_a_special_power::Q10735.name()
        } else {
            crate::scripts::quests::q10735_a_special_power::Q10736.name()
        };
        (MIN_LEVEL..=MAX_LEVEL).contains(&ctx.player_level()) && ctx.other_quest_completed(previous)
    }
}

impl QuestScript for Q10737GrakonsWarehouse {
    fn id(&self) -> i32 {
        10737
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10737_GrakonsWarehouse"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KATALIN, AYANTHE, GRAKON]
    }
    fn quest_items(&self) -> &[i32] {
        &[APPRENTICE_SUPPORT_BOX]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_race() != ERTHEIA).then(String::new)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33942-02.htm" | "33943-02.htm" | "33947-03.html" | "33947-04.html" => {}
            "33942-03.htm" | "33943-03.htm" => {
                if ctx.is_created()
                    && self.start_condition_html(ctx).is_none()
                    && Self::meets_start_restrictions(ctx)
                {
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                    ctx.give_items(APPRENTICE_SUPPORT_BOX, 1);
                }
            }
            "33947-05.html" => {
                if ctx.is_started() {
                    ctx.tutorial_show_id(24);
                    ctx.send_screen_message_npc_string(
                        WEAPONS_HAVE_BEEN_ADDED_TO_YOUR_INVENTORY,
                        TOP_CENTER,
                        10000,
                    );
                    let weapon = if ctx.is_mage_class() {
                        APPRENTICE_ADVENTURER_STAFF
                    } else {
                        APPRENTICE_ADVENTURER_FISTS
                    };
                    ctx.give_items(weapon, 1);
                    ctx.add_exp_and_sp(2625, 0);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = if ctx.is_completed() {
            ctx.already_completed_html()
        } else {
            ctx.no_quest_html()
        };
        let mage = ctx.is_mage_class();
        match ctx.npc_id {
            npc @ (KATALIN | AYANTHE) if (npc == AYANTHE) == mage => {
                if ctx.is_created() {
                    let ok = Self::meets_start_restrictions(ctx);
                    html = format!("{npc}-{}", if ok { "01.htm" } else { "00.htm" });
                } else if ctx.is_started() {
                    html = format!("{npc}-04.html");
                }
            }
            GRAKON if ctx.is_started() => {
                html = if mage {
                    "33947-02.html"
                } else {
                    "33947-01.html"
                }
                .to_string();
            }
            _ => {}
        }
        Some(html)
    }
}
