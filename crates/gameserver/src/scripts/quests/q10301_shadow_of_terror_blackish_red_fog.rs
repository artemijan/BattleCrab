//! Shadow of Terror: Blackish Red Fog (10301) — port of
//! `dist/game/data/scripts/quests/Q10301_ShadowOfTerrorBlackishRedFog/`:
//! from 88, Lada's letter starts it. Lada's Glimmer Crystals call wisps at
//! the Large Verdant Wilds, and Slaski talks for a captured one. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10302_unsettling_shadow_and_rumors::chosen_stone;
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10301_ShadowOfTerrorBlackishRedFog";

const LADA: i32 = 33100;
const SLASKI: i32 = 32893;
const LARGE_VERDANT_WILDS: i32 = 33489;
const WISP: i32 = 27456;
const LADAS_LETTER: i32 = 17725;
const GLIMMER_CRYSTAL: i32 = 17604;
const CAPSULED_WISP: i32 = 17588;
const AGATHION_FAIRY: i32 = 17380;
const GLIMMER: i32 = 12001;
const MIN_LEVEL: i32 = 88;
const YOU_VE_CAPTURED_A_WISP_SUCCESSFULLY: i32 = 1030101;

pub struct Q10301ShadowOfTerrorBlackishRedFog;

/// Not begun, and of the level.
fn can_start(ctx: &QuestCtx) -> bool {
    ctx.is_created() && ctx.player_level() >= MIN_LEVEL
}

fn show_mark(ctx: &mut QuestCtx) {
    ctx.tutorial_show_question_mark(10301, 1);
    ctx.play_sound(quest_sounds::TUTORIAL);
}

impl QuestScript for Q10301ShadowOfTerrorBlackishRedFog {
    fn id(&self) -> i32 {
        10301
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10301_ShadowOfTerrorBlackishRedFog"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LADA, SLASKI]
    }
    fn item_talk_items(&self) -> &[i32] {
        &[LADAS_LETTER]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[LARGE_VERDANT_WILDS]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[WISP]
    }
    fn quest_items(&self) -> &[i32] {
        &[CAPSULED_WISP, GLIMMER_CRYSTAL]
    }
    fn handles_global_events(&self) -> bool {
        true
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33100-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33100-02.htm" | "33100-03.htm" | "32893-02.html" | "32893-03.html"
            | "32893-04.html" | "32893-05.html" => {}
            "33100-04.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(GLIMMER_CRYSTAL, 10);
            }
            "giveCrystals" if ctx.is_cond(2) => {
                if ctx.quest_items_count(GLIMMER_CRYSTAL) > 0 {
                    return Some("33100-06a.html".to_string());
                }
                ctx.give_items(GLIMMER_CRYSTAL, 5);
                return Some("33100-06.html".to_string());
            }
            _ => {
                let stone = chosen_stone(event)?;
                if !ctx.is_cond(3) || ctx.quest_items_count(CAPSULED_WISP) < 1 {
                    return None;
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_adena(1_863_420, false);
                ctx.give_items(stone, 15);
                ctx.give_items(AGATHION_FAIRY, 1);
                ctx.add_exp_and_sp(26_920_620, 6_460);
                ctx.exit_quest(false, true);
                return Some("32893-06.html".to_string());
            }
        }
        Some(event.to_string())
    }

    /// The letter's "Aid Lada" link.
    fn on_item_talk(&self, ctx: &mut QuestCtx, _item_id: i32) -> Option<String> {
        ctx.ensure_qs();
        if !ctx.is_created() {
            return Some(ctx.no_quest_html());
        }
        if let Some(refusal) = self.start_condition_html(ctx) {
            return Some(refusal);
        }
        ctx.start_quest();
        ctx.take_items(LADAS_LETTER, -1);
        Some("start.htm".to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (SLASKI, _) if ctx.is_completed() => "32893-07.html",
            (LADA, 1) => "33100-01.htm",
            (LADA, 2) => "33100-05.html",
            (LADA, 3) => "33100-07.html",
            (SLASKI, 3) => "32893-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        if skill_id != GLIMMER || !ctx.is_cond(2) {
            return;
        }
        let Some((x, y, z, _)) = ctx.npc_location(ctx.player) else {
            return;
        };
        let title = ctx.player_name();
        for _ in 0..3 {
            let place = (x + ctx.roll(41) - 20, y + ctx.roll(41) - 20, z, 0);
            if let Some(wisp) = ctx.add_spawn(WISP, place, true, 30_000, 0) {
                ctx.set_npc_title(wisp, title.clone());
                ctx.npc_broadcast_info(wisp);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.is_cond(2) && ctx.roll(1000) < 300 {
            ctx.send_screen_message_npc_string(
                YOU_VE_CAPTURED_A_WISP_SUCCESSFULLY,
                TOP_CENTER,
                10_000,
            );
            ctx.give_items(CAPSULED_WISP, 1);
            ctx.take_items(GLIMMER_CRYSTAL, -1);
            ctx.set_cond(3, true);
        }
    }

    fn on_level_changed(&self, ctx: &mut QuestCtx, old_level: i32, new_level: i32) {
        if !ctx.world.cfg.character.disable_tutorial && old_level < new_level && can_start(ctx) {
            show_mark(ctx);
        }
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        if !ctx.world.cfg.character.disable_tutorial
            && can_start(ctx)
            && ctx.quest_items_count(LADAS_LETTER) == 0
        {
            show_mark(ctx);
        }
    }

    fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        if mark_id == 10301 && can_start(ctx) {
            ctx.tutorial_show_html_file("popup.html");
            if ctx.quest_items_count(LADAS_LETTER) == 0 {
                ctx.give_items(LADAS_LETTER, 1);
            }
        }
    }
}
