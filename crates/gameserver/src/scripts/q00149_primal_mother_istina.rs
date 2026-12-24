//! Primal Mother Istina (149) — port of
//! `dist/game/data/scripts/quests/Q00149_PrimalMotherIstina/`: Istina for
//! Rumiese, who pays a bracelet and fifteen elemental stones of one's choice.
//! F176 on the start button. F229: only the killer's party was counted, though
//! the cavern takes a command channel.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00149_PrimalMotherIstina";

const RUMIESE: i32 = 33293;
const ISTINA: i32 = 29195;
const SHILENS_MARK: i32 = 17589;
const ISTINAS_BRACELET: i32 = 19455;
const EAR: i32 = 17527;
/// Fire, water, earth, wind, dark, holy.
const STONES: [i32; 6] = [9546, 9547, 9548, 9549, 9550, 9551];
const MIN_LEVEL: i32 = 90;

pub struct Q00149PrimalMotherIstina;

impl QuestScript for Q00149PrimalMotherIstina {
    fn id(&self) -> i32 {
        149
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00149_PrimalMotherIstina"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RUMIESE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[ISTINA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "33293-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33293-02.htm" | "33293-03.htm" => {}
            "33293-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => {
                let stone = event.strip_prefix("reward_")?.parse().ok()?;
                if !STONES.contains(&stone) {
                    return None;
                }
                // Java answers a listed reward button with the reward page
                // whether it paid or not.
                if !ctx.is_cond(2) || !ctx.take_items(SHILENS_MARK, 1) {
                    return Some("33293-07.html".to_string());
                }
                ctx.add_exp_and_sp(833_065_000, 199_935);
                ctx.give_items(ISTINAS_BRACELET, 1);
                ctx.give_items(EAR, 10);
                ctx.give_items(stone, 15);
                ctx.exit_quest(false, true);
                return Some("33293-07.html".to_string());
            }
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.cond() {
            _ if ctx.is_created() => "33293-01.htm",
            _ if ctx.is_completed() => "Complete.html",
            2 => "33293-06.html",
            _ => "33293-05.html",
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for member in ctx.players_for_each(true, true) {
            ctx.retarget(member);
            if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
                ctx.give_items(SHILENS_MARK, 1);
                ctx.set_cond(2, true);
            }
        }
    }
}
