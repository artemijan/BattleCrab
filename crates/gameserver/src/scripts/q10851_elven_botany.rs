//! Elven Botany (10851) — port of
//! `dist/game/data/scripts/quests/Q10851_ElvenBotany/`: samples of two plants
//! of the Enchanted Valley, for Celestiel and Irene, once, from 102 for those
//! the Mother Tree Guardians trust. F176 on the start button. F237: the first
//! page was skipped, and Irene's button put back a finished hunt.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const CELESTIEL: i32 = 34234;
const IRENE: i32 = 34233;
const MIN_LEVEL: i32 = 102;
const FLOWER_BUD: i32 = 19600;
const APHERUS: i32 = 23581;
const APHERUS_SAMPLE: i32 = 47200;
const FLOWER_BUD_SAMPLE: i32 = 47201;
const BASIC_SUPPLY_BOX: i32 = 47178;

pub struct Q10851ElvenBotany;

impl QuestScript for Q10851ElvenBotany {
    fn id(&self) -> i32 {
        10851
    }

    fn name(&self) -> &'static str {
        "Q10851_ElvenBotany"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10851_ElvenBotany"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CELESTIEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CELESTIEL, IRENE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[FLOWER_BUD, APHERUS]
    }

    fn quest_items(&self) -> &[i32] {
        &[APHERUS_SAMPLE, FLOWER_BUD_SAMPLE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("guardian_follower_q10851_02.htm".to_string())
        } else if ctx.faction_level(Faction::MotherTreeGuardians) < 2 {
            Some("guardian_follower_q10851_03.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "guardian_follower_q10851_04.htm" | "guardian_follower_q10851_05.htm" => {}
            "guardian_follower_q10851_06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "guardian_leader_q10851_02.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "guardian_leader_q10851_05.html" if ctx.is_cond(3) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.give_items(BASIC_SUPPLY_BOX, 1);
                ctx.add_exp_and_sp(44_442_855_900, 44_442_720);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (CELESTIEL, _) if ctx.is_created() => "guardian_follower_q10851_01.htm",
            (CELESTIEL, _) if ctx.is_started() => "guardian_follower_q10851_07.html",
            (IRENE, 1) if ctx.is_started() => "guardian_leader_q10851_01.html",
            (IRENE, 2) if ctx.is_started() => "guardian_leader_q10851_03.html",
            (IRENE, 3) if ctx.is_started() => "guardian_leader_q10851_04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(2) {
            return;
        }
        let (sample, needed) = if ctx.npc_id == FLOWER_BUD {
            (FLOWER_BUD_SAMPLE, 50)
        } else {
            (APHERUS_SAMPLE, 150)
        };
        if ctx.quest_items_count(sample) < needed {
            ctx.give_items(sample, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(FLOWER_BUD_SAMPLE) >= 50
            && ctx.quest_items_count(APHERUS_SAMPLE) >= 150
        {
            ctx.set_cond(3, true);
        }
    }
}
