//! Twisted Creation Tree (10310) — port of
//! `dist/game/data/scripts/quests/Q10310_TwistedCreationTree/`: Selina sends
//! the player to Horpina, who wants ten each of five of the Garden of
//! Genesis' creatures dead. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10302_unsettling_shadow_and_rumors::{
    QUEST_NAME as SHADOW_AND_RUMORS, chosen_stone,
};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10310_TwistedCreationTree";

const SELINA: i32 = 33032;
const HORPINA: i32 = 33031;
/// Garden Sentry, Scout, Commander, Outdoor Gardener and Destroyer.
const CREATURES: [i32; 5] = [22947, 22948, 22949, 22950, 22951];
const KILLS_NEEDED: i32 = 10;
const MIN_LEVEL: i32 = 90;

pub struct Q10310TwistedCreationTree;

impl QuestScript for Q10310TwistedCreationTree {
    fn id(&self) -> i32 {
        10310
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10310_TwistedCreationTree"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SELINA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SELINA, HORPINA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &CREATURES
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.other_quest_completed(SHADOW_AND_RUMORS))
            .then(|| "33032-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33032-02.htm" | "33032-03.htm" | "33032-07.html" | "33031-02.html"
            | "33031-06.html" => {}
            "33032-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33031-03.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            _ => {
                let stone = chosen_stone(event)?;
                if !ctx.is_cond(3) {
                    return None;
                }
                ctx.give_adena(3_424_540, false);
                ctx.give_items(stone, 11);
                ctx.add_exp_and_sp(50_178_765, 12_042);
                ctx.exit_quest(false, true);
                return Some("33031-07.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            _ if ctx.is_completed() => "complete.html",
            (SELINA, _) if ctx.is_created() => "33032-01.htm",
            (SELINA, 1) => "33032-05.html",
            (SELINA, _) => "33032-06.html",
            (HORPINA, 1) => "33031-01.html",
            (HORPINA, 2) => "33031-04.html",
            (HORPINA, 3) => "33031-05.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(2, 3) {
            return;
        }
        let key = ctx.npc_id.to_string();
        let kills = ctx.get_int(&key);
        if kills < KILLS_NEEDED {
            ctx.set_var(&key, (kills + 1).to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        if CREATURES
            .iter()
            .all(|id| ctx.get_int(&id.to_string()) >= KILLS_NEEDED)
        {
            ctx.set_cond(3, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(2) {
            return Vec::new();
        }
        CREATURES
            .map(|id| (id, false, ctx.get_int(&id.to_string())))
            .to_vec()
    }
}
