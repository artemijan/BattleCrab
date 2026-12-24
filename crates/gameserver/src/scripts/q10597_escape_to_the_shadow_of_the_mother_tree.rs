//! Escape To The Shadow Of The Mother Tree (10597) — port of
//! `dist/game/data/scripts/quests/Q10597_EscapeToTheShadowOfTheMotherTree/`:
//! two hundred of the giants under the Mother Tree for Nerupa, then ten of
//! each of her and Lithra's false likenesses, with the party near the kill,
//! once, from 103. F176 on the start button. F237: the last likeness had to be
//! killed once more than asked.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ASTERIOS: i32 = 34411;
const NERUPA: i32 = 34412;
const LITHRA_APRIAS: i32 = 24127;
const NERUPA_APRIAS: i32 = 24128;
const MONSTERS: [i32; 14] = [
    24117, 24118, 24119, 24120, 24121, 24122, 24123, 24124, 24125, 24126, 24139, 24140, 24141,
    24142,
];
const SUPPLY_BOX: i32 = 48399;
const MIN_LEVEL: i32 = 103;
const ELIMINATE_THE_GIANT: i32 = 92411;

const KILLED: &str = "AncientGhosts";
const GIANTS: i32 = 200;
const LIKENESSES: i32 = 10;
pub struct Q10597EscapeToTheShadowOfTheMotherTree;

impl QuestScript for Q10597EscapeToTheShadowOfTheMotherTree {
    fn id(&self) -> i32 {
        10597
    }

    fn name(&self) -> &'static str {
        "Q10597_EscapeToTheShadowOfTheMotherTree"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10597_EscapeToTheShadowOfTheMotherTree"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ASTERIOS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ASTERIOS, NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            24117,
            24118,
            24119,
            24120,
            24121,
            24122,
            24123,
            24124,
            24125,
            24126,
            24139,
            24140,
            24141,
            24142,
            LITHRA_APRIAS,
            NERUPA_APRIAS,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34411-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34411-02.htm" | "34411-03.htm" | "34412-02.html" | "34412-03.html"
            | "34412-07.html" => {}
            "34411-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34412-04.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34412-08.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "34412-10.html" if ctx.is_cond(5) => {
                ctx.add_exp_and_sp(81_574_874_280, 81_574_830);
                ctx.give_items(SUPPLY_BOX, 1);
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
            (ASTERIOS, _) if ctx.is_created() => "34411-01.htm",
            (ASTERIOS, 1) if ctx.is_started() => "34411-04.htm",
            (ASTERIOS, _) if ctx.is_started() => "34411-05.html",
            (NERUPA, 1) if ctx.is_started() => "34412-01.html",
            (NERUPA, 2) if ctx.is_started() => "34412-05.html",
            (NERUPA, 3) if ctx.is_started() => "34412-06.html",
            (NERUPA, 4) if ctx.is_started() => "34412-08.html",
            (NERUPA, 5) if ctx.is_started() => "34412-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            let id = ctx.npc_id;
            let likeness = id == LITHRA_APRIAS || id == NERUPA_APRIAS;
            if ctx.is_cond(2) && MONSTERS.contains(&id) {
                let killed = ctx.get_int(KILLED) + 1;
                ctx.set_var(KILLED, killed.to_string());
                if killed >= GIANTS {
                    ctx.set_cond(3, true);
                } else {
                    ctx.play_sound(quest_sounds::ITEMGET);
                    ctx.send_npc_log_list();
                }
            } else if ctx.is_cond(4) && likeness {
                let key = id.to_string();
                let killed = ctx.get_int(&key);
                if killed < LIKENESSES {
                    ctx.set_var(&key, (killed + 1).to_string());
                }
                if [LITHRA_APRIAS, NERUPA_APRIAS]
                    .iter()
                    .all(|id| ctx.get_int(&id.to_string()) >= LIKENESSES)
                {
                    ctx.set_cond(5, true);
                } else {
                    ctx.send_npc_log_list();
                }
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![
            (ELIMINATE_THE_GIANT, true, ctx.get_int(KILLED)),
            (
                LITHRA_APRIAS,
                false,
                ctx.get_int(&LITHRA_APRIAS.to_string()),
            ),
            (
                NERUPA_APRIAS,
                false,
                ctx.get_int(&NERUPA_APRIAS.to_string()),
            ),
        ]
    }
}
