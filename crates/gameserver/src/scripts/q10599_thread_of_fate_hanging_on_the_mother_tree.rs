//! Thread Of Fate Hanging On The Mother Tree (10599) — port of
//! `dist/game/data/scripts/quests/Q10599_ThreadOfFateHangingOnTheMotherTree/`:
//! thirty of the giants under the Mother Tree and the thread of fate held by
//! their guardian, for Nerupa, once, from 103 with the Mother Tree Guardians'
//! highest trust after "The Mother Tree Revival Project" and "With All Your
//! Might". F176 on the start button. F237: it asked for faction level 10,
//! where that faction ends at 6.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const NERUPA: i32 = 34412;
const BOSS: i32 = 26312;
const MONSTERS: [i32; 6] = [24118, 24120, 24122, 24124, 24126, 24128];
const THREAD_OF_FATE: i32 = 48367;
const IMMORTAL_SCROLL_CHAPTER: i32 = 26431;
const RUNE_STONE: i32 = 39738;
const HUNTERS_AMULET: i32 = 47739;
const MIN_LEVEL: i32 = 103;
const KILL_COUNT_VAR: &str = "KillCount";
const DEFEAT_REPEAT: i32 = 559912;

/// The last level the faction has.
const TRUST: i32 = 6;
const NEEDED: i32 = 30;
pub struct Q10599ThreadOfFateHangingOnTheMotherTree;

impl QuestScript for Q10599ThreadOfFateHangingOnTheMotherTree {
    fn id(&self) -> i32 {
        10599
    }

    fn name(&self) -> &'static str {
        "Q10599_ThreadOfFateHangingOnTheMotherTree"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10599_ThreadOfFateHangingOnTheMotherTree"
    }

    fn start_npcs(&self) -> &[i32] {
        &[NERUPA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[24118, 24120, 24122, 24124, 24126, 24128, BOSS]
    }

    fn quest_items(&self) -> &[i32] {
        &[THREAD_OF_FATE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || ctx.faction_level(Faction::MotherTreeGuardians) < TRUST
            || !ctx.other_quest_completed("Q10852_TheMotherTreeRevivalProject")
            || !ctx.other_quest_completed("Q10598_WithAllYourMight"))
        .then(|| "34412-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34412-02.htm" | "34412-03.htm" | "34412-06.html" => {}
            "34412-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34412-07.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "34412-09.html" if ctx.is_cond(5) => {
                ctx.add_exp_and_sp(108_766_499_040, 108_766_440);
                ctx.take_items(THREAD_OF_FATE, -1);
                ctx.give_items(IMMORTAL_SCROLL_CHAPTER, 1);
                ctx.give_items(HUNTERS_AMULET, 1);
                ctx.give_items(RUNE_STONE, 1);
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
            (_, _) if ctx.is_created() => "34412-01.htm",
            (_, 1) if ctx.is_started() => "34412-04.htm",
            (_, 2) if ctx.is_started() => "34412-04.htm",
            (_, 3) if ctx.is_started() => "34412-05.html",
            (_, 4) if ctx.is_started() => "34412-07.html",
            (_, 5) if ctx.is_started() => "34412-08.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(4) && ctx.npc_id == BOSS {
            ctx.set_cond(5, true);
            ctx.give_items(THREAD_OF_FATE, 1);
            return;
        }
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
        if !ctx.is_cond(2) || !MONSTERS.contains(&ctx.npc_id) {
            return;
        }
        let killed = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, killed.to_string());
        if killed >= NEEDED {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let killed = ctx.get_int(KILL_COUNT_VAR);
        if !ctx.is_cond(2) || killed == 0 {
            return Vec::new();
        }
        vec![(DEFEAT_REPEAT, true, killed)]
    }
}
