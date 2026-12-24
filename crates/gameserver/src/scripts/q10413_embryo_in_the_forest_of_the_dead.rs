//! Embryo in the Forest of the Dead (10413) — port of
//! `dist/game/data/scripts/quests/Q10413_EmbryoInTheForestOfTheDead/`: after 10412, Hatuba wants
//! three hundred embryos killed; every Forest of the Dead monster a player on the quest
//! kills calls one up to avenge it. F176: the start button checks nothing;
//! the port checks race, class group, level and 10412.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10413_EmbryoInTheForestOfTheDead";

const HATUBA: i32 = 33849;
const EMBRYO: i32 = 27509;
const MONSTERS: [i32; 38] = [
    21547, 21551, 21553, 21557, 21559, 21561, 21563, 21565, 21567, 21570, 21572, 21574, 21578,
    21580, 21581, 21583, 21587, 21590, 21593, 21596, 21599, 21549, 21555, 21560, 21562, 21564,
    21566, 21568, 21571, 21573, 21576, 21579, 21582, 21585, 21586, 21588, 21591, 21595,
];
const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;
const KILL_COUNT: &str = "KillCount";
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1802372;
/// The kill list: the zone's monsters and the embryo.
const KILL_NPCS: [i32; 39] = {
    let mut ids = [EMBRYO; 39];
    let mut i = 0;
    while i < 38 {
        ids[i] = MONSTERS[i];
        i += 1;
    }
    ids
};

pub struct Q10413EmbryoInTheForestOfTheDead;

impl QuestScript for Q10413EmbryoInTheForestOfTheDead {
    fn id(&self) -> i32 {
        10413
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10413_EmbryoInTheForestOfTheDead"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HATUBA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some("33849-08.html".to_string());
        }
        let refused = !ctx.is_in_category("MAGE_GROUP")
            || ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "").is_some()
            || !ctx.other_quest_completed(
                super::q10412_a_suspicious_vagabond_in_the_forest::QUEST_NAME,
            );
        refused.then(|| "33849-09.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33849-02.htm" | "33849-03.htm" => {}
            "33849-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33849-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(161046201, 4072);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        Some(if ctx.is_created() {
            "33849-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33849-05.html"
            } else {
                "33849-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        if ctx.npc_id == EMBRYO {
            let count = ctx.get_int(KILL_COUNT) + 1;
            ctx.set_var(KILL_COUNT, count.to_string());
            if count >= 300 {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            return;
        }
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let player = ctx.player;
        if let Some(embryo) = ctx.add_spawn(EMBRYO, at, false, 60_000, 0) {
            ctx.npc_attack_player_desire(embryo, player);
            ctx.npc_say_of(embryo, YOU_DARE_INTERFERE_WITH_EMBRYO);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(EMBRYO, false, ctx.get_int(KILL_COUNT))]
    }
}
