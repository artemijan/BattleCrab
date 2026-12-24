//! Grave Robber Rescue (450) — port of
//! `dist/game/data/scripts/quests/Q00450_GraveRobberRescue/`: Kanemika's
//! daily from 80. The grave robber warriors hand over the Evidence of
//! Migration two times in three and walk off; the third turns on the player,
//! filled with dark energy. F176: the start button checks nothing; the port
//! checks level and state.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00450_GraveRobberRescue";

const KANEMIKA: i32 = 32650;
const WARRIOR: i32 = 32651;
const WARRIOR_MON: i32 = 22741;
const EVIDENCE_OF_MIGRATION: i32 = 14876;
const MIN_LEVEL: i32 = 80;
const GRUNT_WHATS_WRONG_WITH_ME: i32 = 1800828;
const GRUNT_OH: i32 = 1800829;
const THE_WARRIOR_IS_ATTACKING_YOU: i32 = 1800830;
/// `ExShowScreenMessage` position 5, as Java passes it.
const MIDDLE_CENTER: i32 = 5;

fn first_page(ctx: &QuestCtx) -> String {
    if ctx.player_level() >= MIN_LEVEL {
        "32650-01.htm"
    } else {
        "32650-02.htm"
    }
    .to_string()
}

pub struct Q00450GraveRobberRescue;

impl QuestScript for Q00450GraveRobberRescue {
    fn id(&self) -> i32 {
        450
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00450_GraveRobberRescue"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KANEMIKA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KANEMIKA, WARRIOR]
    }
    fn quest_items(&self) -> &[i32] {
        &[EVIDENCE_OF_MIGRATION]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32650-04.htm" | "32650-05.htm" | "32650-06.html" => {}
            "32650-07.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer(&self, ctx: &mut QuestCtx, name: &str) {
        // `despawn`, keyed by the warrior so two in a row both leave.
        let Some(warrior) = name.strip_prefix("despawn_").and_then(|n| n.parse().ok()) else {
            return;
        };
        ctx.delete_npc_of(warrior);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id == KANEMIKA {
            if ctx.is_completed() {
                if !ctx.is_now_available() {
                    return Some("32650-03.html".to_string());
                }
                ctx.set_state(state::CREATED);
            }
            if ctx.is_created() {
                return Some(first_page(ctx));
            }
            if ctx.is_cond(1) {
                let page = if ctx.quest_items_count(EVIDENCE_OF_MIGRATION) == 0 {
                    "32650-08.html"
                } else {
                    "32650-09.html"
                };
                return Some(page.to_string());
            }
            ctx.give_adena(65000, true);
            ctx.exit_quest_type(QuestType::Daily, true);
            return Some("32650-10.html".to_string());
        }
        if !ctx.is_started() || !ctx.is_cond(1) {
            return Some(ctx.no_quest_html());
        }
        let warrior = ctx.npc;
        if ctx.npc_var_int("busy") != 0 {
            return None;
        }
        let (x, y, z, heading) = ctx.npc_location(warrior)?;
        if ctx.roll(100) < 66 {
            ctx.give_items(EVIDENCE_OF_MIGRATION, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            ctx.npc_move_to(warrior, (x + 100, y + 100, z));
            ctx.set_npc_var_int("busy", 1);
            ctx.start_quest_timer_on(&format!("despawn_{warrior}"), 3000, warrior);
            if ctx.quest_items_count(EVIDENCE_OF_MIGRATION) == 10 {
                ctx.set_cond(2, true);
            }
            return Some("32651-01.html".to_string());
        }
        let grunt = if ctx.roll(100) < 50 {
            GRUNT_OH
        } else {
            GRUNT_WHATS_WRONG_WITH_ME
        };
        ctx.npc_say_of(warrior, grunt);
        ctx.delete_npc_of(warrior);
        let player = ctx.player;
        if let Some(monster) = ctx.add_spawn(WARRIOR_MON, (x, y, z, heading), true, 600_000, 0) {
            ctx.npc_set_running(monster);
            ctx.npc_attack_player_desire(monster, player);
        }
        ctx.send_screen_message_npc_string(THE_WARRIOR_IS_ATTACKING_YOU, MIDDLE_CENTER, 5000);
        None
    }
}
