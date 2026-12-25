//! The Secret Ingredients (10745) — port of
//! `dist/game/data/scripts/quests/Q10745_TheSecretIngredients/`: Dolkin
//! sends the player into the Karaphon Habitat
//! ([`crate::scripts::instances::karaphon_habitat`]) for the Karaphon's secret ingredients;
//! after three kills there Dolkin's double appears to lead them out; his
//! report goes to Karla.
//!
//! F87: Java's kill hands out the ingredients and sets cond 2 on a Karaphon
//! kill at any step, so a Karaphon killed at cond 3 sends the quest back to
//! cond 2. The port does it at cond 1 only.
//! F88: the kill counter is stored only below 3, so it stays at 2 and every
//! kill after the third spawns another Dolkin. The port spawns him once.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10745_TheSecretIngredients";

const DOLKIN: i32 = 33954;
const KARLA: i32 = 33933;
const DOLKIN_INSTANCE: i32 = 34002;
const KARAPHON: i32 = 23459;
const KEEN_HONEYBEE: i32 = 23460;
const KEEN_GROWLER: i32 = 23461;
const DOLKIN_REPORT: i32 = 39534;
const SECRET_INGREDIENTS: i32 = 39533;
const FAERON_SUPPORT_BOX_MAGE: i32 = 40263;
const FAERON_SUPPORT_BOX: i32 = 40262;

const MIN_LEVEL: i32 = 17;
const MAX_LEVEL: i32 = 25;
/// `Race.ERTHEIA` ordinal.
const ERTHEIA: i32 = 6;
const TOP_CENTER: i32 = 2;
const CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY: i32 = 1802620;
const TALK_TO_DOLKIN_AND_LEAVE_THE_KARAPHON_HABITAT: i32 = 1802645;

pub struct Q10745TheSecretIngredients;

impl QuestScript for Q10745TheSecretIngredients {
    fn id(&self) -> i32 {
        10745
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10745_TheSecretIngredients"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DOLKIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DOLKIN, KARLA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[KARAPHON, KEEN_HONEYBEE, KEEN_GROWLER]
    }
    fn quest_items(&self) -> &[i32] {
        &[SECRET_INGREDIENTS, DOLKIN_REPORT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33954-00.htm")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            // F176: the button checks the offer, which Java's does not.
            "33954-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33954-05.html" => {
                if ctx.is_cond(2) {
                    ctx.set_cond(3, true);
                    ctx.take_items(SECRET_INGREDIENTS, 1);
                    ctx.give_items(DOLKIN_REPORT, 1);
                }
            }
            "33933-02.html" => {
                if ctx.is_cond(3) {
                    ctx.add_exp_and_sp(241076, 5);
                    let box_id = if ctx.is_mage_class() {
                        FAERON_SUPPORT_BOX_MAGE
                    } else {
                        FAERON_SUPPORT_BOX
                    };
                    ctx.give_items(box_id, 1);
                    ctx.send_screen_message_npc_string(
                        CHECK_YOUR_EQUIPMENT_IN_YOUR_INVENTORY,
                        TOP_CENTER,
                        10000,
                    );
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        if name != "SPAWN_DOLKIN" {
            return;
        }
        ctx.send_screen_message_npc_string(
            TALK_TO_DOLKIN_AND_LEAVE_THE_KARAPHON_HABITAT,
            TOP_CENTER,
            5000,
        );
        // Where the third kill fell; the player's spot should its corpse
        // have gone.
        let (npc, player) = (ctx.npc, ctx.player);
        let Some(at) = ctx.npc_location(npc).or_else(|| ctx.npc_location(player)) else {
            return;
        };
        let instance = ctx.player_instance();
        ctx.add_spawn(DOLKIN_INSTANCE, at, false, 0, instance);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = if ctx.is_completed() {
            ctx.already_completed_html()
        } else {
            ctx.no_quest_html()
        };
        match ctx.npc_id {
            DOLKIN if ctx.is_created() => html = "33954-01.htm".to_string(),
            DOLKIN if ctx.is_started() => match ctx.cond() {
                1 => html = "33954-03.html".to_string(),
                2 => html = "33954-04.html".to_string(),
                3 => html = "33954-06.html".to_string(),
                _ => {}
            },
            KARLA if ctx.is_cond(3) => html = "33933-01.html".to_string(),
            _ => {}
        }
        Some(html)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.npc_id == KARAPHON && ctx.is_cond(1) {
            ctx.give_items(SECRET_INGREDIENTS, 1);
            ctx.set_cond(2, true);
        }
        let killed = ctx.memo_state_ex(0) + 1;
        if killed == 3 {
            let npc = ctx.npc;
            ctx.start_quest_timer_on("SPAWN_DOLKIN", 5000, npc);
        }
        if killed <= 3 {
            ctx.set_memo_state_ex(0, killed);
        }
    }
}
