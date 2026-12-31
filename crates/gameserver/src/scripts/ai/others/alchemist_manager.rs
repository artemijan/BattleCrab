//! Alchemist manager AI — port of `ai/others/AlchemistManager`: Zephyra and
//! Veruti teach an Ertheia the alchemy skills.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::acquire;
use data::skill_tree::AcquireSkillType;

const ALCHEMISTS: [i32; 2] = [33978, 33977];
const ERTHEIA: i32 = 6;
/// `ExTutorialShowId(26)`: the alchemy tutorial.
const ALCHEMY_TUTORIAL: i32 = 26;

pub struct AlchemistManager;

impl QuestScript for AlchemistManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AlchemistManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/AlchemistManager"
    }
    fn start_npcs(&self) -> &[i32] {
        &ALCHEMISTS
    }
    fn talk_npcs(&self) -> &[i32] {
        &ALCHEMISTS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ALCHEMISTS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "33978.html" | "33977.html" => Some(event.to_string()),
            "open_tutorial" => {
                ctx.tutorial_show_id(ALCHEMY_TUTORIAL);
                Some(format!("{}-1.html", ctx.npc_id))
            }
            "learn_skill" => {
                if ctx.player_race() == ERTHEIA {
                    acquire::show_list_of(ctx.world, ctx.player, AcquireSkillType::Alchemy);
                    None
                } else {
                    Some(format!("{}-2.html", ctx.npc_id))
                }
            }
            _ => None,
        }
    }
}
