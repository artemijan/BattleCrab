//! Healer trainer AI — port of `ai/others/HealerTrainer`. Teaches a healer of
//! the fourth class or above, level 76+, the transfer skills its class can
//! pass on, and for a fee takes them back and refunds their items once the
//! class's transfer book is used up.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::acquire;
use data::skill_tree::AcquireSkillType;
use network::server_packets::sm_ids;

const HEALER_TRAINERS: [i32; 45] = [
    30022, 30030, 30032, 30036, 30067, 30068, 30116, 30117, 30118, 30119, 30144, 30145, 30188,
    30194, 30293, 30330, 30375, 30377, 30464, 30473, 30476, 30680, 30701, 30858, 30859, 30860,
    30861, 30864, 30906, 30908, 30912, 31280, 31281, 31287, 31329, 31330, 31335, 31969, 31970,
    31976, 32155, 32162, 32161, 32156, 32148,
];
const MIN_LEVEL: i32 = 76;
const ALLOWED_CATEGORIES: [&str; 3] = [
    "FOURTH_CLASS_GROUP",
    "FIFTH_CLASS_GROUP",
    "SIXTH_CLASS_GROUP",
];
const ADENA: i32 = 57;

/// `hasTransferSkillItems`: the class's transfer book (Cardinal, Eva's
/// Saint, Shillien Saint).
fn transfer_item(class_id: i32) -> i32 {
    match class_id {
        97 => 15307,
        105 => 15308,
        112 => 15309,
        _ => -1,
    }
}

pub struct HealerTrainer;

fn can_learn(ctx: &QuestCtx) -> bool {
    ctx.player_level() >= MIN_LEVEL && ALLOWED_CATEGORIES.iter().any(|c| ctx.is_in_category(c))
}

impl QuestScript for HealerTrainer {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "HealerTrainer"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/HealerTrainer"
    }
    fn start_npcs(&self) -> &[i32] {
        &HEALER_TRAINERS
    }
    fn talk_npcs(&self) -> &[i32] {
        &HEALER_TRAINERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &HEALER_TRAINERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "30864.html" | "30864-1.html" => Some(event.to_string()),
            "SkillTransfer" => Some("main.html".into()),
            "SkillTransferLearn" => {
                if !ctx.is_in_category("HEAL_MASTER") {
                    return Some(format!("{}-noteach.html", ctx.npc_id));
                }
                if !can_learn(ctx) {
                    return Some("learn-lowlevel.html".into());
                }
                acquire::show_list_of(ctx.world, ctx.player, AcquireSkillType::Transfer);
                None
            }
            "SkillTransferCleanse" => {
                if !ctx.is_in_category("HEAL_MASTER") || !can_learn(ctx) {
                    return Some("cleanse-no.html".into());
                }
                let fee = ctx.world.cfg.character.fee_delete_transfer_skills;
                if ctx.quest_items_count(ADENA) < fee {
                    ctx.send_sm(
                        sm_ids::YOU_CANNOT_RESET_THE_SKILL_LINK_BECAUSE_THERE_IS_NOT_ENOUGH_ADENA,
                    );
                    return None;
                }
                let class_id = ctx.player_class_id();
                if ctx.quest_items_count(transfer_item(class_id)) > 0 {
                    return Some("cleanse-no_skills.html".into());
                }
                let tree: Vec<(i32, Vec<(i32, i64)>)> = ctx
                    .world
                    .data
                    .skill_trees
                    .transfer_tree(class_id)
                    .iter()
                    .map(|s| (s.skill_id, s.required_items.clone()))
                    .collect();
                let mut had_skills = false;
                for (id, items) in tree {
                    // `player.removeSkill(skill)`: out of the book with its
                    // effects and shortcuts (the port used to drop only the
                    // book entry).
                    let known = ctx
                        .world
                        .objects
                        .get_component::<data::model::components::skills::SkillBook>(&ctx.player)
                        .is_some_and(|b| b.0.contains_key(&id));
                    if known {
                        ctx.remove_skill(id);
                        for (item, count) in items {
                            ctx.give_items(item, count);
                        }
                        had_skills = true;
                    }
                }
                if had_skills {
                    ctx.take_items(ADENA, fee);
                    ctx.send_skill_list();
                }
                None
            }
            _ => None,
        }
    }
}
