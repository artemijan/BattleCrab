//! Succubus Disciples (10375) — port of
//! `dist/game/data/scripts/quests/Q10375_SuccubusDisciples/`: the disciples of
//! the succubi for Zenya, two of them and then the other two, five of each,
//! with the party, once, from 80 after "That Place, Succubus". F176 on the
//! start button.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const ZENYA: i32 = 32140;
const ADENA: (i32, i64) = (57, 498700);
const EXP_REWARD: i32 = 24782300;
const SP_REWARD: i32 = 5947;
const MIN_LEVEL: i32 = 80;
const SUCCUBUS_OF_DEATH: i32 = 23191;
const SUCCUBUS_OF_DARKNESS: i32 = 23192;
const SUCCUBUS_OF_LUNACY: i32 = 23197;
const SUCCUBUS_OF_SILENCE: i32 = 23198;
const YOU_ARE_TRULY_AMAZING_FOR_DEFEATING_THE_SUCCUBUS_DISCIPLES: i32 = 537551;

const NEEDED: i32 = 5;
/// The two disciples of a step.
fn disciples(ctx: &QuestCtx) -> [i32; 2] {
    match ctx.cond() {
        1 => [SUCCUBUS_OF_DEATH, SUCCUBUS_OF_DARKNESS],
        3 => [SUCCUBUS_OF_SILENCE, SUCCUBUS_OF_LUNACY],
        _ => [0, 0],
    }
}
pub struct Q10375SuccubusDisciples;

impl QuestScript for Q10375SuccubusDisciples {
    fn id(&self) -> i32 {
        10375
    }

    fn name(&self) -> &'static str {
        "Q10375_SuccubusDisciples"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10375_SuccubusDisciples"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ZENYA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ZENYA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            SUCCUBUS_OF_DEATH,
            SUCCUBUS_OF_DARKNESS,
            SUCCUBUS_OF_SILENCE,
            SUCCUBUS_OF_LUNACY,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("noLevel.html".to_string())
        } else if !ctx.other_quest_completed("Q10374_ThatPlaceSuccubus") {
            Some("restriction.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32140-02.htm" => {}
            "32140-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32140-04.html" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        // Java turns away all but the third class before it looks at the
        // quest's state, so a finished quest too.
        if !ctx.is_in_category("FOURTH_CLASS_GROUP") {
            return Some("noClass.html".to_string());
        }
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "32140-01.htm",
            (_, 1) if ctx.is_started() => "32140-07.html",
            (_, 2) if ctx.is_started() => "32140-03.html",
            (_, 3) if ctx.is_started() => "32140-04.html",
            (_, 4) if ctx.is_started() => {
                ctx.give_items(ADENA.0, ADENA.1);
                ctx.add_exp_and_sp(EXP_REWARD.into(), SP_REWARD.into());
                let npc = ctx.npc;
                ctx.npc_say_known_of(
                    npc,
                    YOU_ARE_TRULY_AMAZING_FOR_DEFEATING_THE_SUCCUBUS_DISCIPLES,
                );
                ctx.exit_quest(false, true);
                "32140-05.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let id = ctx.npc_id;
        let pair = disciples(ctx);
        if !pair.contains(&id) {
            return;
        }
        let killed = ctx.get_int(&id.to_string());
        if killed < NEEDED {
            ctx.set_var(&id.to_string(), (killed + 1).to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        if pair
            .iter()
            .all(|mob| ctx.get_int(&mob.to_string()) >= NEEDED)
        {
            let next = ctx.cond() + 1;
            ctx.set_cond(next, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) && !ctx.is_cond(3) {
            return Vec::new();
        }
        disciples(ctx)
            .iter()
            .map(|&mob| (mob, false, ctx.get_int(&mob.to_string())))
            .collect()
    }
}
