//! Avant-Garde AI — port of `ai/areas/IvoryTower/AvantGarde`. Teaches the
//! transformation skills and sells their items once Q136 is done (or
//! `AllowTransformWithoutQuest`). The list comes back after each learn
//! (`onAcquireSkill`, in `crate::game_loop::skills::acquire`).

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::acquire;
use data::skill_tree::AcquireSkillType;

const AVANT_GARDE: i32 = 32323;
const TRANSFORMATION_ITEMS: i32 = 32_323_001;

pub struct AvantGarde;

impl QuestScript for AvantGarde {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AvantGarde"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/IvoryTower/AvantGarde"
    }
    fn start_npcs(&self) -> &[i32] {
        &[AVANT_GARDE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[AVANT_GARDE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[AVANT_GARDE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32323-01.html".into())
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("32323-01.html".into())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "32323-02.html" | "32323-02a.html" | "32323-02b.html" | "32323-02c.html"
            | "32323-05.html" | "32323-05no.html" | "32323-06.html" | "32323-06no.html" => {
                Some(event.to_string())
            }
            "LearnTransformationSkill" => {
                if acquire::can_transform(ctx.world, ctx.player) {
                    acquire::show_list_of(ctx.world, ctx.player, AcquireSkillType::Transform);
                    None
                } else {
                    Some("32323-03.html".into())
                }
            }
            "BuyTransformationItems" => {
                if acquire::can_transform(ctx.world, ctx.player) {
                    ctx.show_multisell(TRANSFORMATION_ITEMS);
                    None
                } else {
                    Some("32323-04.html".into())
                }
            }
            _ => None,
        }
    }
}
